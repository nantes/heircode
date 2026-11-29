//! Local presence/queue service over the pure rating_queue core. In-memory, process-local, routes exist only under test/local-hosted.
//! It never starts a match: a found pair is a reservation that only reports "pair_found" (the participant-as-rival guard and settlement stay with AG's lifecycle).
//! One lock guards all state, so every operation is atomic: a user is in at most one pair, joins and polls are idempotent.
#![allow(dead_code)]
use crate::rating_queue::{self as q, Entry, QueueConfig, Status};
use std::collections::HashSet;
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
    PairFound { rival_rating: i64 },
}

impl Inner {
    fn partner(&self, user: &str) -> Option<String> {
        self.pairs.iter().find_map(|(a, b)| if a == user { Some(b.clone()) } else if b == user { Some(a.clone()) } else { None })
    }
    /// Dissolve the pair of `user` (if any); the other member is notified once and stays queued.
    fn dissolve(&mut self, user: &str) {
        if let Some(other) = self.partner(user) {
            self.pairs.retain(|(a, b)| a != user && b != user);
            if self.entries.iter().any(|e| e.user == other) { self.rival_left.insert(other); }
        }
    }
    fn sweep(&mut self, now: i64, cfg: &QueueConfig) {
        let stale: Vec<String> = self.entries.iter().filter(|e| !q::present(e, now, cfg)).map(|e| e.user.clone()).collect();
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
    pub fn leave(&self, user: &str) {
        let mut s = self.inner.lock().unwrap();
        s.dissolve(user);
        s.entries.retain(|e| e.user != user);
        s.rival_left.remove(user);
        s.disconnected.remove(user);
    }
    /// Heartbeat + status in one call; repeating it changes nothing but the heartbeat.
    pub fn poll(&self, user: &str, now: i64) -> View {
        let mut s = self.inner.lock().unwrap();
        s.sweep(now, &self.cfg);
        if s.disconnected.remove(user) { return View::Disconnected; }
        let Some(i) = s.entries.iter().position(|e| e.user == user) else { return View::NotQueued };
        s.entries[i].last_seen_utc = now;
        s.match_free(now, &self.cfg);
        if s.rival_left.remove(user) { return View::RivalLeft; }
        if let Some(other) = s.partner(user) {
            let r = s.entries.iter().find(|e| e.user == other).map(|e| e.rating.round() as i64).unwrap_or(0);
            return View::PairFound { rival_rating: r };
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

#[cfg(test)]
mod tests {
    use super::*;
    const T: i64 = 1_800_000_000;
    fn svc() -> QueueService { QueueService::default() }

    #[test]
    fn two_close_players_pair_far_one_waits_stale_is_disconnected_and_max_wait_gives_no_rival() {
        let s = svc();
        s.join("a", 1500.0, T); s.join("far", 1900.0, T);
        assert!(matches!(s.poll("a", T + 1), View::Waiting { .. }));
        s.join("b", 1540.0, T + 2);
        assert_eq!(s.poll("a", T + 3), View::PairFound { rival_rating: 1540 });
        assert_eq!(s.poll("b", T + 3), View::PairFound { rival_rating: 1500 });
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
        assert_eq!(s.poll("a", T + 5), View::PairFound { rival_rating: 1530 });
        assert_eq!(s.poll("c", T + 5), View::PairFound { rival_rating: 1500 });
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
        assert_eq!(v1, View::PairFound { rival_rating: 1510 }); assert_eq!(v1, v2);
        s.join("a", 1500.0, T + 8);
        assert_eq!(s.poll("a", T + 8), View::PairFound { rival_rating: 1510 });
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
        assert_eq!(s.poll("a", T + 3), View::PairFound { rival_rating: 1505 });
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
}
