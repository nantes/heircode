//! Presence of the humans in a ranked encounter: a disconnect freezes the encounter for a window (configurable, provisional);
//! reconnecting inside the window resumes it; when the window ends the absent player surrenders through the existing surrender
//! path (survivors saved, fallen stay fallen, rating settles once in `lab::finalize`).
//! Process-local. Only approved behaviour: freeze then surrender. No freeze budget, no cooldown ladder (those were never approved).
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

static ABSENT: OnceLock<Mutex<HashMap<(String, String), u64>>> = OnceLock::new();
static GEN: AtomicU64 = AtomicU64::new(1);
fn reg() -> &'static Mutex<HashMap<(String, String), u64>> { ABSENT.get_or_init(Default::default) }

/// Provisional default 45 s; override with MEOW_RANKED_DISCONNECT_WINDOW_MS (experimental value, not a final rule).
pub fn window() -> std::time::Duration {
    std::time::Duration::from_millis(std::env::var("MEOW_RANKED_DISCONNECT_WINDOW_MS").ok().and_then(|v| v.parse().ok()).unwrap_or(45_000))
}
/// Idempotent: returns the generation of the (new or existing) absence of `player` in `sid`.
pub fn mark_absent(sid: &str, player: &str) -> u64 {
    *reg().lock().unwrap().entry((sid.into(), player.into())).or_insert_with(|| GEN.fetch_add(1, Ordering::SeqCst))
}
/// True when `player` had been marked absent (so the caller can tell the others they are back).
pub fn mark_present(sid: &str, player: &str) -> bool { reg().lock().unwrap().remove(&(sid.to_string(), player.to_string())).is_some() }
/// True while any human of the encounter is absent: the encounter accepts no actions.
pub fn frozen(sid: &str) -> bool { reg().lock().unwrap().keys().any(|(s, _)| s == sid) }
/// Takes the absence when the window ended and the same absence (not a later one) is still current.
pub fn expire(sid: &str, player: &str, generation: u64) -> bool {
    let mut r = reg().lock().unwrap();
    let k = (sid.to_string(), player.to_string());
    if r.get(&k) == Some(&generation) { r.remove(&k); true } else { false }
}
pub fn clear(sid: &str) { reg().lock().unwrap().retain(|(s, _), _| s != sid); }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn freeze_resume_and_stale_timer_semantics() {
        let sid = "lab_presence_unit";
        assert!(!frozen(sid));
        let g1 = mark_absent(sid, "p1");
        assert_eq!(mark_absent(sid, "p1"), g1, "idempotent");
        assert!(frozen(sid));
        mark_present(sid, "p1");
        assert!(!frozen(sid));
        let g2 = mark_absent(sid, "p1");
        assert_ne!(g1, g2);
        assert!(!expire(sid, "p1", g1), "a timer from an earlier absence must not surrender");
        assert!(expire(sid, "p1", g2));
        assert!(!frozen(sid));
        mark_absent(sid, "a"); mark_absent(sid, "b");
        mark_present(sid, "a");
        assert!(frozen(sid), "the other human is still absent");
        clear(sid);
        assert!(!frozen(sid));
    }
}
