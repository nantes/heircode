//! Local presence/queue service over the pure rating_queue core. In-memory, process-local, routes exist only under test/local-hosted.
//! It never starts a match: a found pair is a reservation that only reports "pair_found" (the participant-as-rival guard and settlement stay with the match-lifecycle track).
//! One lock guards all state, so every operation is atomic: a user is in at most one pair, joins and polls are idempotent.
#![allow(dead_code)]
use crate::rating_queue::{self as q, Entry, QueueConfig, Status};
use crate::preparation::TrialChoice;
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

#[derive(Default)]
struct Inner {
    entries: Vec<Entry>,
    /// Reserved pairs. A user appears in at most one pair; both stay reserved until one leaves or loses presence.
    pairs: Vec<(String, String)>,
    /// One-shot notices for the remaining member of a dissolved pair.
    rival_left: HashSet<String>,
    /// Users dropped for missing heartbeats, told once.
    disconnected: HashSet<String>,
    /// Squad each paired player locked in for the encounter (own choices only; the rival's are never shown to the other side).
    ready: HashMap<String, Vec<TrialChoice>>,
    /// Pairs whose encounter creation is in flight: committed, so leave/presence loss cannot dissolve them mid-creation.
    starting: HashSet<(String, String)>,
    /// Told-until-left notice: the encounter each member was placed in.
    started: HashMap<String, String>,
    /// Counts successful starts, so a later rematch of the same pair gets a fresh request id while a retry after failure keeps the same one.
    seq: u64,
    /// Per-instance value mixed into request ids: `seq` restarts at 0 with the process, and request ids are persisted, so without it
    /// a rematch of the same pair after a restart would collide with an old encounter (review F-02).
    nonce: u64,
}

#[derive(Default)]
pub struct QueueService { inner: Mutex<Inner>, cfg: QueueConfig }

#[derive(Clone, Debug, PartialEq, serde::Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum View {
    NotQueued,
    Waiting { waited_secs: i64, window: f64 },
    NoRivalNow,
    /// Presence timed out: the entry was dropped; the player must join again.
    Disconnected,
    /// Told once: the reserved rival left or disconnected. The player keeps the queue position and is searching again.
    RivalLeft,
    /// Simulation only: no match is started by this service.
    PairFound { rival_rating: i64, you_ready: bool, rival_ready: bool },
    /// The ranked encounter exists; stays until the player leaves/acknowledges.
    MatchStarted { match_id: String },
}

fn key(a: &str, b: &str) -> (String, String) { if a <= b { (a.into(), b.into()) } else { (b.into(), a.into()) } }

/// What the caller needs to create the encounter: exactly one caller per pair receives it.
#[derive(Clone, Debug)]
pub struct StartClaim { pub initiator: String, pub rival: String, pub initiator_choices: Vec<TrialChoice>, pub rival_choices: Vec<TrialChoice>, pub request_id: String }

impl Inner {
    fn partner(&self, user: &str) -> Option<String> {
        self.pairs.iter().find_map(|(a, b)| if a == user { Some(b.clone()) } else if b == user { Some(a.clone()) } else { None })
    }
    /// Dissolve the pair of `user` (if any); the other member is notified once and stays queued.
    fn dissolve(&mut self, user: &str) {
        if let Some(other) = self.partner(user) {
            if self.starting.contains(&key(user, &other)) { return; }
            self.ready.remove(user); self.ready.remove(&other);
            self.pairs.retain(|(a, b)| a != user && b != user);
            if self.entries.iter().any(|e| e.user == other) { self.rival_left.insert(other); }
        }
    }
    fn sweep(&mut self, now: i64, cfg: &QueueConfig) {
        let stale: Vec<String> = self.entries.iter().filter(|e| !q::present(e, now, cfg) && !self.partner(&e.user).is_some_and(|o| self.starting.contains(&key(&e.user, &o)))).map(|e| e.user.clone()).collect();
        for u in stale { self.entries.retain(|e| e.user != u); self.dissolve(&u); self.disconnected.insert(u); }
    }
    fn match_free(&mut self, now: i64, cfg: &QueueConfig) {
        loop {
            let free: Vec<Entry> = self.entries.iter().filter(|e| self.partner(&e.user).is_none()).cloned().collect();
            let Some((a, b)) = q::pick_pair(&free, now, cfg) else { return };
            self.pairs.push((a, b));
        }
    }
}

