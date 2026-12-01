# EPIC-PLAN: Meow Hosted Server — Trustworthy Match Lifecycle and Recovery

Branch: `epic/trustworthy-match-lifecycle`  
Baseline tag (immutable): `baseline-practice-1425` (`54aa31753033f7651756a41b17537c9dc98dd064`, see `BASELINE.txt`)  
Starting HEAD: `07a4962` (`main`)

---

## 1. Scope, Product Context, and Authority Hierarchy

### Authority Hierarchy
1. **Primary Authority (the epic plan document, `BASELINE.txt`) & Approved Direction (`DECISIONS.md` 2026-11-29)**:
   - Core rules: permadeath (`0 HP = permanent death`, no silent resurrection/replenishment) must never be altered to satisfy tests.
   - Modes:
     - **Consequence-free practice** vs bots (`lab_matches.free_practice = TRUE`, kill switch `MEOW_FREE_PRACTICE_DISABLED=1`).
     - **Normal / hosted competition** (`free_practice = FALSE`), persisting permanent casualties, destroyed class chips, `lab_outcome_units`, and `club::settle`.
     - **PvP direction**: bounded online matchmaking queue, one ranking per user, A/B as rating bands (legacy multi-week fixture/championship schedules in `docs/` and `shared_league.rs` are historical and NOT required), bounded freeze on disconnect then surrender with survivors kept.
2. **Historical Context (`DECISIONS.md`, `docs/2026-11-25-*.md`, `docs/2026-11-29-*.md`)**:
   - Used to understand prior engineering guarantees, threat surfaces, and schemas (the private web pilot package), without overriding the 2026-11-29 direction.

### Decided vs. Open / Configurable Items
- **Owner-Decided (do not reopen)**:
  - Permadeath (`hp <= 0` => permanent unit loss and class chip destruction in non-free matches).
  - Consequence-free practice vs bots with runtime rollback kill switch `MEOW_FREE_PRACTICE_DISABLED`.
  - PvP exclusively between online, similarly ranked players; one ranking per user; A/B as rating bands.
  - Bounded freeze window on PvP disconnect, followed by automatic surrender preserving surviving units.
  - Inactivity decay exists conceptually (decay never touches units, rosters, or lineage).
- **Open / Configurable Proposals (never present as decided)**:
  - Disconnect freeze window length (e.g., configurable `N` seconds), per-match reconnect cap, and repeat-abandon cooldown schedule.
  - Rematch-abuse / collusion rule.
  - Provisional / permanent game name and AI thematic justification for breeding, training/repertoire closure, and rebuilds.
  - Experimental rating/decay parameters in `docs/2026-11-29-inactivity-policy-proposal.md` (`42` days grace, `5`/day decay, `120` cap, `1100` floor, Glicko-2 idle period `phi' = sqrt(phi^2 + sigma^2)` with 7-day period, `0.06` volatility, `350` cap, `110` provisional threshold).

### Platform Context
- This epic is executed natively on **Windows x64** (`rustc 1.96.1`, `x86_64-pc-windows-msvc`) using an ephemeral official **PostgreSQL 18.7** (`postgresql-18.7-2-windows-x64-binaries.zip`) runtime initialized and destroyed locally outside the repository.
- Per the epic plan document and the source handoff note, native Windows packaging/Linux runtime equivalence is explicitly noted in our verification boundary (server/DB protocol tests run on native Windows + real PG 18.7; Linux `SIGKILL`/filesystem symlink parity is noted where platform-specific).

---

## 2. Real Match Lifecycle Map (Code-Traced)

