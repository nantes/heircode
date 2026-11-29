//! Experimental Unit C core: pure online pairing policy by rating with a widening window, a cap, presence and a wait limit.
//! No I/O, no clock, no AppState: the caller passes the entries and the UTC time. NOT wired into Matchmaker; the existing
//! FIFO matchmaker and the participant-as-rival guard are untouched. All numbers are experimental configuration.
#![allow(dead_code)]

#[derive(Clone, Debug, PartialEq)]
pub struct QueueConfig {
    /// Rating gap allowed at the moment of joining.
    pub base_window: f64,
    /// Extra rating gap allowed per second waited.
    pub widen_per_sec: f64,
    /// The window never exceeds this (a hard cap, so very different players are never paired).
    pub cap_window: f64,
    /// Seconds without a heartbeat after which an entry is not present and cannot be paired.
    pub presence_timeout_secs: i64,
    /// After this many seconds an unpaired entry is told "no rival now" (it may re-queue).
    pub max_wait_secs: i64,
}
impl Default for QueueConfig {
    fn default() -> Self { Self { base_window: 100.0, widen_per_sec: 5.0, cap_window: 400.0, presence_timeout_secs: 20, max_wait_secs: 120 } }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub user: String,
    /// Visible rating used for matching (from rating::project at join time or refreshed by the caller).
    pub rating: f64,
    pub joined_utc: i64,
    pub last_seen_utc: i64,
}

pub fn window(e: &Entry, now: i64, cfg: &QueueConfig) -> f64 {
    let waited = (now - e.joined_utc).max(0) as f64;
    (cfg.base_window + cfg.widen_per_sec * waited).min(cfg.cap_window)
}

pub fn present(e: &Entry, now: i64, cfg: &QueueConfig) -> bool { now - e.last_seen_utc <= cfg.presence_timeout_secs && now - e.last_seen_utc >= -cfg.presence_timeout_secs }

/// Both players must accept the gap: gap <= min(window_a, window_b). Never pairs a user with themself.
pub fn compatible(a: &Entry, b: &Entry, now: i64, cfg: &QueueConfig) -> bool {
    a.user != b.user && (a.rating - b.rating).abs() <= window(a, now, cfg).min(window(b, now, cfg))
}

