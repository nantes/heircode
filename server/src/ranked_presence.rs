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
pub fn mark_present(sid: &str, player: &str) -> bool {
    let (was, none_left) = { let mut r = reg().lock().unwrap(); let was = r.remove(&(sid.to_string(), player.to_string())).is_some(); (was, !r.keys().any(|(s, _)| s == sid)) };
    if none_left { episodes().lock().unwrap().remove(sid); reasons().lock().unwrap().remove(sid); }
    was
}
/// True while any human of the encounter is absent: the encounter accepts no actions.
pub fn frozen(sid: &str) -> bool { reg().lock().unwrap().keys().any(|(s, _)| s == sid) }
/// Takes the absence when the window ended and the same absence (not a later one) is still current.
pub fn expire(sid: &str, player: &str, generation: u64) -> bool {
    let mut r = reg().lock().unwrap();
    let k = (sid.to_string(), player.to_string());
    if r.get(&k) == Some(&generation) { r.remove(&k); true } else { false }
}
pub const ABSENT_BOTH: &str = "both_players_absent";
pub const RESTART: &str = "server_restart_nobody_returned";
static REASONS: OnceLock<Mutex<HashMap<String, &'static str>>> = OnceLock::new();
fn reasons() -> &'static Mutex<HashMap<String, &'static str>> { REASONS.get_or_init(Default::default) }
static EPISODE: OnceLock<Mutex<HashMap<String, u64>>> = OnceLock::new();
fn episodes() -> &'static Mutex<HashMap<String, u64>> { EPISODE.get_or_init(Default::default) }
pub fn both_absent_episode(sid: &str) -> bool { episodes().lock().unwrap().contains_key(sid) }
fn absent_count(sid: &str) -> usize { reg().lock().unwrap().keys().filter(|(s, _)| s == sid).count() }
/// Total time both humans may be away (from the moment both were absent) before the encounter is annulled.
/// Experimental and configurable: MEOW_RANKED_BOTH_ABSENT_VOID_MS, default 2 min (Ivan's proposal 29 Nov 22:26).
pub fn void_window() -> std::time::Duration {
    std::time::Duration::from_millis(std::env::var("MEOW_RANKED_BOTH_ABSENT_VOID_MS").ok().and_then(|v| v.parse().ok()).unwrap_or(120_000))
}
/// Extra grace when the absence comes from this process having just restored the encounter (our own restart is not an abandonment).
/// Conservative engineering default, configurable (MEOW_RANKED_RESTORE_EXTRA_MS, default 5 min); NOT a value Ivan approved.
pub fn restore_extra() -> std::time::Duration {
    std::time::Duration::from_millis(std::env::var("MEOW_RANKED_RESTORE_EXTRA_MS").ok().and_then(|v| v.parse().ok()).unwrap_or(300_000))
}
/// Starts the absence window for `who`; when it ends and they are still absent and the rival is present, they surrender
/// (existing, approved single-disconnect rule). Once both are absent, an episode starts: nobody surrenders by timer order; if
/// both are not back when the episode ends, the encounter is annulled.
pub fn arm_absence(st: std::sync::Arc<crate::AppState>, sid: String, who: String) { arm_absence_ex(st, sid, who, std::time::Duration::ZERO, false) }
/// `restored`: the absence exists because this process just restored the encounter (own restart), recorded as the annulment reason.
pub fn arm_absence_ex(st: std::sync::Arc<crate::AppState>, sid: String, who: String, extra: std::time::Duration, restored: bool) {
    // Insert the absence and decide on the episode under the same registry lock, so a player who reconnects in between
    // cannot leave an episode behind with nobody absent (review F-04). Lock order: registry, then episodes.
    let (generation, ep) = {
        let mut r = reg().lock().unwrap();
        let generation = *r.entry((sid.clone(), who.clone())).or_insert_with(|| GEN.fetch_add(1, Ordering::SeqCst));
        let count = r.keys().filter(|(s, _)| *s == sid).count();
        let ep = if count >= 2 { let mut e = episodes().lock().unwrap(); if e.contains_key(&sid) { None } else { let g = GEN.fetch_add(1, Ordering::SeqCst); e.insert(sid.clone(), g); reasons().lock().unwrap().insert(sid.clone(), if restored { RESTART } else { ABSENT_BOTH }); Some(g) } } else { None };
        (generation, ep)
    };
    if let Some(ep) = ep {
        let (st2, sid2) = (st.clone(), sid.clone());
        tokio::spawn(async move {
            tokio::time::sleep(void_window() + extra).await;
            // A failed void (for example a transient database error) is retried while the episode is still current.
            while should_void(&sid2, ep) {
                if void_encounter(&st2, &sid2).await { break; }
                tokio::time::sleep(VOID_RETRY).await;
            }
            drop_stale_episode(&sid2, ep);
        });
    }
    tokio::spawn(async move {
        tokio::time::sleep(window()).await;
        if both_absent_episode(&sid) { return; }
        if expire(&sid, &who, generation) {
            st.process_surrender(crate::Envelope { sender_id: who.clone(), message: crate::GameMessage::Surrender }, &sid);
            clear(&sid);
        }
    });
}
/// Technical retry pause after a failed void attempt (not a game rule).
const VOID_RETRY: std::time::Duration = std::time::Duration::from_secs(5);
/// The episode ends in an annulment only while it is the current one and somebody is still away. If both are back, nothing is voided.
pub fn should_void(sid: &str, ep: u64) -> bool { episodes().lock().unwrap().get(sid) == Some(&ep) && absent_count(sid) > 0 }
/// Removes an episode that ended without a void (both back), so it cannot suppress a later single-absence surrender.
fn drop_stale_episode(sid: &str, ep: u64) {
    let mut e = episodes().lock().unwrap();
    if e.get(sid) == Some(&ep) && absent_count(sid) == 0 { e.remove(sid); reasons().lock().unwrap().remove(sid); }
}
/// After a restart (or adopting an orphan) nobody is connected to the restored ranked encounters: every human without a live
/// socket gets the same window to come back, then surrenders. Without this a restored ranked match could stay active forever.
pub async fn arm_unattended(st: &std::sync::Arc<crate::AppState>) {
    let Some(pool) = st.pool.as_ref() else { return };
    let candidates: Vec<(String, Vec<String>)> = st.matches.lock().unwrap().iter().filter(|(_, g)| g.practice_player.is_none() && g.players.len() == 2).map(|(sid, g)| (sid.clone(), g.players.clone())).collect();
    for (sid, players) in candidates {
        let ranked: bool = sqlx::query_scalar("SELECT COALESCE((to_jsonb(lab_matches)->>'ranked')::boolean,false) FROM lab_matches WHERE id=$1 AND state='active'").bind(&sid).fetch_optional(pool).await.ok().flatten().unwrap_or(false);
        if !ranked { continue; }
        for who in players {
            if !st.connections.lock().unwrap().contains_key(&who) && !is_absent(&sid, &who) { arm_absence_ex(st.clone(), sid.clone(), who, restore_extra(), true); }
        }
    }
}