### 2.1 Creation & Enrollment (`hosted_encounter.rs`, `web_identity.rs`, `lab.rs`)
- **HTTP Entrypoint**: `POST /me/encounters/practice` in `web_identity::scoped_router` (`server/src/web_identity.rs:286-316, 325`) behind `require_session` (`web_identity.rs:94-114`), checking exact `Origin`, single `meow_session=` cookie, `Content-Type: application/json`, `#[serde(deny_unknown_fields)]`, `player.is_active()`, and `!state.checkpoint.writes_blocked()`.
- **Transaction Serialization (`hosted_encounter::start_practice_core`, `server/src/hosted_encounter.rs:126-677`)**:
  1. Pre-flight checks: `MEOW_FREE_PRACTICE_DISABLED=1` gate (`138-143`), `writes_blocked()`, `hosted_writer_registry()`, `pool`, `lab::enabled() && lab_equipment::enabled()`, `valid_request_id` (16–64 lowercase ASCII hex), `1..=3` choices, not `MEOW_LAB_PRACTICE_PLAYER`.
  2. Begins PG tx (`READ COMMITTED`) and locks `SELECT id FROM lab_players WHERE id=$1 FOR UPDATE` (`202-207`).
  3. Idempotency check in `meow_encounter_requests(owner_id, request_id)` (`209-230`): if found, checks `lab_matches.state`:
     - `'active'` -> checks `registry.route(pool, &match_id)` & `state.matches` -> `IdempotentReady` (`200`) or `OtherInstance` (`409`).
     - `'completed'` -> `Conflict("RequestAlreadyCompleted")` (`409`).
  4. Active-match exclusion (`232-244`): rejects with `409 ActiveMatchExists` if `lab_matches m JOIN lab_match_units u` has `state = 'active'` for `player`.
  5. Club load & opponent resolution (`246-339`): `club::load_tx(&mut tx, player)` (`FOR UPDATE` on `meow_clubs`), verifies `expected_day` and `club::validate_club`. Resolves `opponent` via `club::scheduled_opponent_tx` (when `mode != "friendly"`), `club.competition.opponent`, or `MEOW_LAB_PRACTICE_PLAYER`. Enforces `opponent != player` and checks `NOT EXISTS(SELECT 1 FROM meow_private_accounts WHERE owner_id=$1)`. Locks opponent `lab_players FOR UPDATE`, verifies opponent has no active match, loads `club_b`.
  6. Unit/chip locking & snapshot (`341-515`): locks player's alive, non-retired, unlocked `lab_owned_units FOR UPDATE OF o`, validates `preparation::prepare`, locks rival `lab_owned_units / lab_chip_assignments / lab_class_chips FOR UPDATE OF o,c,a` (`LIMIT 3`), inserts `lab_matches(id, 'active', free_practice)`, runs `lab_equipment::snapshot` -> `lab_match_chips`, inserts `lab_unit_locks` and `lab_match_units`.
  7. Initial state & lease (`517-578`): builds `Match { practice_player: Some(opponent), state: initial (tick=0), players }`, inserts `lab_checkpoints(match_id, payload)`, acquires lease via `experimental_match_lease::acquire_in_tx(&mut tx, &sid, &registry.owner)`, inserts `meow_encounter_requests`, commits tx (`DB_DEADLINE = 4s`).
  8. Post-commit publication (`644-675`): registers lease in `WriterRegistry::register_committed`, `allow_players`, inserts into `state.matches`, broadcasts `MatchFound` + `GameState`.
- **Legacy / Non-hosted creation path (`lab.rs:13-112, 244-255`)**: `lab::join_selected` / `lab::practice` -> `lab::enroll_pair`. Creates `lab_matches` + `lab_checkpoints`, commits tx, inserts into `state.matches`, **does not acquire `meow_writer_leases` or write `meow_encounter_requests`**. Used in tests and non-hosted loopback mode; disallowed on hosted WS by `main.rs:899`.

### 2.2 Admission & Routing (`existing_match_admission.rs`, `web_identity.rs`, `main.rs`)
- **HTTP `GET /me/match`**: `existing_match_admission::inspect_with_reason` (`server/src/existing_match_admission.rs:13-26`) verifies `player.is_active()`, `!writes_blocked()`, queries active `lab_matches` for `player.id()`:
  - `0` matches -> `Admission::Waiting`
  - `1` match -> checks `state.checkpoint.hosted_route(pool, id)` (lock-free `WriterRegistry::route` using `guard_read`), then checks `state.matches` contains `(id, player)` -> `Ready { match_id }` or `OtherInstance` or `Unavailable(NotLoaded)`.
  - `>1` matches -> `Unavailable(MultipleActive)`.
- **WebSocket `/ws` upgrade gate (`web_identity.rs:106-109`)**: If `sessions.writer` is configured, queries active matches for `player.id()` and returns `503 SERVICE_UNAVAILABLE` if any active match lacks `registry.route(pool, &id)`.
- **In-socket `LabInspect` (`main.rs:927-936`)**: If player has an in-memory match, verifies `hosted_route(pool, &sid)` (revoking players & removing match on loss) and re-emits `MatchFound` + `GameState`; otherwise falls back to read-only `lab::inspect`.

### 2.3 Lease & Writer Ownership (`experimental_match_lease.rs`, `experimental_hosted_service.rs`)
- **Schema (`experimental_match_lease.rs:4`)**: `meow_writer_leases(match_id TEXT PRIMARY KEY, owner TEXT NOT NULL, token BIGINT NOT NULL, expires_at TIMESTAMPTZ NOT NULL)`.
- **Operations (`experimental_match_lease.rs:5-38`)**:
  - `acquire` / `acquire_in_tx`: `INSERT ... VALUES(..., 1, clock_timestamp() + interval '30 seconds') ON CONFLICT(match_id) DO UPDATE SET owner=EXCLUDED.owner, token=meow_writer_leases.token+1, expires_at=clock_timestamp() + interval '30 seconds' WHERE meow_writer_leases.expires_at <= clock_timestamp() RETURNING token`.
  - `renew`: updates `expires_at = clock_timestamp() + '30 seconds'` only when `(match_id, owner, token)` match AND `expires_at > clock_timestamp()`.
  - `guard`: `SELECT owner, token, expires_at > clock_timestamp() AS live FROM meow_writer_leases WHERE match_id=$1 FOR UPDATE` inside the checkpoint transaction.
  - `guard_read`: same query without `FOR UPDATE` for read-only `/me/match` and `/ws` routing checks.
  - `release_one`: deletes from in-memory `WriterRegistry.leases` and sets `expires_at = clock_timestamp()` for matching `(match_id, owner, token)` with 2s timeout.