impl QueueService {
    pub fn with_cfg(cfg: QueueConfig) -> Self { Self { inner: Mutex::default(), cfg } }
    /// Idempotent: a user already queued or paired keeps their position and reservation.
    pub fn join(&self, user: &str, rating: f64, now: i64) {
        let mut s = self.inner.lock().unwrap();
        s.sweep(now, &self.cfg);
        s.disconnected.remove(user);
        if let Some(e) = s.entries.iter_mut().find(|e| e.user == user) { e.last_seen_utc = now; return; }
        s.entries.push(Entry { user: user.into(), rating, joined_utc: now, last_seen_utc: now });
    }
    /// Cancel at any point, including after pair_found. The rival (if any) is told once and keeps searching.
    /// The encounter is over (completed, surrendered or annulled): both players stop seeing MatchStarted and can search again.
    pub fn match_ended(&self, match_id: &str) {
        let mut s = self.inner.lock().unwrap();
        s.started.retain(|_, id| id != match_id);
    }
    pub fn leave(&self, user: &str) {
        let mut s = self.inner.lock().unwrap();
        s.dissolve(user);
        s.entries.retain(|e| e.user != user);
        s.rival_left.remove(user);
        s.disconnected.remove(user);
        s.ready.remove(user);
        s.started.remove(user);
    }
    /// Lock in a squad while paired. Idempotent (last squad wins until the pair starts). False if not paired or already starting.
    pub fn set_ready(&self, user: &str, choices: Vec<TrialChoice>, now: i64) -> bool {
        let mut s = self.inner.lock().unwrap();
        s.sweep(now, &self.cfg);
        let Some(other) = s.partner(user) else { return false };
        if s.starting.contains(&key(user, &other)) { return false; }
        if let Some(e) = s.entries.iter_mut().find(|e| e.user == user) { e.last_seen_utc = now; }
        s.ready.insert(user.into(), choices);
        true
    }
    /// Returns Some exactly once per pair, when both sides are ready. The pair becomes committed (cannot dissolve) until `finish_start`.
    pub fn claim_start(&self, user: &str) -> Option<StartClaim> {
        let mut s = self.inner.lock().unwrap();
        let other = s.partner(user)?;
        let k = key(user, &other);
        if s.starting.contains(&k) { return None; }
        let (mine, theirs) = (s.ready.get(user)?.clone(), s.ready.get(&other)?.clone());
        s.starting.insert(k.clone());
        let (initiator, rival, ic, rc) = if user == k.0 { (k.0.clone(), k.1.clone(), mine, theirs) } else { (k.0.clone(), k.1.clone(), theirs, mine) };
        if s.nonce == 0 { s.nonce = fresh_nonce(); }
        let request_id = format!("{:016x}{:016x}", fnv(&format!("{}|{}", k.0, k.1)), fnv(&format!("{}|{}|{}|{}", k.1, k.0, s.seq, s.nonce)));
        Some(StartClaim { initiator, rival, initiator_choices: ic, rival_choices: rc, request_id })
    }
    /// Ok(match_id): both leave the queue and see MatchStarted. Err: the pair stays reserved and un-ready so both can try again.
    pub fn finish_start(&self, claim: &StartClaim, result: Result<String, String>) {
        let mut s = self.inner.lock().unwrap();
        let k = key(&claim.initiator, &claim.rival);
        s.starting.remove(&k);
        s.ready.remove(&claim.initiator); s.ready.remove(&claim.rival);
        if result.is_err() {
            // A member who left while the start was in flight leaves no entry behind; do not keep a pair with a ghost.
            let a_in = s.entries.iter().any(|e| e.user == claim.initiator);
            let b_in = s.entries.iter().any(|e| e.user == claim.rival);
            if !(a_in && b_in) {
                s.pairs.retain(|(a, b)| key(a, b) != k);
                if a_in { s.rival_left.insert(claim.initiator.clone()); }
                if b_in { s.rival_left.insert(claim.rival.clone()); }
            }
        }
        if let Ok(id) = result {
            s.seq += 1;
            s.pairs.retain(|(a, b)| key(a, b) != k);
            s.entries.retain(|e| e.user != claim.initiator && e.user != claim.rival);
            s.started.insert(claim.initiator.clone(), id.clone()); s.started.insert(claim.rival.clone(), id);
        }
    }
    /// Heartbeat + status in one call; repeating it changes nothing but the heartbeat.
    pub fn poll(&self, user: &str, now: i64) -> View {
        let mut s = self.inner.lock().unwrap();
        s.sweep(now, &self.cfg);
        if s.disconnected.remove(user) { return View::Disconnected; }
        if let Some(id) = s.started.get(user) { return View::MatchStarted { match_id: id.clone() }; }
        let Some(i) = s.entries.iter().position(|e| e.user == user) else { return View::NotQueued };
        s.entries[i].last_seen_utc = now;
        s.match_free(now, &self.cfg);
        if s.rival_left.remove(user) { return View::RivalLeft; }
        if let Some(other) = s.partner(user) {
            let r = s.entries.iter().find(|e| e.user == other).map(|e| e.rating.round() as i64).unwrap_or(0);
            return View::PairFound { rival_rating: r, you_ready: s.ready.contains_key(user), rival_ready: s.ready.contains_key(&other) };
        }
        let e = s.entries[i].clone();
        if q::status(&e, now, &self.cfg) == Status::NoRivalNow { s.entries.remove(i); return View::NoRivalNow; }
        View::Waiting { waited_secs: now - e.joined_utc, window: q::window(&e, now, &self.cfg) }
    }
    #[cfg(test)]
    fn check_invariants(&self) {
        let s = self.inner.lock().unwrap();
        let mut seen = HashSet::new();
        for (a, b) in &s.pairs {
            assert!(a != b);
            assert!(seen.insert(a.clone()) && seen.insert(b.clone()), "user in two pairs");
            assert!(s.entries.iter().any(|e| &e.user == a) && s.entries.iter().any(|e| &e.user == b), "pair member not queued");
        }
        let mut users = HashSet::new();
        for e in &s.entries { assert!(users.insert(e.user.clone()), "duplicate entry"); }
    }
}

