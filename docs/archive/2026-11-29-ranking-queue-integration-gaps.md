# What is missing to integrate rating and queue into the real path (2026-11-29)
Status: gap analysis from code read (grep and targeted reads), not a design approval. Nothing here is deployed or wired.

## Built locally, unwired, tested
- rating.rs: Glicko-2 update (checked against the published example), decay projection, bands. 12 tests.
- rating_store.rs: user_ratings with version, rating_applied_matches, apply_in_tx (lock row, idempotent per (user, match), atomic with caller's transaction). 3 pure + 4 isolated-PostgreSQL tests; removing the row lock makes the concurrency test fail.
- rating_queue.rs: pure pairing policy. 11 tests.
Evidence: 466 passed in the non-cooperation chunk after adding all three (49 ignored need PostgreSQL); earlier 491 passed overall before rating_queue (+11 now expected, slow cooperation tests not rerun because they do not depend on these modules).

## Gaps, by what they depend on
Independent of the match-lifecycle track (can be built and tested locally):
1. Identity binding: ratings are keyed by user_id text; the real path knows the verified player id (web_identity::VerifiedPlayer) only inside handle_socket. A mapping rule from verified id to rating key is needed, and one-ranking-per-user means the id must be stable across sessions. Not read in depth.
2. Coexistence with the old ranking: ranked.rs already has tiers, LP, divisions, weekly decay and season code, and main.rs inserts a score into `rankings` on GameOver. The approved plan says existing systems stay until removal is approved, so the new rating must run beside them or the old one must be explicitly retired. This is a decision about removing code, not an engineering default.
3. Rating period and results input: glicko2_update works per period with a list of results; the game produces one result per match. A rule is needed (one-match period vs batching). Experimental, unmeasured.
4. Presence/heartbeat for the queue and a loop that calls pick_pair on a timer; the current Matchmaker is FIFO by loadout, with no clock.
5. Display: a read-only endpoint or WebSocket message that returns rating_store::display, plus client text for provisional state and absence. Needs the client.
6. Anti-abuse (rematch, collusion, smurf accounts): open product rule; the module treats any valid match equally by decision.
7. Parameters are all experimental and unmeasured: tau 0.5, band_a_min 1500, decay 42/5/120, queue 100/5 per s/400/20 s/120 s. Population size, match length and disconnect rate are unknown.

Depends on the match-lifecycle track (do not implement in parallel):
8. Where rating is applied. The natural call site is inside settlement, using apply_in_tx in the settlement transaction so deaths, rewards and rating commit together or not at all. This is exactly the settlement atomicity/idempotency the lifecycle track owns. Until the lifecycle branch is reviewed, the integration point and the transaction boundary are unknown.
9. PvP itself. The hosted path builds the rival server-side and refuses another participant account as rival (guard in hosted_encounter.rs). Real PvP needs a human-vs-human encounter with two owner sessions, two writers, and a lease model that today assumes one owner session. That is a lifecycle and writer-ownership change, so it belongs after the lifecycle track's findings.
10. Disconnect (Unit D): freeze window then surrender, survivors kept. Interacts with surrender, checkpoints and the lease. Contract only; do not fix rules (permadeath, surrender result) as already approved.
11. Match validity for rating ("valid ranked match"): which endings count (surrender, disconnect, draw) must agree with the settlement states the lifecycle track defines.

## Proposed order once the lifecycle track lands
A) Review the lifecycle branch. B) Decide the settlement hook (apply_in_tx inside it). C) Identity binding and read-only display. D) Presence + timed pairing loop, local only. E) Human-vs-human encounter behind a flag. F) Disconnect state machine on top of the lifecycle recovery model. No deploy until integration QA covers the whole path with a segregated test account.

## Open product case (not decided): present player reloads while the rival is already absent

Observed locally (demo timings: single window 8 s, both-absent episode 5 s). Sequence: rival closes the tab and their individual window starts; the present player reloads before that window ends; both are absent for a moment, so a both-absent episode starts; the present player returns, the rival does not; the episode ends in annulment (no winner, no rating change) instead of a surrender win for the player who stayed.
This follows the accepted rule ("both absent: if both return it continues, otherwise annulled"). It is recorded for a later product proposal with short scenarios. No exception was implemented, because one could favour whoever left first. The exact order of events should be confirmed again before recommending anything.