- **In-memory `WriterRegistry` (`experimental_match_lease.rs:19-39`)**: tracks `leases`, `revoked_players`, and monotonic `player_epochs` (so an old WebSocket reader/writer/lifetime loop observes epoch bump even if `allow_players` re-enables the player after recovery).

### 2.4 Checkpoints & Turn Execution (`main.rs`, `match_checkpoint.rs`)
- **Wire gating (`main.rs:899, 941-959`)**: When `state.checkpoint.is_hosted_writer()`, `/ws` rejects everything except `GameMessage::LabInspect` and `GameMessage::TurnAction { match_id, expected_tick, action }` (`HostedOperationUnavailable`). `TurnAction` checks socket bound `session_id == match_id` and calls `process_action_at(..., Some(expected_tick))`.
- **Action processing (`main.rs:427-672`)**:
  1. Checks `writes_blocked()`. Acquires `self.matches.lock().unwrap()`.
  2. Checks `expected_tick == current_match.state.tick` (`StaleTick` on mismatch).
  3. Clones `before_match`. Validates turn owner, equipped skills, rules, terrain/pits/walls, rotation, and win/draw condition. Advances `tick += 1`.
  4. Calls `self.checkpoint.checkpoint_typed(session_id, current_match, terminal_msg)` (`main.rs:660`).
  5. **On Error**: Restores `*current_match = before_match`.
     - `OwnershipLost` (`is_hosted_writer()`): `hosted_revoke_players(&players)`, removes `session_id` from `matches` (does NOT trip `writes_blocked`).
     - `NotCommitted(_)`: rejects action (`CheckpointUnavailable`), leaves `matches` and `writes_blocked` untouched.
     - `Unavailable(_)`: calls `checkpoint.block_writes()`, rejects action (`CheckpointUnavailable`).
  6. **On Commit**: Emits `durable_events` (wall/pit consequences), emits `GameState` + (`publish_lab_result` for `lab_*` when `lab::enabled()`, else broadcasts `game_over_msg`), removes finished match from `matches`.
- **`CheckpointStore::checkpoint_typed` (`match_checkpoint.rs:41-56`)**:
  - Reads `lease = registry.token(sid).ok_or(OwnershipLost)` when `HostedDatabase`.
  - Spawns OS thread + single-thread Tokio runtime, applies `CHECKPOINT_DEADLINE = 5s`: connects fresh `PgPool`, opens tx, calls `guard(&mut tx, &lease)` (`FOR UPDATE`), locks `lab_checkpoints FOR UPDATE`, runs `validate_checkpoint_update(&prior, &game)` (no tick regression, no same-tick divergence), checks `lab_pending_results` consistency (no post-terminal tick advance, no conflicting result), updates `lab_checkpoints`, inserts `lab_pending_results` on terminal (`ON CONFLICT DO NOTHING`), sets `committing_inner = true`, calls `tx.commit().await`, closes pool.

### 2.5 End, Settlement & Pending Effects (`main.rs`, `lab.rs`, `club.rs`)
- **Deferred async settlement (`AppState::publish_lab_result`, `main.rs:357-396`)**:
  - Loop 1: `lab::stage(&pool, &sid, &final_state, &message)` (idempotent insert/verify into `lab_pending_results`). (Test hook `MEOW_LAB_PAUSE_AFTER_JOURNAL=1` pauses here.)
  - Loop 2: `lab::finalize(&pool, &sid, &final_state, &message, false)` -> marks `effects_applied = TRUE` -> `registry.release_one(&pool, &sid)` -> broadcasts receipt (`GameOver` / `MatchDraw`). (Test hook `MEOW_LAB_PAUSE_AFTER_EFFECTS=1` pauses before marking `effects_applied`.)
- **Transactional settlement (`lab::finalize`, `lab.rs:116-177`)**:
  - Begins tx, locks `SELECT state, outcome, free_practice FROM lab_matches WHERE id=$1 FOR UPDATE`.
  - If `status == "completed"`: checks stored `outcome == serialized` (if equal, returns stored receipt idempotently; else returns `"conflicting finalization"`).
  - Validates participant rows (`lab_match_units`), winner survival, opponent elimination / surrender roster agreement / draw rules (`hp<=0` all or `tick >= 600`).
  - **If `free_practice == true` (`155-161`)**: updates `lab_matches(state='completed', outcome=serialized)`, deletes `lab_unit_locks`, commits, returns receipt (NO `lab_outcome_units`, NO `lab_owned_units` death, NO `lab_class_chips` destruction, NO `club::settle`).
  - **If `free_practice == false` (`162-176`)**: verifies `lab_owned_units.life_state == 'alive' FOR UPDATE`, inserts `lab_outcome_units`, marks chips `destroyed=TRUE` + deletes `lab_chip_assignments` for `hp <= 0`, sets `lab_owned_units.life_state = 'dead'` for `hp <= 0`, calls `club::settle` (sorted player lock order, `competition.result`, `club.advance()`, `expire()`), updates `lab_matches.state='completed'`, deletes `lab_unit_locks`, commits.
