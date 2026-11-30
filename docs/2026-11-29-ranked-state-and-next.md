# Ranked PvP: reproducible state and next steps (local only, nothing deployed)

Branch `integ-epic-1`. Scope of every claim below: local demo and embedded PostgreSQL. No production, no deploy, no `practice_demo_a`.

## What exists (verified locally, with the script that shows it)
- Ranked queue: pair, both ready, start once, locks, rating settle once (`ranked_pair_creation`, `http_ranked_queue`).
- Real client (`/?hosted=1`): equip, save lineup, queue link, ready, open, board, elimination, result with rating line.
- Breeding path in the real client: cross, train, advance days, equip, queue, board, permanent death and chip destroyed (`un-mature.mjs`, `un-kill.mjs`). Founders and chip inventory are seeded (`MEOW_DEMO_UNSEEDED` only skips equipment and lineup).
- Single absent human: provisional 45 s window, then surrender. Both absent: one episode (default 2 min), annulled unless both return; reason recorded (restart vs real absence); `/me/last-voided` (24 h, provisional).
- Rival-away notice, paused controls (server also rejects), reload while away shows the same state, annulment notice reaches the client over the ordinary outbound channel.

## Reproduce
- Rust: `cd server && cargo test --offline --features private-hosted <name>`; PG tests are `--ignored` and need `DATABASE_URL` (see `epic-pg3.mjs`: ranked_pair_creation, http_ranked_queue, ranked_both_absent_policy_scenarios; `epic-pg.mjs`: W2 and baseline).
- Client: `cd client && npx tsc --noEmit && npx vitest run && npx vite build`.
- Demo and browser runs: `local_ranked_demo_server` test with `MEOW_DEMO_OUT`, `MEOW_DEMO_DIST`, optional `MEOW_DEMO_UNSEEDED=1`; scripts `rq-*.mjs`, `un-*.mjs` (copies in the delivery folder).

## Provisional, local, not approved
45 s single-absence window; 5 min restore margin after a restart; 24 h annulment notice retention. AG freeze budget and cooldown ladder are not wired.

## Open, not decided
- Present player reloads while the rival is already absent: sequence and consequence recorded in `2026-11-29-ranking-queue-integration-gaps.md`; no recommendation yet.
- Band A right after a first win (1500 to 1662 is the standard Glicko-2 result, verified independently); championship format; decay and queue numbers; name and theme.
- Legacy local mode (Liga B, Copa, BOT) is only relabelled in the hosted panel, not removed.

## Known gaps, by risk
1. Process failure: single process, in-memory queue and timers. A kill (SIGKILL) of the real server in the middle of a ranked match and the restart path have only been exercised by tests that simulate shutdown, not by killing the process. Highest value next.
2. A confirmed external outage is not detected; only our own restart vs absence is recorded.
3. Wide suite: `cargo test --offline --features private-hosted` at commit after 1bfe04f: 528 passed, 0 failed, 68 ignored (the ignored ones need PG and are run through the harness scripts; only the ranked ones and W2/baseline were run). AG mutants not run by me.
4. Annulment notice relies on the connection being open; a disconnected client only gets it from `/me/last-voided`.
5. UI flag for "rival away" lives in the tab; after a reload it is rebuilt from the server message at re-join.

## Next reliability unit (proposed, no policy change)
Run the real server binary against embedded PG, start a ranked match with two clients, SIGKILL the server in three moments (during queue ready, mid-match with both present, mid-episode), restart, and assert from the DB and the client: no double settle, no revived dead unit, locks released or held consistently, queue state sane. Report what fails before fixing.

## SIGKILL results (local, real server process, embedded PG, `kill9.mjs`, `run-e.sh`)
- Queue-ready kill: queue is memory only and is lost; no match, no locks; rejoin starts one new match. Pass (UX: nothing tells the players the queue was lost).
- Mid-match kill, both return inside the episode: step before the kill preserved, play continues, no annulment, locks held, no rating. Pass.
- Mid-match kill, nobody returns: annulled once, no rating change, locks 0, nobody killed or revived. Pass.
- Double kill during the episode: still one annulment; the episode clock restarts at each restore, so repeated crashes lengthen the window. No state damage. Pass.
- Kill at 7.4 s and 7.9 s of an 8 s single-absence window: restart finds both absent, annulled once (reason server_restart_nobody_returned). Kill at 8.4 s (surrender already settled): no second settlement, ratings stay version 1, locks 0. Pass.
- Not covered: a kill inside the settlement transaction itself (the window is milliseconds; the runs above did not prove they landed in it). Not covered: the "rival away" notice clearing on both clients after a restart return. Restarts take about 26 s here because the demo is started through cargo test.

