# EPIC-REPORT — Meow Hosted Server: Trustworthy Match Lifecycle & Recovery

- **Branch**: `epic/trustworthy-match-lifecycle` (branched from `main` at `07a4962`)
- **Immutable Baseline Anchor**: `tag: baseline-practice-1425` (`54aa31753033f7651756a41b17537c9dc98dd064`, see [BASELINE.txt](file:///c:/src/meow-ag/meow-hosted/BASELINE.txt))
- **Runtime Verification Environment**: Native Windows x64 (`rustc 1.96.1`, `x86_64-pc-windows-msvc`) + ephemeral official PostgreSQL 18.7 (`initdb` / `pg_ctl` / `psql`), zero production changes, zero secrets, zero game-rule or permadeath changes.

---

## 1. Reviewer Reading Order

1. **Architecture, Invariants & Failure Model**: [`docs/EPIC-PLAN.md`](file:///c:/src/meow-ag/meow-hosted/docs/EPIC-PLAN.md) (W0, commit `a89ea4a`)
2. **Executable Protocol Model**: [`server/src/lifecycle_model.rs`](file:///c:/src/meow-ag/meow-hosted/server/src/lifecycle_model.rs) (W1, commit `f60d49c`)
3. **Real-Code Fault Injection & SQL Oracle**: [`server/src/lifecycle_fault_tests.rs`](file:///c:/src/meow-ag/meow-hosted/server/src/lifecycle_fault_tests.rs) (W2, commits `06d5a95`, `5e754cb`, `bb4ec38`)
4. **Root-Cause Fixes (1 commit per RC)**:
   - `d350fb8` — **W4-1 (RC1)**: [`lab.rs`](file:///c:/src/meow-ag/meow-hosted/server/src/lab.rs), [`match_checkpoint.rs`](file:///c:/src/meow-ag/meow-hosted/server/src/match_checkpoint.rs), [`experimental_hosted_service.rs`](file:///c:/src/meow-ag/meow-hosted/server/src/experimental_hosted_service.rs)
   - `1792af1` — **W4-2 (RC2)**: [`main.rs`](file:///c:/src/meow-ag/meow-hosted/server/src/main.rs), [`match_checkpoint.rs`](file:///c:/src/meow-ag/meow-hosted/server/src/match_checkpoint.rs)
   - `2774851` — **W4-3 (RC3)**: [`experimental_match_lease.rs`](file:///c:/src/meow-ag/meow-hosted/server/src/experimental_match_lease.rs), [`experimental_hosted_service.rs`](file:///c:/src/meow-ag/meow-hosted/server/src/experimental_hosted_service.rs), [`hosted_encounter.rs`](file:///c:/src/meow-ag/meow-hosted/server/src/hosted_encounter.rs), [`match_checkpoint.rs`](file:///c:/src/meow-ag/meow-hosted/server/src/match_checkpoint.rs)
   - `f12a24b` — **W4-4 (RC4)**: [`hosted_encounter.rs`](file:///c:/src/meow-ag/meow-hosted/server/src/hosted_encounter.rs), [`lab.rs`](file:///c:/src/meow-ag/meow-hosted/server/src/lab.rs)
   - `716fd7b` — **W4-5 (RC5/RC6)**: [`web_identity.rs`](file:///c:/src/meow-ag/meow-hosted/server/src/web_identity.rs), [`main.rs`](file:///c:/src/meow-ag/meow-hosted/server/src/main.rs), [`private_hosted_runner.rs`](file:///c:/src/meow-ag/meow-hosted/server/src/private_hosted_runner.rs), [`lifecycle_fault_tests.rs`](file:///c:/src/meow-ag/meow-hosted/server/src/lifecycle_fault_tests.rs)
5. **PvP Disconnect Freeze-Then-Surrender (W5)**: [`docs/DISCONNECT-SURRENDER-DESIGN.md`](file:///c:/src/meow-ag/meow-hosted/docs/DISCONNECT-SURRENDER-DESIGN.md) & [`server/src/disconnect_policy.rs`](file:///c:/src/meow-ag/meow-hosted/server/src/disconnect_policy.rs) (commit `6065dc4`)
6. **Rating & Inactivity Decay Integration Note (W6)**: [`docs/RATING-DECAY-INTEGRATION.md`](file:///c:/src/meow-ag/meow-hosted/docs/RATING-DECAY-INTEGRATION.md) (commit `516c928`)
7. **One-Command Rerun Scripts (W7)**: [`scripts/rerun-epic.ps1`](file:///c:/src/meow-ag/meow-hosted/scripts/rerun-epic.ps1) & [`scripts/rerun-epic.sh`](file:///c:/src/meow-ag/meow-hosted/scripts/rerun-epic.sh)

---

## 2. Verification Summary & Before/After Evidence

- **W0 Baseline Compatibility**: Clean `cargo test --release --features private-hosted` on `a89ea4a` ran **476 passed; 0 failed; 47 ignored**.
- **W1 Executable Protocol Model (`lifecycle_model.rs`)**:
  - `w1_bfs_clean_protocol_preserves_safety_and_quiescence`: **8,003** unique reachable states explored (`depth <= 6`), **0 violations** of `S1`/`S2`/`S3`/`S5`/`S6`/`S9`/`L1`.
  - `w1_seeded_randomized_clean_protocol_traces`: **500** traces × **40** steps (**20,000** steps, `base_seed = 1592595493`), **0 violations**.
  - `w1_explorer_kills_all_eight_seeded_mutants`: **8 / 8** model mutants killed (`M1`–`M8`).
- **W2 Baseline Replay (`06d5a95`, before fixes, `MEOW_FAULT_SEED=42`)**:
  - **2** positive controls passed (`w2_old_client_payload_and_checkpoint_compat`, `w2_pg_seeded_fault_replay_concurrent_writers_and_free_vs_ranked`).
  - **11 / 11** bug reproducers failed on baseline with the predicted defects across RC1–RC6.
- **Post-Fix Verification (`scripts/rerun-epic.ps1` after W4 + W5 + W6)**:
  - Baseline tag `baseline-practice-1425`: verified unchanged at `54aa31753033f7651756a41b17537c9dc98dd064`.
  - Release suite (`cargo test --release --features private-hosted`): **490 passed; 0 failed; 57 ignored** (`476` baseline + `3` W1 + `3` non-PG W2 + `8` W5; `29.38s`).
  - W1 suite (`lifecycle_model`): **3 passed; 0 failed** (`0.72s`).
  - W5 suite (`disconnect_policy`): **8 passed; 0 failed** (`0.00s`).
  - W2 PG suite (`lifecycle_fault_tests::w2_pg_*`, ephemeral PG 18.7, `MEOW_FAULT_SEED=42`): **10 / 10 passed** (`1` on isolated pre-migration `meow_w2_compat` DB + `9` on `postgres` DB).
  - Baseline PG lifecycle & guard tests (`10 / 10 passed`, each in an isolated DB cloned from seeded `meow_base_tpl`):
    - `experimental_match_lease::tests::own_writer_registry_routing`
    - `experimental_match_lease::tests::own_lease_fencing_api`
    - `experimental_match_lease::tests::route_does_not_wait_for_held_lease_lock`
    - `existing_match_admission::tests::own_existing_match_admission`
    - `own_guard_regressions::own_checkpoint_restores_recorded_skill_events`
    - `own_guard_regressions::own_database_checkpoint_guards`
    - `hosted_encounter::tests::orphaned_active_match_is_adopted_after_previous_owner_stops`
    - `hosted_encounter::tests::atomic_creation_concurrency_crash_idempotency_and_exhaustion`
    - `hosted_encounter::tests::free_practice_changes_no_persistent_state_but_normal_loss_does`
    - `match_checkpoint::checkpoint_fault_injection_tests::lock_held_past_deadline_is_not_committed_and_recovers`

### Source-Level 10-Mutant Kill Check (Disposable `$env:TEMP\meow-mutants-src`, Ephemeral PG 18.7)

| Mutant ID | File & Injected Defect | Target Test | Initial Run Result | Root Cause / Refinement |
| --- | --- | --- | --- | --- |
| `SM1` | `experimental_match_lease.rs::guard` always returns `Ok(true)` | `own_lease_fencing_api` | **KILLED** (`101`) | — |
| `SM2` | `match_checkpoint.rs` skips `new.state.tick < old.state.tick` | `checkpoint_refuses_regression_same_tick_conflict_and_terminal_conflict` | **KILLED** (`101`) | — |
| `SM3` | `lab.rs::finalize` bypasses `if status=="completed"` idempotency | `w2_pg_seeded_fault_replay_concurrent_writers_and_free_vs_ranked` | **KILLED** (`101`) | — |
| `SM4` | `lab.rs::finalize` bypasses `if free_practice` skip | `w2_pg_seeded_fault_replay_concurrent_writers_and_free_vs_ranked` | **KILLED** (`101`) | — |
| `SM5` | `hosted_encounter.rs` disables `MEOW_FREE_PRACTICE_DISABLED` check | `w2_pg_seeded_fault_replay_concurrent_writers_and_free_vs_ranked` | **KILLED** (`101`) | — |
| `SM6` | `hosted_encounter.rs` skips `if fp != free_practice` check | `w2_pg_request_id_replay_must_reject_free_practice_mode_mismatch` | **KILLED** (`101`) | — |
| `SM7` | `experimental_hosted_service.rs::adopt_orphans` disables **only** post-claim `recover_one` | `w2_pg_adopt_orphans_must_settle_pending_terminal_match` | **SURVIVED** (`0`) | Pre-claim `recover_one` defense-in-depth still settled in single-writer sequential test. |
| `SM7b` | `adopt_orphans` disables **both** pre-claim and post-claim `recover_one` guards (reverts W4-1 in `adopt_orphans`) | `w2_pg_adopt_orphans_must_settle_pending_terminal_match` | **KILLED** (`101`) | Proves test kills removal of `adopt_orphans` recovery (`active` vs `completed`). |
| `SM8` | `main.rs::process_surrender` drops `NotCommitted` arm | `w2_surrender_not_committed_must_not_block_writes` | **KILLED** (`101`) | — |
| `SM9` | `main.rs::handle_socket` drops `RecvError::Lagged` close for verified sockets | `w2_lagged_ws_must_not_silently_drop_terminal_event` | **KILLED** (`101`) | — |
| `SM10` | `hosted_encounter.rs` disables `if is_participant` active-match exclusion | `atomic_creation_concurrency_crash_idempotency_and_exhaustion` | **KILLED** (`101`) | — |

Result: **9 / 10 KILLED** on the strict single-branch mutant set (`SM7` survived due to redundant pre-claim `recover_one` check), and **10 / 10 KILLED** when `SM7b` disables both `recover_one` guards in `adopt_orphans`.

---

## 3. Deduplicated Root-Cause Register (`RC1`–`RC6` + Design Observation)

| RC | Class / Severity | Hypotheses & Invariants | Baseline Failure Replay & Root Cause | Fix Commit & Mechanism |
| --- | --- | --- | --- | --- |
| **RC1** | Bug / **Critical** | **H1** (`S9`, `S10`, `L1`, `L2`) | `adopt_orphans`, `recover_match`, and post-`claim_window` `HostedService::restore` left matches with committed `lab_pending_results` as `state='active'` or loaded zombie matches into `state.matches`, risking global `writes_blocked` on `"Checkpoint already terminal"`. Baseline failures: `w2_pg_adopt_orphans_*`, `w2_pg_recover_match_*`, `w2_pg_restore_claim_window_*`. | **`d350fb8` (`W4-1`)**: Added `lab::recover_one`, filtered `lab_pending_results` out of `match_checkpoint::read_restored`, invoked `recover_one`/`lab::recover` in `adopt_orphans`, `recover_match`, and post-`claim_window` `restore`, and released unnecessary leases. |
| **RC2** | Bug / **Critical** | **H2**, **H6a** (`S2`, `S4`, `S10`, `L3`) | (a) `process_surrender` lacked a `CheckpointError::NotCommitted` arm and tripped instance-wide `writes_blocked`; (b) `OwnershipLost` in `process_surrender`/`process_action_at` failed to clear stale in-memory `WriterRegistry` lease tokens (`hosted_forget_match`); (c) `pool.close().await` ran inside `CHECKPOINT_DEADLINE` after `tx.commit()`. Baseline failures: `w2_surrender_not_committed_*`, `w2_pg_ownership_lost_*`, `w2_checkpoint_close_pool_after_commit_*`. | **`1792af1` (`W4-2`)**: Added `CheckpointStore::hosted_forget_match`, handled `NotCommitted` without blocking writes in `process_surrender`, cleared stale lease on `OwnershipLost`, and moved `pool.close().await` outside `CHECKPOINT_DEADLINE` in `checkpoint_typed`. |
| **RC3** | Bug / **High** | **H3a**, **H3b** (`S1`, `S6`, `L4`) | (a) `start_practice_core` returned `IdempotentReady` even when retried `request_id` flipped `free_practice` mode; (b) crash/timeout after `tx.commit()` and before `register_committed` left PG holding a live 30s lease for this instance's owner UUID while `WriterRegistry` lacked the token, returning `OtherInstance` and blocking `adopt_orphans`. Baseline failures: `w2_pg_request_id_replay_*`, `w2_pg_post_commit_before_publish_*`. | **`2774851` (`W4-3`)**: Added `RequestModeMismatch` rejection on `request_id` replay, added `WriterRegistry::reclaim_own_untracked` using SQL `RETURNING` when PG lease owner matches current instance without an in-memory token, and wired it into `TxResult::Existing` and `adopt_orphans`. |
| **RC4** | Bug / **High** | **H4a**, **H4b**, **H5** (`S6`) | (a) `start_practice_core` executed `club::scheduled_opponent_tx` and parity writes during `free_practice=true`, persisting `lab_players` and `lab_owned_units` (`2->3` players, `5->8` units/chips); (b) `lab::finalize` queried `free_practice` directly without JSONB fallback on pre-migration schemas; (c) `lab::inspect` `last_equipment` leaked free-practice equipment history. Baseline failures: `w2_pg_free_practice_in_league_mode_*`, `w2_pg_finalize_without_free_practice_column_*`. | **`f12a24b` (`W4-4`)**: Bypassed `scheduled_opponent_tx` and competitive parity checks for `free_practice=true`, used `COALESCE((to_jsonb(lab_matches)->>'free_practice')::boolean,false)` in `lab::finalize`, and filtered `free_practice` from `lab::inspect`'s `last_equipment` subquery. |
| **RC5** | Bug / **Medium** | **H8**, **H9** (`S1`, `S9`, `L3`) | (a) `/ws` upgrade allowed connections even when `inspect_with_reason` returned `NotLoaded` or `MultipleActive`; (b) `handle_socket` dropped `RecvError::Lagged` frames silently for verified clients so `GameOver` could be lost without closing/resyncing. Baseline failures: `w2_pg_ws_gate_must_agree_*`, `w2_lagged_ws_*`. | **`716fd7b` (`W4-5`)**: Aligned `/ws` gate with `inspect_with_reason` (`503` on `OtherInstance | Unavailable`) and closed verified WebSockets on `RecvError::Lagged` so clients reconnect cleanly via `/me/match` + `LabInspect`. |
| **RC6** | Bug / **Low–Medium** | **H7**, **H8b** (`L1`, `L3`) | (a) `publish_lab_result` retried indefinitely on `pool.is_closed()` or deterministic contract errors (`conflicting finalization`, `unit already dead`); (b) `private_hosted_runner` shutdown left `state.matches` populated prior to HTTP drain. Baseline defect observed in static analysis + verified in W4-5. | **`716fd7b` (`W4-5`)**: Exited `publish_lab_result` loops cleanly on closed pool or deterministic errors, and cleared `state.matches` on runner shutdown. |
| **H6b** *(Design)* | Design Observation | **H6b** (`L3`) | `AppState::process_action_at` holds `std::sync::Mutex` on `self.matches` across `checkpoint_typed` (`std::thread::spawn(...).join()`, up to `5s`). | Preserved by design in W4 to keep per-match linearizability simple and avoid surgical concurrency risk in `main.rs`; documented as non-blocking multi-match scaling boundary below. |

---

## 4. W5 & W6 Summary (Owner-Decided vs. Open Config)

- **W5 — Bounded PvP Disconnect Freeze-Then-Surrender** ([`DISCONNECT-SURRENDER-DESIGN.md`](file:///c:/src/meow-ag/meow-hosted/docs/DISCONNECT-SURRENDER-DESIGN.md), [`disconnect_policy.rs`](file:///c:/src/meow-ag/meow-hosted/server/src/disconnect_policy.rs)):
  - **Owner-decided**: Ranked PvP disconnect freezes turns/damage for a bounded window; on expiry, resolves as surrender where **survivors stay alive**, **fallen units remain dead** (`SurrenderOutcome`), rating counts a loss, and repeat abandoners get escalating cooldowns; free practice has no disconnect penalty.
  - **Implemented & Verified**: Pure `DisconnectFsm` (`8/8` unit tests passing) enforcing server-clock `< deadline_ms` reconnect precedence, anti-abuse cumulative budget + max freeze count cap, earliest/mutual dual-disconnect resolution, idempotent duplicate ticks/late reconnects, `serde_json` checkpoint serialization, and saturating `abandon_cooldown_secs`.
  - **Open config**: Exact `per_disconnect_window_ms`, `total_freeze_budget_ms`, `max_freezes_per_match`, `cooldown_ladder_secs`, mutual-disconnect tie policy, rematch/queue UX. Not wired into HTTP/WS until live 2-human PvP queue is built.
- **W6 — Rating & Inactivity Decay Integration Note** ([`RATING-DECAY-INTEGRATION.md`](file:///c:/src/meow-ag/meow-hosted/docs/RATING-DECAY-INTEGRATION.md)):
  - **Pure design note** (no speculative tables or crons added). Specifies single-transaction `meow_rating_ledger` + `lab::finalize` integration (`free_practice` excluded), lazy pure read-time absence projection from PostgreSQL UTC `clock_timestamp()` (backward clock clamped to `0` days), non-raising `decay_floor`, Blizzard-noted floor pile-up mitigation via separate provisional `rd` growth (Glicko-2 Step 6), and open rematch/collusion design.

---

## 5. Proven vs. Argued vs. Untested Boundary

| Evidence Tier | Scope Covered |
| --- | --- |
| **Proven** | - Single-process + multi-instance lease fencing, orphan settlement (`adopt_orphans`, `recover_match`, `restore`), `NotCommitted` vs `OwnershipLost` vs `Unavailable` error isolation, `reclaim_own_untracked`, `free_practice` isolation, pre-migration `free_practice` compat, `/ws` gate parity, `Lagged` socket closure, and post-commit `pool.close()` isolation on **native Windows x64 + official PostgreSQL 18.7** via reproducible scripted tests (`490` release tests, `10` W2 PG tests, `10` baseline PG tests).<br>- W1 finite-depth (`<=6`, `8,003` states) + `20,000`-step seeded protocol safety (`8/8` model mutants killed).<br>- W5 `DisconnectFsm` transition invariants (`8/8` unit tests) & source-level mutation checks (`9/10` strict single-branch, `10/10` with `SM7b`). |
| **Argued** | - Cross-crash idempotency of future `meow_rating_ledger` integration in W6 (by transactional composition with proven `lab::finalize` + `lab_pending_results`).<br>- Linearizability beyond W1 finite `depth <= 6` / `2` instances by inductive PG row-lock ordering (`meow_writer_leases` -> `lab_checkpoints` -> `lab_matches`).<br>- W5 `DisconnectFsm` durability across real failover (via `serde_json` persistence inside `lab_checkpoints.payload`). |
| **Untested** | - Native **Linux** execution, real `SIGKILL` signal interruption mid-syscall, container restarts, and `#[cfg(unix)]` symlink checks in `attach_client` (run executed natively on Windows x64 + Windows PG 18.7 binaries).<br>- End-to-end **2-human live PvP** matchmaking queue, live PvP WebSocket routing, and wired rating tables (`rating.rs` / queue / PvP HTTP routes do not yet exist in `server/src`).<br>- High-concurrency saturation where many simultaneous 5s `checkpoint_typed` stalls contend on `AppState::matches` mutex (`H6b`).<br>- Multi-primary/async-replicated PostgreSQL split-brain, browser/Phaser rendering, and live production deployment/secrets. |

---

## 6. Owner Decisions Needed & Tradeoffs

1. **Disconnect Timers & Tie Policy (W5)**:
   - *Open*: `per_disconnect_window_ms` (provisional `45s`), `total_freeze_budget_ms` (provisional `90s`), `max_freezes_per_match` (`3`), cooldown ladder (`60s/300s/900s/3600s`), simultaneous tie rule (`MutualForfeit` vs `Draw` vs alive-HP tiebreak).
   - *Tradeoff*: Longer freeze tolerates spotty mobile networks but increases opponent wait annoyance; tighter caps curb tactical stalling but punish unstable connections.
2. **Inactivity Decay Parameters & Floor Visibility (W6)**:
   - *Open*: Activating decay, `grace_days` (experimental `42d`), step (`5/d`), cap (`120`), `decay_floor` (`1100`), Glicko-2 `phi` period (`7d`), `0.06` volatility, `110` provisional threshold, whether numeric MMR is visible alongside A/B bands, and initial rating vs `decay_floor` alignment.
   - *Tradeoff*: Lowering visible rating risks bottom-band pile-up (Overwatch 2 observation); delaying visible decay while expanding `rd` and showing `"provisional"` preserves band quality longer.
3. **Rematch Farming / Collusion Prevention & AI Theme Lore**:
   - *Open*: Repeat-opponent diminishing returns or rematch cooldowns for small pilot cohorts; AI core-merge / repertoire-cap / rebuild lore & final game title.
4. **Concurrency Architecture Under Load (`H6b`, Post-Pilot Optimization)**:
   - *Tradeoff*: Converting `AppState::matches` from a single `Mutex<HashMap<..>>` held across blocking 5s `checkpoint_typed` calls to per-match locks or async snapshot-then-commit avoids head-of-line stalls across concurrent matches, at the cost of extra state-rollback care.

---

## 7. One-Command Rerun

- **Windows (PowerShell)**:
  ```powershell
  powershell -ExecutionPolicy Bypass -File scripts\rerun-epic.ps1
  ```
- **Linux / bash** (with PostgreSQL `initdb`, `pg_ctl`, `psql` in `PATH`):
  ```bash
  bash scripts/rerun-epic.sh
  ```
Both scripts verify `baseline-practice-1425` immutability, run the full non-PG release suite (`490 passed`), W1 model/mutants (`3 passed`, `8/8`), W5 disconnect FSM (`8 passed`), spin up an ephemeral local PostgreSQL instance with clean `meow_w2_compat` + `meow_base_tpl` databases, run all `10` W2 PG tests and all `10` baseline PG lifecycle/guard tests, and destroy the temporary cluster on exit.