- **Startup recovery (`lab::recover`, `lab.rs:194-206`)**: queries `lab_pending_results WHERE NOT effects_applied ORDER BY match_id`, runs `finalize` then sets `effects_applied = TRUE`.

### 2.6 Surrender & Disconnect (`main.rs`, `experimental_hosted_service.rs`)
- `AppState::process_surrender` (`main.rs:398-422`): verifies `Envelope` sender is participant, finds living opponent as winner, builds `SurrenderOutcome` preserving living units in `survivors` and dead in `casualties`, checkpoints with `Some(&result)`, sends `GameState`, calls `publish_lab_result`, removes from `matches`.
- **Current Hosted WS restriction**: `main.rs:899` blocks `GameMessage::Surrender` on hosted WS (`is_hosted_writer()` only allows `LabInspect | TurnAction`). Only `portable_lab::finish` or direct internal calls reach `process_surrender` on hosted instances right now.
- **Disconnect cleanup (`main.rs:982-992`)**: decrements `connections`; on last socket of a player, removes non-lab practice matches (`!lab::enabled()`) and calls `MatchmakingLeave`. Active `lab_*` matches stay alive; `HostedService` `bot_loop` (`experimental_hosted_service.rs:165`) pauses bot turns while no human player for that match is in `state.connections`.

### 2.7 Free Practice & Rollback Switch (`hosted_encounter.rs`, `lab.rs`, `web_identity.rs`)
- `POST /me/encounters/practice` accepts `free_practice: bool` (`web_identity.rs:301-307`), dispatching to `hosted_encounter::start_free_practice`.
- `MEOW_FREE_PRACTICE_DISABLED=1` rejects **new** `free_practice=true` starts (`StartOutcome::Unavailable("FreePracticeDisabled")`) while leaving already active free-practice matches settleable via persisted `lab_matches.free_practice` column.

### 2.8 Restart, Rolling Deploy, Orphan Adoption & Shutdown (`experimental_hosted_service.rs`, `private_hosted_runner.rs`)
- **Startup (`HostedService::restore`, `experimental_hosted_service.rs:77-205`)**:
  1. Connect pool (`DB_DEADLINE = 2s`), run migrations (`match_checkpoint`, `club`, `experimental_match_lease`, `hosted_encounter`).
  2. Within 60s budget: if `lab_pending_results` exists and `lab::enabled()`, run `lab::recover(&pool)`.
  3. Fetch `SELECT id FROM lab_matches WHERE state='active'`. Loop up to `MEOW_CLAIM_WINDOW_SECS` (default/max `40s`, sleeping `2s` per pass) trying `registry.claim(&pool, &id)` so newly started instances can wait out a prior crashed instance's 30s lease TTL.
  4. Call `match_checkpoint::restore(&pool, &state)`, which validates snapshots & skips matches not currently owned by `registry.route(...)`. On startup error, releases acquired leases and closes pool.
  5. Spawns `renewal` loop (every `10s`: `renew_or_stop` -> on lost leases evicts those matches & revokes their players; on DB error/timeout calls `stop_local`; then runs `adopt_orphans`) and `bot_loop` (every `350ms`).
- **Shutdown**: `HostedService::serve_until` (`241-255`) sets `stop_local` on shutdown signal before HTTP drain, then calls `HostedService::shutdown` (aborts loops, `release_owned`, closes pool). Note `private_hosted_runner.rs:104` uses manual `axum::serve(...).with_graceful_shutdown(...)` instead of `serve_until`.

---

## 3. Failure Model, Fairness Assumptions, and Unproven Boundary

### 3.1 Failure Model (What Proofs Apply To)
- **Process model**: Crash-stop (`SIGKILL`/sudden termination) and restart of server instances at any instruction boundary (including pre-commit, post-commit/pre-publish, mid-journal, mid-finalize, mid-shutdown). Processes may also experience bounded scheduling stalls or GC/IO pauses longer than `lease_ttl` (`30s`) before resuming.
- **Network / Messaging**: Client and server messages may be duplicated, reordered, delayed, or dropped; clients may open multiple concurrent tabs/sockets or reconnect during/after failover; old clients may hit new servers or feature-gated flags (`MEOW_FREE_PRACTICE_DISABLED`, legacy JSON saves).
- **Concurrency**: Multiple active HTTP/WS requests for the same or different accounts; multiple server instances overlapping during rolling deploy or post-expiry takeover; concurrent `publish_lab_result` and `lab::recover`.
- **Database semantics**: PostgreSQL `READ COMMITTED` for transactional mutations, leases, checkpoints, and settlement (`REPEATABLE READ READ ONLY` for `lab::inspect`); transient DB unavailability, connection pool exhaustion, row-lock contention past `DB_DEADLINE` (`2s`/`4s`/`5s`), deadline before `COMMIT` vs unknown outcome after `COMMIT` initiated.
- **Clock assumptions**: Lease validity and expiry depend **exclusively** on PostgreSQL server `clock_timestamp()` (`meow_writer_leases`); host wall clocks (`Instant::now()` for 2s/5s timeouts and 10s renewal cadence) affect only liveness/local revocation timing, assuming bounded clock drift rate (no arbitrarily frozen monotonic clock while claims stay alive).