fn fresh_nonce() -> u64 {
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0);
    (t ^ N.fetch_add(1, std::sync::atomic::Ordering::Relaxed).wrapping_mul(0x9e3779b97f4a7c15)) | 1
}

fn fnv(s: &str) -> u64 { let mut h: u64 = 0xcbf29ce484222325; for b in s.bytes() { h ^= b as u64; h = h.wrapping_mul(0x100000001b3); } h }

#[cfg(test)]
mod tests {
    use super::*;
    const T: i64 = 1_800_000_000;
    fn svc() -> QueueService { QueueService::default() }

    #[test]
    fn leaving_while_the_start_is_in_flight_and_failing_does_not_strand_the_rival() {
        // Independent review F-06: pair kept after the leaver's entry is gone, rival stuck in PairFound forever.
        let s = svc();
        s.join("a", 1500.0, T); s.join("b", 1520.0, T);
        assert!(matches!(s.poll("a", T + 1), View::PairFound { .. }));
        assert!(s.set_ready("a", sq("1"), T + 2));
        assert!(s.set_ready("b", sq("2"), T + 2));
        let claim = s.claim_start("a").expect("both ready");
        s.leave("b");
        s.finish_start(&claim, Err("start failed".into()));
        s.check_invariants();
        assert_eq!(s.poll("a", T + 3), View::RivalLeft);
        assert!(matches!(s.poll("a", T + 4), View::Waiting { .. }), "rival is queued again, not paired with a ghost");
    }
    #[test]
    fn a_restarted_queue_does_not_reuse_the_request_id_of_an_old_encounter() {
        // Independent review F-02: seq restarts at 0 and request ids are persisted per owner.
        let ids: Vec<String> = (0..2).map(|_| {
            let s = svc();
            s.join("a", 1500.0, T); s.join("b", 1520.0, T);
            s.poll("a", T + 1);
            assert!(s.set_ready("a", sq("1"), T + 2)); assert!(s.set_ready("b", sq("2"), T + 2));
            s.claim_start("a").expect("both ready").request_id
        }).collect();
        assert_ne!(ids[0], ids[1], "two service instances (a restart) must not produce the same request id for the same pair");
    }
    #[test]
    fn two_close_players_pair_far_one_waits_stale_is_disconnected_and_max_wait_gives_no_rival() {
        let s = svc();
        s.join("a", 1500.0, T); s.join("far", 1900.0, T);
        assert!(matches!(s.poll("a", T + 1), View::Waiting { .. }));
        s.join("b", 1540.0, T + 2);
        assert_eq!(s.poll("a", T + 3), View::PairFound { rival_rating: 1540, you_ready: false, rival_ready: false });
        assert_eq!(s.poll("b", T + 3), View::PairFound { rival_rating: 1500, you_ready: false, rival_ready: false });
        assert_eq!(s.poll("nobody", T), View::NotQueued);
        assert_eq!(s.poll("far", T + 60), View::Disconnected);
        assert_eq!(s.poll("far", T + 61), View::NotQueued);
        let s2 = svc(); s2.join("solo", 1500.0, T);
        for t in 1..120 { assert!(matches!(s2.poll("solo", T + t), View::Waiting { .. })); }
        assert_eq!(s2.poll("solo", T + 120), View::NoRivalNow);
        assert_eq!(s2.poll("solo", T + 121), View::NotQueued);
        s.check_invariants();
    }
    #[test]
    fn cancel_after_pair_found_frees_the_rival_who_is_told_once_and_requeues_with_a_third() {
        let s = svc();
        s.join("a", 1500.0, T); s.join("b", 1520.0, T);
        assert!(matches!(s.poll("a", T + 1), View::PairFound { .. }));
        s.leave("b");
        assert_eq!(s.poll("b", T + 2), View::NotQueued);
        assert_eq!(s.poll("a", T + 2), View::RivalLeft);
        assert!(matches!(s.poll("a", T + 3), View::Waiting { .. }), "told once, then searching again");
        s.join("c", 1530.0, T + 4);
        assert_eq!(s.poll("a", T + 5), View::PairFound { rival_rating: 1530, you_ready: false, rival_ready: false });
        assert_eq!(s.poll("c", T + 5), View::PairFound { rival_rating: 1500, you_ready: false, rival_ready: false });
        s.check_invariants();
    }
    #[test]
    fn a_paired_member_who_stops_heartbeating_is_disconnected_and_the_other_requeues() {
        let s = svc();
        s.join("a", 1500.0, T); s.join("b", 1520.0, T);
        assert!(matches!(s.poll("a", T + 1), View::PairFound { .. }));
        let seen: Vec<View> = [10, 20, 30, 31, 32].iter().map(|t| s.poll("a", T + t)).collect();
        assert_eq!(seen.iter().filter(|v| **v == View::RivalLeft).count(), 1, "told exactly once: {seen:?}");
        assert_eq!(s.poll("b", T + 33), View::Disconnected);
        assert!(matches!(s.poll("a", T + 33), View::Waiting { .. }));
        s.check_invariants();
    }
    #[test]
    fn double_join_and_double_poll_are_idempotent_and_keep_the_reservation() {
        let s = svc();
        s.join("a", 1500.0, T); s.join("a", 1500.0, T + 5);
        s.join("b", 1510.0, T + 5); s.join("b", 1510.0, T + 6);
        let v1 = s.poll("a", T + 7); let v2 = s.poll("a", T + 7);
        assert_eq!(v1, View::PairFound { rival_rating: 1510, you_ready: false, rival_ready: false }); assert_eq!(v1, v2);
        s.join("a", 1500.0, T + 8);
        assert_eq!(s.poll("a", T + 8), View::PairFound { rival_rating: 1510, you_ready: false, rival_ready: false });
        s.leave("a"); s.leave("a");
        assert_eq!(s.poll("a", T + 9), View::NotQueued);
        s.check_invariants();
    }
    #[test]
    fn a_third_close_player_never_steals_a_reserved_member() {
        let s = svc();
        s.join("a", 1500.0, T); s.join("b", 1505.0, T);
        assert!(matches!(s.poll("a", T + 1), View::PairFound { .. }));
        s.join("c", 1500.0, T + 2);
        assert!(matches!(s.poll("c", T + 2), View::Waiting { .. }));
        assert_eq!(s.poll("a", T + 3), View::PairFound { rival_rating: 1505, you_ready: false, rival_ready: false });
        s.check_invariants();
    }
    #[test]
    fn concurrent_joins_polls_and_leaves_never_put_a_user_in_two_pairs() {
        let s = std::sync::Arc::new(svc());
        let hs: Vec<_> = (0..8).map(|k| { let s = s.clone(); std::thread::spawn(move || {
            for r in 0..200i64 {
                let u = format!("u{}", (k + r as usize) % 6);
                match (r + k as i64) % 4 { 0 => s.join(&u, 1500.0 + (r % 7) as f64, T + r / 10), 1 => s.leave(&u), _ => { let _ = s.poll(&u, T + r / 10); } }
                s.check_invariants();
            }
        })}).collect();
        for h in hs { h.join().unwrap(); }
        s.check_invariants();
    }