## Crash inside settlement (test-only crash point)
- Mechanism: `crash_point()` in `server/src/lab.rs`, compiled only with `cfg(test)` and armed by `MEOW_TEST_CRASH_AT`; a normal `cargo build` contains no trace of it (checked with `strings` on the binary). Points: `settle_before_commit` (after ratings, state and lock release, before COMMIT) and `settle_after_commit`. Evidence of the point reached: `CRASH_POINT_REACHED <name>` in the server log.
- before commit: at death the DB shows the match active, no ratings, 2 locks (rolled back). After restart: completed, one rating per player at version 1, one applied row per player, locks 0. Recovery finished the settlement once. Why it completed instead of being annulled after the restart is not established (the surrender decision may have been saved before the process died).
- after commit: at death the DB shows completed, ratings applied once, locks 0. After restart nothing changes.
- Rival-away notice: after a restart, when both return, both clients show an empty notice (checked); the controls follow whose turn it is.

## Limitation (not changed): restarts extend absence
Each restore starts a fresh episode clock, so repeated crashes or restarts lengthen the time a both-absent encounter can wait. Observed with a double kill. No policy change made.

## Why the before-commit crash ends completed (reconciled)
- Order: the terminal decision is first saved durably (`lab::stage` into `lab_pending_results`, `effects_applied=false`), then `finalize` applies effects. `lab::recover` / `recover_one` re-run every row with `effects_applied=false` at restart and on resume, and tell the caller the match is decided, so the absence policy is never reached for it.
- Evidence (/tmp/kill9-F2.log, point `settle_before_commit`): at death the pending row exists with `effects_applied=false` and a surrender by demo_bruno; match active, no ratings, 2 locks. After restart: same row `effects_applied=true`, match completed, locks 0, ratings once at version 1.
- Limit: tested with a surrender decision. A non-surrender victory shares the same recovery path; at DB level it is covered by an existing test (stage, failed finalize with injected failure, recover, finalize: chip destroyed once, no double effect). No new process-level case was added because it would not exercise different code.
- Harness error: the first `has_surrender` column in the snapshot used a wrong jsonb path and printed false; the message text shows the surrender. Harness bug, not product.

## Queue lost on restart: client notice (verified locally)
- Server queue is memory only; after a restart a poll returns `not_queued`. The queue page now shows "Ya no estás en la cola: el servidor no conserva tu lugar. Volvé a buscar." when a poll finds not_queued after the page was in waiting, pair_found or rival_left. It does not claim a cause (the client cannot tell restart from other losses). The text stays until the player acts; Join stays enabled; leave shows the plain text again.
- Client only: no change to queue, rules or policy. Persisting the queue is a product proposal, not done.
- Evidence: kill9.mjs SC=Q, real server and two real pages kept open through SIGKILL + restart (harness re-injects the new session cookie because demo tokens regenerate): both pages show the notice, rejoin goes to searching, leave clears it. Screenshot /downloads/rq-kill9-shots/Q-alba-after-restart.png (final pass, shows the persisted notice, Buscar rival enabled).

## Checkpoint (30 Nov, 01:00) and how to reproduce
- Branch `integ-epic-1`, last code commit `0ea67f0` (queue lost notice); later commits are docs only. No deploy, no production, no practice_demo_a.
- Reproduce kill/restart evidence (local, needs the harness dir with node_modules and embedded PG; copies of the scripts are kept next to this doc): `SC=<A|B|C|D|E|F|Q> [VOID=ms WIN=ms OFFSET=ms CRASH=settle_before_commit|settle_after_commit] node kill9.mjs`. Clean first: kill the demo server, `pg_ctl stop -m immediate` on /tmp/pgdemo, remove /tmp/.s.PGSQL.55442* and /tmp/demo-tokens2.json. F needs a `cfg(test)` build (it runs through `cargo test`), which is how the crash points stay out of normal builds.
- Open and deliberately not worked on: band A after one win (product decision, alternatives sent to Main); external confirmed outage detection (needs a source of truth that does not exist locally); kill inside void_ranked / match start (same recovery pattern as settlement, little new coverage); reload during absence and restarts extending absence (registered, no policy change); persisting the queue (product proposal); promotion/relegation notice (preparable, not a priority).
- Provisional local values, not approved: 45 s single window, 5 min restore margin, 24 h voided-notice retention, band_a_min 1600.