### 3.2 Fairness Assumptions for Liveness
- **F1 (Eventual DB Reachability)**: After any transient outage or lock contention, PostgreSQL eventually becomes reachable and completes single-match transactions within `< DB_DEADLINE`.
- **F2 (Eventually Live Healthy Owner)**: At least one unblocked server instance eventually remains running for at least `lease_ttl + RENEW_INTERVAL` (`40s`) to adopt orphans and complete `lab::recover` / settlement.
- **F3 (Clean Crash / No Infinite Renewal Zombie)**: A partitioned or crashed process eventually stops renewing its lease or aborts writes on failed `renew_or_stop`.

### 3.3 Explicitly Out of Model / Unproven
- Multi-primary or asynchronously replicated PostgreSQL split-brain (where PostgreSQL itself violates single-copy linearizability or loses committed WAL).
- Byzantine / malicious database administrator or corrupted disk/JSON rows outside schema checks.
- Client-side UI correctness, Phaser rendering, visual layout, gameplay balance, or human fun.
- Windows vs Linux kernel-level edge cases (`#[cfg(unix)]` symlink checks in `attach_client`, OS-level `SIGKILL` timings) — specifically Windows PG 18.7 is used for local verification here, so Linux-specific container runtime behavior is untested in this run.
- Public internet anti-DDoS / per-IP fair rate limiting (`private_access.rs` uses global ceilings for tiny invited private cohorts).

---

## 4. Safety and Liveness Invariants

| ID | Type | Property Statement | Primary Code Paths |
|---|---|---|---|
| **S1** | Safety | **Single Active Match per Player**: At no time does PostgreSQL contain >1 `lab_matches.state='active'` match for a `player_id` (via `lab_match_units` or `lab_unit_locks`), nor does an active unit appear unlocked or locked to two matches. | `hosted_encounter.rs:232-244`, `existing_match_admission.rs:18-25`, `lab_schema.sql:22-25` |
| **S2** | Safety | **Single Linearizable Writer / Lease Fencing**: Only the instance holding a live `(owner, token)` row in `meow_writer_leases` can commit a checkpoint or enqueue `lab_pending_results`; any stale instance loses at the `guard` row lock and evicts the local match. | `experimental_match_lease.rs:5-18`, `match_checkpoint.rs:48-55` |
| **S3** | Safety | **Monotonic Non-Forking History**: Persisted `lab_checkpoints.payload.state.tick` never decreases, never forks at equal `tick`, and never advances or alters its outcome once `lab_pending_results` exists for that match. | `match_checkpoint.rs:2-9, 49-54` |
| **S4** | Safety | **No Side-Effect Before Durable Commit**: `MatchFound`/`GameState`/`GameOver`/`MatchDraw` broadcasts, in-memory `matches` publication (for recovery), `lab::finalize`, `club::settle`, and `rankings` inserts never execute before their PG transaction commits. | `hosted_encounter.rs:576-675`, `main.rs:416-421, 660-670` |
| **S5** | Safety | **At-Most-Once Settlement & Permadeath Conservation**: For `free_practice=FALSE`, casualties become `'dead'`, their match chips become `destroyed=TRUE`, survivors remain `'alive'`, and `club::settle` advances day/table **at most once** per match across duplicate `finalize`/`recover` calls. | `lab.rs:116-177, 194-206`, `club.rs:38` |
| **S6** | Safety | **Consequence-Free Practice Isolation**: `free_practice=TRUE` leaves all players', rivals', and clubs' persistent state (`lab_owned_units`, `lab_class_chips`, `lab_chip_assignments`, `lab_outcome_units`, `meow_clubs`, generated `scheduled_*` fixtures) identical before/after, and `request_id` idempotency never conflates `free_practice` with normal mode. | `hosted_encounter.rs:138-143, 209-230, 262-284`, `lab.rs:155-161` |
| **S7** | Safety | **Owner & Account Isolation**: Authenticated routes derive `player_id` exclusively from `VerifiedPlayer`; cross-owner mutations fail; solo hosted starts reject `opponent == player` and any `opponent` in `meow_private_accounts`. | `web_identity.rs:94-114, 140-327`, `hosted_encounter.rs:286-311` |
| **S8** | Safety | **Atomic Creation**: Pre-commit abort/crash during encounter creation leaves 0 rows in `lab_matches`, `lab_match_units`, `lab_unit_locks`, `lab_match_chips`, `lab_checkpoints`, `meow_writer_leases`, and `meow_encounter_requests`. | `hosted_encounter.rs:197-585` |
| **S9** | Safety | **No Zombie Terminal Matches**: A match that has a row in `lab_pending_results` (even if `effects_applied=FALSE` or `lab_matches.state='active'`) must never be restored into `state.matches` or accepted for new gameplay turns via startup, `adopt_orphans`, or `recover_match`. | `experimental_hosted_service.rs:52-74, 105-128, 225-239`, `match_checkpoint.rs:102-114` |
| **S10** | Safety | **Per-Match Failure Isolation**: `OwnershipLost` or pre-commit `NotCommitted` on one match revokes/evicts at most that match without setting instance-wide `checkpoint.failed` (`writes_blocked`). | `main.rs:416, 660`, `match_checkpoint.rs:13, 21, 37-39` |
| **L1** | Liveness | **Eventual Settlement Completion**: Under F1–F3, every committed `lab_pending_results` row eventually transitions `lab_matches.state='completed'`, deletes `lab_unit_locks`, marks `effects_applied=TRUE`, and releases its lease. | `main.rs:357-396`, `lab.rs:194-206`, `experimental_hosted_service.rs:107-109` |
| **L2** | Liveness | **Eventual Orphan Recovery**: Under F1–F3, any active match whose owner stops or loses DB eventually has its lease expire (`<= 30s`) and is adopted (`<= 10s`) or settled by a live `HostedService`. | `experimental_hosted_service.rs:52-74, 115-128, 140-150` |
| **L3** | Liveness | **Bounded Timeouts & Non-Blocking Runtime**: Lock contention or DB hangs trip explicit deadlines (`<= 5s`) without blocking the Tokio async executor or starving renewal/shutdown tasks. | `experimental_hosted_service.rs:6`, `match_checkpoint.rs:18`, `hosted_encounter.rs:14` |
| **L4** | Liveness | **Post-Commit Crash/Timeout Recovery**: A match committed in PG whose creator crashed or timed out before publishing recovers cleanly via idempotent `/me/match` or restart/adoption without permanent lockout. | `hosted_encounter.rs:209-230, 616-643`, `experimental_hosted_service.rs:52-74` |
| **L5** | Liveness | **Bounded Disconnect Surrender (W5 Design Target)**: In PvP, once a participant disconnects, a bounded freeze timer expires after `T_freeze` seconds and commits a server-initiated surrender preserving survivors without double-settlement races. | W5 target specification |