    fn sq(id: &str) -> Vec<TrialChoice> { vec![TrialChoice { individual_id: id.into(), ability: crate::skills::SkillType::FiloEstocada }] }

    #[test]
    fn both_ready_yields_exactly_one_claim_and_a_committed_pair_then_match_started() {
        let s = svc();
        s.join("a", 1500.0, T); s.join("b", 1520.0, T);
        assert!(matches!(s.poll("a", T + 1), View::PairFound { .. }));
        assert!(s.claim_start("a").is_none(), "nobody ready");
        assert!(s.set_ready("b", sq("2"), T + 2));
        assert!(s.claim_start("b").is_none(), "only one side ready");
        assert_eq!(s.poll("a", T + 2), View::PairFound { rival_rating: 1520, you_ready: false, rival_ready: true });
        assert!(s.set_ready("a", sq("1"), T + 2));
        let (c1, c2) = (s.claim_start("a"), s.claim_start("b"));
        assert!(c1.is_some() ^ c2.is_some(), "exactly one claim");
        let c = c1.or(c2).unwrap();
        assert_eq!((c.initiator.as_str(), c.rival.as_str()), ("a", "b"));
        assert_eq!(c.initiator_choices[0].individual_id, "1");
        assert_eq!(c.rival_choices[0].individual_id, "2");
        // committed: leaving or presence loss mid-creation cannot dissolve it
        s.leave("b");
        assert!(matches!(s.poll("a", T + 3), View::PairFound { .. }), "in-flight pair survives a leave");
        s.finish_start(&c, Ok("lab_x".into()));
        assert_eq!(s.poll("a", T + 4), View::MatchStarted { match_id: "lab_x".into() });
        assert_eq!(s.poll("b", T + 4), View::MatchStarted { match_id: "lab_x".into() });
        s.leave("a"); s.leave("b");
        assert_eq!(s.poll("a", T + 5), View::NotQueued);
        s.check_invariants();
    }

