# W5 — PvP Disconnect Bounded-Freeze-Then-Surrender Design

## 1. Status & Decision Boundary

This document defines the PvP disconnect handling policy and pure state machine ([`disconnect_policy.rs`](file:///c:/src/meow-ag/meow-hosted/server/src/disconnect_policy.rs)). Per `DECISIONS.md` and `docs/2026-11-29-implementation-plan-approved-direction.md`, live PvP matchmaking and WebSocket routing for two concurrent human players are not yet wired into `main.rs`; accordingly, `disconnect_policy.rs` is implemented and unit-tested as an isolated, checkpoint-serializable FSM module (`Unit D` preparation) without altering single-player practice, permadeath rules, or existing matchmaking behavior.

### Owner-Decided vs Open

| Category | Item | Reference |
| --- | --- | --- |
| **Owner-Decided** | On disconnect in ranked PvP, turns and damage freeze for a bounded grace window. | `DECISIONS.md` (2026-11-29 14:04) |
| **Owner-Decided** | On expiry, match resolves as surrender for the disconnected player: **survivors are kept**, **fallen units remain permanently dead** (no resurrection), rating counts a loss. | `DECISIONS.md` (2026-11-29 14:04); `docs/2026-11-29-implementation-plan-approved-direction.md` |
| **Owner-Decided** | Anti-abuse cap prevents infinite stall via reconnect-disconnect loops; repeat abandoners get escalating cooldowns. | `docs/2026-11-29-implementation-plan-approved-direction.md` |
| **Owner-Decided** | Free practice vs bots has no disconnect penalty / permadeath / rating effect. | `DECISIONS.md`; `docs/2026-11-29-direction-and-open-design.md` |
| **Open Configuration** | Exact `per_disconnect_window_secs`, `total_freeze_budget_secs`, `max_freezes_per_match`, `cooldown_ladder_secs`. | `docs/2026-11-29-implementation-plan-approved-direction.md` ("Numbers ... are configuration, not decided") |
| **Open Policy** | Exact simultaneous dual-disconnect tie rule (mutual forfeit vs draw vs remaining alive count), rematch rules, queue rejoin delay UX. | Open pending playtest & owner confirmation |

All numerical defaults in `DisconnectConfig::default()` (`per_disconnect_window_secs = 45`, `total_freeze_budget_secs = 90`, `max_freezes_per_match = 3`, cooldown ladder `[60, 300, 900, 3600]`) are **explicitly marked provisional / configurable** and read from config.

---

## 2. State Machine & Protocol Semantics

### States (`DisconnectState`)
1. **`Active`**: Both players connected; turn clock and damage resolution run normally.
2. **`FrozenSingle { player_id, started_at_ms, deadline_ms }`**: One player disconnected while still holding remaining `freeze_budget_ms > 0` and `freezes_used < max_freezes_per_match`.
   - `freeze_duration = min(per_disconnect_window_ms, remaining_budget_ms)`.
   - Turns, round timers, and unit actions/damage are frozen until either reconnect (`< deadline_ms`) or timeout (`>= deadline_ms`).
3. **`FrozenBoth { first_player_id, first_deadline_ms, second_player_id, second_deadline_ms }`**: Both players disconnected simultaneously.
   - Each gets its own `deadline_ms` computed from its remaining budget at disconnect time.
   - Next expiry is `min(first_deadline_ms, second_deadline_ms)`.
4. **`Resolved(DisconnectOutcome)`**: Terminal disconnect resolution:
   - `Forfeit { loser_id, winner_id, surrender: SurrenderOutcome, abandon_recorded: true }`
   - `MutualForfeit { surrendered: Vec<SurrenderOutcome> }` (exact simultaneous tie on expiry, configurable).

### Authoritative Clock & Race Ordering
- **Server clock only**: All `now_ms` timestamps come from the authoritative writer instance monotonic/UTC server clock synced with PostgreSQL `clock_timestamp()`, never client clocks.
- **Strict `< deadline_ms` reconnect rule**:
  - A reconnect event arriving at `now_ms < deadline_ms` succeeds: `elapsed = now_ms.saturating_sub(started_at_ms)` is deducted from the player's `remaining_budget_ms`, state returns to `Active` (or `FrozenSingle` for the other player if `FrozenBoth`), and play resumes.
  - At `now_ms >= deadline_ms`, expiry has already elapsed (half-open interval `[started_at_ms, deadline_ms)`): `on_tick(deadline_ms)` or `on_reconnect(..., deadline_ms)` resolves the timeout first cleanly and returns `Terminal`, avoiding ambiguous winner/loser splits when reconnect races the deadline timer.
- **Anti-abuse cap**:
  - Each player holds a match-scoped `PlayerFreezeBudget { remaining_budget_ms, freezes_used }`.
  - Deducting `min(elapsed, remaining_budget_ms)` **on reconnect** prevents rapid connect/disconnect loops from resetting the full grace window indefinitely.
  - Once `freezes_used >= max_freezes_per_match` or `remaining_budget_ms == 0`, a subsequent disconnect cannot freeze the match again and transitions directly to `Forfeit` for that player.
- **Idempotency**:
  - Duplicate `on_tick(now_ms)` calls, duplicate `on_disconnect(same_player)` while already frozen for that player, or late `on_reconnect` after `Resolved` are no-ops returning the already-settled outcome without double-recording abandons or corrupting `SurrenderOutcome`.

---

## 3. Permadeath, Checkpoint & Settlement Integration

- **Permadeath preservation**: Converting an expired disconnect into `SurrenderOutcome` uses the same partition as `main.rs::process_surrender`:
  - `survivors`: alive unit IDs (`hp > 0`) owned by `player_id` — preserved.
  - `casualties`: already-dead unit IDs (`hp <= 0`) owned by `player_id` — remain permanently dead (`0 HP = permanent death`).
  - `reward_penalty_pending_balance = true`, `roster_persisted = true` for ranked matches.
- **Durability across writer crash/failover**:
  - `DisconnectFsm` is `Serialize + Deserialize` (`serde_json`) and stored inside `lab_checkpoints.payload` alongside `MatchState`.
  - Only the single valid fenced writer lease (`WriterRegistry` + `experimental_match_lease::guard`) commits `DisconnectState` transitions and final `Forfeit` checkpoints.
  - On failover, `adopt_orphans` / `HostedService::restore` restores `DisconnectFsm`, checks `clock_timestamp() >= deadline_ms`, and either resolves expired freezes cleanly or resumes the remaining freeze window without losing budget accounting.
- **Settlement (`lab::finalize`)**:
  - Once `DisconnectFsm` enters `Resolved`, the writer commits the terminal checkpoint + `lab_pending_results` row atomically before calling `lab::finalize` and updating ratings (losing the match as a surrender loss) and `abandon_count` (feeding `abandon_cooldown_secs`).
  - As established in W4-4, `free_practice` never applies permadeath, rating changes, or abandon cooldowns.