---

## 5. Threat Model & Initial Recon Hypotheses (To Prove in W1/W2)

These concrete hypotheses were identified during W0 static code reading. Each must be tested/reproduced via W1 modeling or W2 deterministic fault injection before any code fix is written:

1. **H1 — Terminal Zombie Window across `adopt_orphans`, `recover_match`, and Post-`claim_window` Restore** (`S9`, `S10`, `L1`):
   - *Mechanism*:
     - `HostedService::restore` runs `lab::recover` **once** at `107-109`, then spends up to 40s in `claim_window` (`116-126`). If another instance commits a terminal `lab_pending_results` row during those `claim_window` seconds and crashes before running `lab::finalize`, `match_checkpoint::restore` loads that active match as playable! Even worse, `adopt_orphans` (`52-74`) and `recover_match` (`225-239`) never run `lab::recover` or check `lab_pending_results` at all.
     - Once a zombie terminal match is loaded into `state.matches`, the next player action tries `checkpoint_typed` -> hits `"Checkpoint already terminal"` (`match_checkpoint.rs:52`), which maps to `CheckpointError::Unavailable` -> trips **global `block_writes()`** across the whole instance!
2. **H2 — `process_surrender` Missing `NotCommitted` Handling & Missing `registry.forget` on `OwnershipLost`** (`S10`, `L2`):
   - *Mechanism*: `process_surrender` (`main.rs:416`) checks `ownership_lost`, then immediately calls `self.checkpoint.block_writes()` even for `CheckpointError::NotCommitted(_)` (unlike `process_action_at` at `main.rs:660`). Also, neither `process_action_at` nor `process_surrender` calls `registry.forget(session_id)` on `OwnershipLost` (`main.rs:416, 660`), leaving the stale lease in `WriterRegistry.leases` until the next `renew_all` tick; if the match were meanwhile recovered or checked, stale lease state lingers. Also in `adopt_orphans` (`68`) and `recover_match` (`237`), releasing the lease on failure leaves `registry.token(id)` only removed by `forget` — fine there, unlike checkpoint `OwnershipLost`.
3. **H3 — `start_practice_core` Mode Mismatch on Idempotent `request_id` + Ghost Lease on Post-Commit Timeout/Crash-Before-Publish** (`S6`, `S1`, `L4`):
   - *Mechanism A*: `meow_encounter_requests` lookup (`hosted_encounter.rs:209-230`) does not compare the persisted `lab_matches.free_practice` against the retried request's `free_practice` boolean. An identical `request_id` submitted with `free_practice: false` after `true` (or vice versa) would return `IdempotentReady` for the wrong consequences mode (or if old client/UI retry confuses mode).
   - *Mechanism B*: `tx_future` (`587-613`) runs under `tokio::time::timeout(DB_DEADLINE = 4s)`. If `tx.commit().await` succeeds just as the 4s timeout fires (or an injected/real crash occurs after `acquire_in_tx`), PG has committed a 30s `meow_writer_leases` row owned by **this exact `registry.owner`**, yet `registry.register_committed(lease)` is never called! Then: (a) on `request_id` retry, `registry.route(...)` returns `None` -> `OtherInstance`; (b) `/me/match` returns `OtherInstance`; (c) `adopt_orphans` skips `id` or fails `claim()` for up to **30 seconds** because PG says `expires_at > clock_timestamp()` held by this very instance's owner UUID while this instance doesn't know it holds the lease!