    #[test]
    fn failed_start_keeps_the_pair_unready_and_a_retry_reuses_the_request_id_but_a_rematch_does_not() {
        let s = svc();
        s.join("a", 1500.0, T); s.join("b", 1500.0, T);
        s.poll("a", T + 1);
        s.set_ready("a", sq("1"), T + 1); s.set_ready("b", sq("2"), T + 1);
        let c = s.claim_start("a").unwrap();
        s.finish_start(&c, Err("boom".into()));
        assert_eq!(s.poll("a", T + 2), View::PairFound { rival_rating: 1500, you_ready: false, rival_ready: false });
        s.set_ready("a", sq("1"), T + 2); s.set_ready("b", sq("2"), T + 2);
        let c2 = s.claim_start("b").unwrap();
        assert_eq!(c.request_id, c2.request_id, "retry after failure is idempotent");
        s.finish_start(&c2, Ok("lab_1".into()));
        s.leave("a"); s.leave("b");
        s.join("a", 1500.0, T + 10); s.join("b", 1500.0, T + 10); s.poll("a", T + 11);
        s.set_ready("a", sq("1"), T + 11); s.set_ready("b", sq("2"), T + 11);
        let c3 = s.claim_start("a").unwrap();
        assert_ne!(c2.request_id, c3.request_id, "a later rematch must not collide with the finished encounter");
    }

    #[test]
    fn leaving_before_start_clears_readiness_and_unpaired_users_cannot_ready() {
        let s = svc();
        s.join("a", 1500.0, T); s.join("b", 1500.0, T);
        assert!(!s.set_ready("zed", sq("9"), T), "not paired");
        s.poll("a", T + 1);
        s.set_ready("a", sq("1"), T + 1);
        s.leave("b");
        assert_eq!(s.poll("a", T + 2), View::RivalLeft);
        s.join("c", 1500.0, T + 3); s.poll("a", T + 3);
        assert_eq!(s.poll("a", T + 3), View::PairFound { rival_rating: 1500, you_ready: false, rival_ready: false }, "old readiness must not carry into a new pair");
    }
}
