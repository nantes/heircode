# Ranking coexistence and integration contract (local, nothing deployed)

## Decision
- Glicko-2 (rating.rs, rating_store.rs) does NOT duplicate a live system. `ranked.rs` (LP tiers S-F) has, per grep, no importer outside itself and no persistence: unused code, no stored data to migrate. Left in place (no deletion); retiring it is a later, reversible cleanup.
- Legacy `rankings` table (written on GameOver, GET /rankings) and league.rs/club.rs/championship.rs (league tiers A/B vs bots) are untouched. Separate concerns.
- New data is additive only: `user_ratings`, `rating_applied_matches`. Rollback = ignore/drop two new tables; no existing table changes.
- Naming rule: "league tier A/B" = existing club league; "rating band A/B" = rating.rs. UI/API must say "band" for ratings.
- Key: the verified session id (`VerifiedPlayer::id()`), taken only from the session, never from request input.

## Integration contract
- Display (done locally): GET /me/rating, read-only, session player only. Returns {state, rating, band, provisional_note, days_absent, grace_days_left, decayed_points} or {state:"unavailable", reason}. Reading never creates a row.
- Settlement (depends on the match-lifecycle track): after a valid ranked PvP result, call `rating_store::apply(pool, user, match_id, ...)` per participant; idempotent by match_id. Needs the lifecycle track to define "valid ranked match" and disconnect.
- Queue/presence (rating_queue.rs): pure core; needs a heartbeat source and a match-start path that accepts a participant rival (current guard in hosted_encounter.rs refuses it; lifecycle-track-dependent).