4. **H4 — Schema & Inspect Gaps around `free_practice`** (`S6`):
   - *Mechanism A*: `lab::finalize` (`lab.rs:119`) unconditionally selects `free_practice FROM lab_matches`, whereas `lab::inspect` (`lab.rs:215, 220`) uses `COALESCE((to_jsonb(m)->>'free_practice')::boolean, false)` specifically to tolerate databases where `hosted_encounter::migrate` was not yet executed (e.g. mixed/baseline schema tests or portable DB upgrades).
   - *Mechanism B*: `lab::inspect` (`lab.rs:236`) `history` (`last_equipment`) selects the latest completed match **without** filtering out `free_practice=TRUE` matches (unlike `last` at line `215`), potentially displaying equipment history from a free-practice session alongside `last` from a normal match!
5. **H5 — `free_practice` Side-Effects When Club Mode is `league`/`cup`/`championship`** (`S6`):
   - *Mechanism*: `hosted_encounter.rs:262-268` calls `club::scheduled_opponent_tx(&mut tx, player, c)` **even when `free_practice == true`**. If the scheduled rival key does not yet exist, `scheduled_opponent_tx` **inserts persistent rows** into `lab_players`, `entities`, `lab_owned_units`, `lab_class_chips`, and `lab_chip_assignments` inside `tx` before `free_practice` runs — mutating persistent database tables during free practice!
6. **H6 — `pool.close().await` Inside `CHECKPOINT_DEADLINE` & Blocking Tokio Thread Under `matches` Mutex** (`S4`, `L3`):
   - *Mechanism A*: `match_checkpoint.rs:55` executes `tx.commit().await?; pool.close().await; Ok(())` **inside** `tokio::time::timeout(CHECKPOINT_DEADLINE, ...)`. If `pool.close()` blocks or exceeds remaining nanoseconds of the 5s budget after `tx.commit().await` already succeeded, `deadline_error(true)` returns `Err(Unavailable)` -> `process_action_at` rolls back memory, broadcasts `ActionRejected`, and triggers **global `block_writes()`**, EVEN THOUGH THE DATABASE COMMITTED THE CHECKPOINT!
   - *Mechanism B*: `process_action_at` holds `self.matches.lock().unwrap()` (`std::sync::Mutex`) across `checkpoint_typed` (`std::thread::spawn(...).join()` for up to 5 seconds!) inside the async `handle_socket` Tokio worker task. Blocking a Tokio thread for up to 5s while holding `matches` stalls concurrent matches, `/me/match`, `LabInspect`, and under saturation starves the Tokio runtime (`renewal`, heartbeats).
   - *Mechanism C*: Also inspect `match_checkpoint.rs:48`: `lease` token is cloned outside the checkpoint thread and `lease.token` is checked, good; wait — `SELECT payload FROM lab_checkpoints ...` (`49`) locks after `guard` (`48`) while `acquire` only locks `meow_writer_leases` — lock order is consistent (`meow_writer_leases` -> `lab_checkpoints`), EXCEPT what if a failed/rolled-back checkpoint left no problem? Let's verify all lock orders in W2!
7. **H7 — Unbounded `publish_lab_result` Retry Loop & Shutdown Drain Loss** (`L1`, `L3`):
   - *Mechanism*: `AppState::publish_lab_result` (`main.rs:362-395`) spawns a detached task with two infinite `loop`s sleeping 2s on **any** error (even permanent `"conflicting finalization"`, `"unit already dead"`, `"invalid participants"`, or pool closed after `HostedService::shutdown`). On `HostedService::shutdown()`, the match lease stays held until `release_owned` fires (unless `publish_lab_result` completes later or pool is closed), and a permanent error retries forever leaking a task.
8. **H8 — Slow Client `RecvError::Lagged` Silent Drop & `private_hosted_runner` Shutdown Gap** (`L3`, `S4`):
   - *Mechanism*: `main.rs:856-859` logs and continues on `broadcast::error::RecvError::Lagged(count)` without triggering resync/snapshot or closing the socket, so an authenticated client misses `GameState` or terminal `GameOver`/`MatchDraw`. Also `private_hosted_runner.rs:104` calls `state.checkpoint.block_writes()` on `ctrl_c` (`SIGINT` only, missing `SIGTERM` on Unix) without calling `matches.clear()` prior to HTTP drain.
9. **H9 — `/ws` Gate vs `/me/match` Divergence** (`S1`, `S9`):
   - *Mechanism*: `web_identity.rs:106-109` allows `/ws` upgrade when `ids.len() > 1` (if both leases exist on this instance) or when `registry.route` is `Some` even if `state.matches` doesn't have the match loaded (`NotLoaded`), whereas `existing_match_admission` returns `Unavailable(MultipleActive)` / `Unavailable(NotLoaded)`.

---

## 6. Workstream Backlog, Dependencies, Acceptance Criteria & Status