/// Best pair among present entries: smallest rating gap, ties by the earliest join (sum), then by user ids.
/// Deterministic and independent of the order of `entries`. Returns the two user ids (lexicographic order).
pub fn pick_pair(entries: &[Entry], now: i64, cfg: &QueueConfig) -> Option<(String, String)> {
    let live: Vec<&Entry> = entries.iter().filter(|e| present(e, now, cfg)).collect();
    let mut best: Option<((u64, i64, String, String), (String, String))> = None;
    for i in 0..live.len() {
        for j in (i + 1)..live.len() {
            let (a, b) = (live[i], live[j]);
            if !compatible(a, b, now, cfg) { continue; }
            let (lo, hi) = if a.user <= b.user { (a, b) } else { (b, a) };
            let key = (((a.rating - b.rating).abs() * 1000.0).round() as u64, a.joined_utc + b.joined_utc, lo.user.clone(), hi.user.clone());
            if best.as_ref().map_or(true, |(k, _)| key < *k) { best = Some((key, (lo.user.clone(), hi.user.clone()))); }
        }
    }
    best.map(|(_, p)| p)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status { Waiting, NoRivalNow, Gone }

/// What to tell one queued player.
pub fn status(e: &Entry, now: i64, cfg: &QueueConfig) -> Status {
    if !present(e, now, cfg) { Status::Gone } else if now - e.joined_utc >= cfg.max_wait_secs { Status::NoRivalNow } else { Status::Waiting }
}

#[cfg(test)]
mod tests {
    use super::*;
    const T: i64 = 1_800_000_000;
    fn e(u: &str, r: f64, joined: i64) -> Entry { Entry { user: u.into(), rating: r, joined_utc: T + joined, last_seen_utc: T + joined } }
    fn alive(mut x: Entry, now: i64) -> Entry { x.last_seen_utc = T + now; x }
    fn cfg() -> QueueConfig { QueueConfig::default() }

    #[test]
    fn gap_inside_base_window_pairs_at_once_and_outside_does_not() {
        assert!(pick_pair(&[e("a", 1500.0, 0), e("b", 1590.0, 0)], T, &cfg()).is_some());
        assert!(pick_pair(&[e("a", 1500.0, 0), e("b", 1650.0, 0)], T, &cfg()).is_none());
    }
    #[test]
    fn window_widens_with_waiting_and_both_sides_must_accept() {
        let (a, b) = (e("a", 1500.0, 0), e("b", 1650.0, 0));
        let now = 10; // window = 100 + 50 = 150 for both
        assert!(pick_pair(&[alive(a.clone(), now), alive(b.clone(), now)], T + now, &cfg()).is_some());
        // b just joined: its own window is still 100, so a long-waiting a cannot drag b into a 150 gap
        let b_new = e("b", 1650.0, 10);
        assert!(pick_pair(&[alive(a, now), b_new], T + now, &cfg()).is_none());
    }
    #[test]
    fn cap_is_a_hard_limit_however_long_they_wait() {
        let now = 100;
        let (a, b) = (alive(e("a", 1000.0, 0), now), alive(e("b", 1500.0, 0), now));
        assert_eq!(window(&a, T + now, &cfg()), 400.0);
        assert!(pick_pair(&[a, b], T + now, &cfg()).is_none());
    }
    #[test]
    fn absent_players_are_never_paired_and_report_gone() {
        let (a, b) = (e("a", 1500.0, 0), e("b", 1500.0, 0));
        let now = 60; // nobody sent a heartbeat for 60 s
        assert!(pick_pair(&[a.clone(), b], T + now, &cfg()).is_none());
        assert_eq!(status(&a, T + now, &cfg()), Status::Gone);
    }
    #[test]
    fn a_user_is_never_paired_with_themself_even_with_two_entries() {
        assert!(pick_pair(&[e("a", 1500.0, 0), e("a", 1500.0, 0)], T, &cfg()).is_none());
    }
    #[test]
    fn closest_rating_then_earlier_join_decides_and_order_does_not_matter() {
        let v = vec![e("a", 1500.0, 0), e("b", 1540.0, 1), e("c", 1510.0, 2), e("d", 1520.0, 1)];
        let want = pick_pair(&v, T + 2, &cfg());
        assert_eq!(want, Some(("a".into(), "c".into())));
        // every permutation of 4 entries gives the same pair
        let idx = [0usize, 1, 2, 3];
        fn perms(p: &mut Vec<usize>, k: usize, out: &mut Vec<Vec<usize>>) { if k == p.len() { out.push(p.clone()); return; } for i in k..p.len() { p.swap(k, i); perms(p, k + 1, out); p.swap(k, i); } }
        let mut all = vec![]; perms(&mut idx.to_vec(), 0, &mut all);
        assert_eq!(all.len(), 24);
        for pm in all { let w: Vec<Entry> = pm.iter().map(|&i| v[i].clone()).collect(); assert_eq!(pick_pair(&w, T + 2, &cfg()), want); }
    }
    #[test]
    fn a_strictly_closer_pair_beats_an_earlier_but_farther_one() {
        let v = [e("a", 1500.0, 0), e("c", 1510.0, 2), e("d", 1511.0, 0)];
        assert_eq!(pick_pair(&v, T + 2, &cfg()), Some(("c".into(), "d".into())));
    }
    #[test]
    fn full_tie_is_broken_by_user_ids_not_input_order() {
        let v1 = [e("y", 1500.0, 0), e("x", 1500.0, 0)];
        let v2 = [e("x", 1500.0, 0), e("y", 1500.0, 0)];
        assert_eq!(pick_pair(&v1, T, &cfg()), Some(("x".into(), "y".into())));
        assert_eq!(pick_pair(&v2, T, &cfg()), pick_pair(&v1, T, &cfg()));
    }
    #[test]
    fn waiting_longer_never_removes_an_existing_pair_while_both_stay_present() {
        let (a, b) = (e("a", 1500.0, 0), e("b", 1560.0, 0));
        for now in 0..=120 { let (x, y) = (alive(a.clone(), now), alive(b.clone(), now)); assert!(pick_pair(&[x, y], T + now, &cfg()).is_some(), "t={now}"); }
    }
    #[test]
    fn no_rival_now_after_the_wait_limit_and_not_before() {
        let a = e("a", 1500.0, 0);
        assert_eq!(status(&alive(a.clone(), 119), T + 119, &cfg()), Status::Waiting);
        assert_eq!(status(&alive(a, 120), T + 120, &cfg()), Status::NoRivalNow);
    }
    #[test]
    fn a_rating_far_below_or_above_is_never_matched_across_the_cap_symmetrically() {
        let now = 120;
        for (ra, rb) in [(1000.0, 1401.0), (1401.0, 1000.0)] {
            let v = [alive(e("a", ra, 0), now), alive(e("b", rb, 0), now)];
            assert!(pick_pair(&v, T + now, &cfg()).is_none());
        }
    }
}