pub fn still_absent(sid: &str, player: &str, generation: u64) -> bool { reg().lock().unwrap().get(&(sid.to_string(), player.to_string())) == Some(&generation) }
/// Returns false only when the void attempt failed and may be retried.
pub async fn void_encounter(st: &std::sync::Arc<crate::AppState>, sid: &str) -> bool {
    let Some(pool) = st.pool.as_ref() else { return true };
    let reason = reasons().lock().unwrap().get(sid).copied().unwrap_or(ABSENT_BOTH);
    let voided = match crate::lab::void_ranked(pool, sid, reason).await { Ok(v) => v, Err(e) => { eprintln!("void_ranked failed for {sid}: {e}"); return false; } };
    if voided {
        clear(sid);
        let game = st.matches.lock().unwrap().remove(sid);
        if let Some(g) = game {
            // No session revocation and no timed wait: the notice travels the ordinary outbound path, like a normal game over.
            for p in g.players.iter() { let _ = st.tx.send(crate::Envelope { sender_id: p.clone(), message: crate::GameMessage::ActionRejected { entity_id: "match".into(), code: if reason == RESTART { "MatchVoidedRestart".into() } else { "MatchVoided".into() } } }); }
        }
        clear(sid);
    }
    true
}
pub fn rival_absent(sid: &str, player: &str) -> bool { reg().lock().unwrap().keys().any(|(s, p)| s == sid && p != player) }
pub fn is_absent(sid: &str, player: &str) -> bool { reg().lock().unwrap().contains_key(&(sid.to_string(), player.to_string())) }
pub fn clear(sid: &str) { reg().lock().unwrap().retain(|(s, _), _| s != sid); episodes().lock().unwrap().remove(sid); reasons().lock().unwrap().remove(sid); }
/// Drops every armed absence/episode record so pending timers become no-ops (used when a pool is closed under them, e.g. test teardown).
pub fn clear_all() { reg().lock().unwrap().clear(); episodes().lock().unwrap().clear(); reasons().lock().unwrap().clear(); }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn an_episode_with_nobody_absent_never_voids_and_is_dropped() {
        // Review F-04 (race A): both absent starts an episode, both reconnect, the episode must not annul a live match.
        let sid = "lab_presence_episode_race";
        clear(sid);
        mark_absent(sid, "a"); mark_absent(sid, "b");
        episodes().lock().unwrap().insert(sid.to_string(), 77);
        assert!(should_void(sid, 77));
        mark_present(sid, "a");
        assert!(should_void(sid, 77), "one still away: annul as proposed");
        // the late insert after both reconnected: registry empty, episode left behind
        clear(sid);
        episodes().lock().unwrap().insert(sid.to_string(), 78);
        assert!(!should_void(sid, 78), "nobody absent: must not void");
        drop_stale_episode(sid, 78);
        assert!(!both_absent_episode(sid), "a stale episode must not suppress a later single-absence surrender");
    }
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