| ID | Workstream | Depends On | Key Deliverables | Acceptance Criteria | Status |
|---|---|---|---|---|---|
| **W0** | Recon & Contract | — | Code-traced lifecycle map, failure model, invariants `S1`–`S10`/`L1`–`L5`, threat hypotheses `H1`–`H9`, `docs/EPIC-PLAN.md` | Every invariant and hypothesis maps to exact files/symbols; decided vs open items separated; committed on epic branch | **done** (`a89ea4a`) |
| **W1** | Executable Protocol Model | W0 | Standalone model (`server/src/lifecycle_model.rs`) covering creation, lease acquire/renew/expire/takeover, checkpoint, timeout before/after commit, crash/restart, `lab_pending_results`, `free_practice`, reclaim/adoption, duplicate msgs | Finds seeded buggy mutants (8/8 killed); explores 8,003 states (depth <= 6) + 500 x 40 seeded traces with 0 violations; deterministic by seed | **done** (`f60d49c`) |
| **W2** | Real-Code Fault Injection & Replays | W0 | Deterministic harnesses (`server/src/lifecycle_fault_tests.rs`, `MEOW_FAULT_SEED=42`) with independent raw-SQL oracle exercising H1–H9 fault points + 10-mutant source kill check | Reproducible failing replays on baseline (2 controls passed, 11 bug reproducers failed as predicted); mutant kill rate & survivors measured | **done** (`06d5a95`, `5e754cb`, `bb4ec38`) |
| **W3** | Findings & Root Causes | W1, W2 | Deduplicated root-cause register RC1–RC6 grouping H1–H9 symptoms (`docs/EPIC-REPORT.md`), each with replay, severity + reasoning, class (`bug` \| `design` \| `policy`), and affected invariants | Zero duplicate root causes; every claimed bug backed by failing baseline W2 replay | **done** (in `docs/EPIC-REPORT.md`) |
| **W4** | Fixes & Regressions | W3 | Five surgical fix commits (`d350fb8`, `1792af1`, `2774851`, `f12a24b`, `716fd7b`) + regression tests; before/after replay proof; zero game-rule/permadeath changes | All 13 W2 tests + baseline PG & release suites pass after fixes | **done** (`d350fb8`..`716fd7b`) |
| **W5** | PvP Disconnect / Surrender Design | W0, W2, W4 | Design spec (`docs/DISCONNECT-SURRENDER-DESIGN.md`) + pure FSM (`server/src/disconnect_policy.rs`, 8 unit tests) covering freeze budget, exact deadline tie-break, dual disconnect, survivor preservation, cooldown ladder | All 8 `disconnect_policy` tests pass; configurable defaults separated from owner decisions | **done** (`6065dc4`) |
| **W6** | Rating / Decay Integration Note | W0 | Pure design note (`docs/RATING-DECAY-INTEGRATION.md`) covering atomic `lab::finalize` + `meow_rating_ledger`, `free_practice` exclusion, UTC `clock_timestamp()` safety, rematch/floor tradeoffs | Pure design note (no speculative implementation) separating owner decisions from open config values | **done** (`516c928`) |
| **W7** | Final Docs & Handoff | W1–W6 | `docs/EPIC-REPORT.md`, `scripts/rerun-epic.ps1`, `scripts/rerun-epic.sh`; **proven** vs **argued** vs **untested**; owner decisions summary with tradeoffs; reviewer reading order | Clean git history (`baseline-practice-1425` untouched), single command runs full verification suite | **done** (final W7 commit) |

---

## 7. Unknowns & Owner Decisions Tracker

### Unknowns (Observed in W0)
- `server/src/rating.rs` does not exist in this tree (confirmed in the epic plan document & repo survey); `rankings` table + `ranked.rs` remain unwired legacy units relative to `meow_clubs` / `lab_*`.
- Live PvP multi-human match creation / queue-matching endpoint does not yet exist in `hosted_encounter.rs` (only 1-human solo `start_practice_core` against scheduled/practice bot rivals exists; PvP match creation & W5 disconnect interact cleanly around `lab_matches` + `meow_writer_leases` + `/ws`).
- Production scale parameters (max concurrent matches per instance for blocking `checkpoint_typed`, `claim_window` upper bound vs number of orphaned matches) are unmeasured under multi-match load.

### Owner Decisions Needed Eventually (Not Blocking W0–W4 / W6 Design)
1. **Disconnect freeze duration (`T_freeze`), reconnect cap (`K_max`), and repeat-abandon cooldown schedule** (W5 proposes defaults as runtime config).
2. **Rematch-abuse / collusion rule** for low-population PvP queues (cooldown/diminishing returns/pair suppression).
3. **Final name and AI thematic lore** explaining core merging ("breeding"), finalized capacity ("adulthood skill cap"), and core loss rebuilds.
4. **Inactivity decay activation & exact parameters** (baseline experimental proposal: `42d` grace, `5/day`, cap `120`, floor `1100`, Glicko-2 `phi` period `7d`, volatility `0.06`, provisional threshold `110`).
5. **Private pilot operator decisions** (participant `account_id <-> owner_id` bindings, out-of-band invite delivery, HTTPS host, DB backup schedule, `POST /session/logout`).
