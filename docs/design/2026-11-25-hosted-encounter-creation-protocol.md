# Hosted Preparation & Atomic Encounter Creation Protocol

Date: 2026-11-25  
Work order: private web pilot

This document defines the server-authoritative contract for authenticated club preparation, equipment/formation mutation, and atomic hosted encounter creation with PostgreSQL writer ownership (`meow_writer_leases`).

---

## 1. Identity & Authorization Invariants

1. **Trusted principal only**: Every preparation and encounter-creation route is mounted inside `web_identity::scoped_router`, guarded by `require_session`.
   - `require_session` enforces a single `Cookie` header, a single `meow_session=` token, active `AccountSessionVerifier` validation against `meow_private_sessions` + `meow_private_accounts`, strict `Origin` equality on all non-`GET` and `/ws` requests, and `Cache-Control: no-store`.
   - Handlers extract only `Extension<VerifiedPlayer>`. Request bodies and query parameters NEVER supply an owner/player ID, opponent ID, or winner ID. All JSON payloads use `#[serde(deny_unknown_fields)]`.
2. **Server-derived opponent**:
   - Solo hosted encounters reuse the existing club schedule / practice opponent rules:
     - If `club.competition.mode != "friendly"`, the opponent is deterministically resolved/materialized via `club::scheduled_opponent_tx(&mut tx, player, &club)` inside the creation transaction.
     - If `club.competition.mode == "friendly"`, the opponent is `club.competition.opponent` (when set), otherwise `MEOW_LAB_PRACTICE_PLAYER` (if configured).
   - **Hard guard against real-participant collision**: Before locking or enrolling the opponent, the transaction verifies `opponent != player` and, when `meow_private_accounts` exists, verifies `NOT EXISTS(SELECT 1 FROM meow_private_accounts WHERE owner_id = $1)`. A solo authenticated entry can NEVER select or lock another authenticated participant's roster.
3. **No silent replenishment**: Existing eligibility rules (`alive`, `!retired`, `!locked`, `club.day >= adult_at`, `club.day < dies_at`, `club.day >= unavailable_until`, `!training`, valid non-destroyed class chip assigned in `lab_chip_assignments`, learned skill) govern both the player's squad (1 to 3 chosen units) and the opponent's squad (1 to 3 living equipped units). Casualties are never resurrected or refilled.

---

## 2. Preparation Mutation Endpoints (HTTP POST, Session-Gated)

All preparation mutations run synchronously over authenticated same-origin HTTP POST inside `scoped_router` (`Content-Type: application/json`, `Cache-Control: no-store`, fail closed if `!player.is_active()` or `state.checkpoint.writes_blocked()`):

- `POST /me/equipment` (`{ entity_id, chip_id, ability }`) -> calls `lab_equipment::edit(pool, player.id(), ...)` and returns updated `lab::inspect` JSON (or `400`/`409`/`503`).
- `POST /me/club/action` (`{ expected_day, action, first, second, ability, deployment_order }`) -> calls `club::act_with_deployment(pool, player.id(), ...)` and returns updated `lab::inspect` JSON. Note: `"rival"` continues to create a separate isolated bot roster (`local_rival_*`, never mapped in `meow_private_accounts`).
- `POST /me/lineup` (`{ expected_day, choices }`) -> calls `club::save_lineup(pool, player.id(), choices, expected_day)` and returns updated `lab::inspect` JSON.
- `GET /me/roster` -> read-only `lab::inspect(pool, player.id())` (`REPEATABLE READ`), enriched with `"hosted_preparation": true` when running under a hosted writer.

All DB mutations lock `lab_players(id) FOR UPDATE`, reject when the owner has an active row in `lab_matches`, reject stale `expected_day`, reject foreign/dead/retired/locked units and foreign/destroyed/incompatible chips, and never leak another owner's state.

---

## 3. Atomic Encounter Creation & Writer Lease Protocol

### Schema Addition

```sql
CREATE TABLE IF NOT EXISTS meow_encounter_requests (
    owner_id TEXT NOT NULL REFERENCES lab_players(id),
    request_id TEXT NOT NULL,
    match_id TEXT NOT NULL REFERENCES lab_matches(id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    PRIMARY KEY (owner_id, request_id)
);
```

`request_id` is 32–64 lowercase hex characters generated per explicit user click.

### Single-Transaction Linearization (`POST /me/encounters/practice`)

1. **Pre-flight**: Verify `player.is_active()`, `!state.checkpoint.writes_blocked()`, `state.checkpoint.is_hosted_writer()`, valid `request_id` (32–64 lowercase ASCII hex), and `1 <= choices.len() <= 3`.
2. **Idempotency fast-path & serialization**:
   - Begin PostgreSQL transaction `tx`.
   - Lock `SELECT id FROM lab_players WHERE id = $1 FOR UPDATE` on `player.id()`.
   - Check `meow_encounter_requests` for `(player, request_id)`:
     - If already recorded -> inspect `lab_matches.state`:
       - If `'active'`: if `registry.route(pool, &match_id)` is `Some(_)`, return `200 OK { state: "ready", match_id }` (idempotent replay); otherwise return `409 Conflict` / `OtherInstance`.
       - If `'completed'`: return `409 Conflict` (`RequestAlreadyCompleted`). Do NOT create a replacement match.
   - Check `active_match` for `player` in `lab_matches JOIN lab_match_units WHERE state = 'active'`: if true, rollback and return `409 Conflict` (`ActiveMatchExists`).
3. **Club & opponent resolution under lock**:
   - Load `club = club::load_tx(&mut tx, player)` (`FOR UPDATE` on `meow_clubs`).
   - If `expected_day` is provided and `club` exists, verify `club.day == expected_day`.
   - Resolve `opponent`:
     - Non-friendly mode (`league` / `cup`): `club::scheduled_opponent_tx(&mut tx, player, &club)`.
     - Friendly mode: `club.competition.opponent` or `MEOW_LAB_PRACTICE_PLAYER`.
   - Enforce `opponent != player` and verify `opponent` is not in `meow_private_accounts`.
   - If `opponent > player`, release/keep deterministic order by checking `SELECT id FROM lab_players WHERE id = $1 FOR UPDATE` on `opponent` (note: non-human practice opponents are only ever paired with this single owner, or created fresh per owner, so lock acquisition cannot deadlock across distinct owners; if two human owners ever share `MEOW_LAB_PRACTICE_PLAYER`, enforce no active match on `opponent` as well — returning `409 OpponentBusy` if busy).
4. **Validation, Snapshots & Unit Locks**:
   - Validate `club::validate_club(&club, &choices)`.
   - Lock player's eligible `lab_owned_units FOR UPDATE OF o` + `EXISTS(lab_unit_locks)` check (`NOT EXISTS`). Verify all chosen IDs are present, order them per `choices`, run `preparation::prepare`, insert `lab_matches(sid, 'active')`, lock units (`lab_unit_locks`), snapshot `lab_match_chips` via `lab_equipment::snapshot`, and build initial `EntityState` / `CombatGenes` / `deployment_slots`.
   - Lock opponent's living, non-retired, unlocked units with intact assigned chips (`FOR UPDATE OF o, c, a`), enforce `1..=3` usable units (no silent replenishment), insert opponent `lab_unit_locks`, `lab_match_units`, `lab_match_chips`, and build opponent `Team`.
   - Insert initial `lab_checkpoints(match_id, payload)` (same initial `Match` with `tick: 0` and `practice_player: Some(opponent)`).
5. **Acquire Writer Lease Inside the Same Transaction**:
   - Call `experimental_match_lease::acquire_in_tx(&mut tx, &sid, &registry.owner)`.
   - If `None` (unexpected conflict), return error so `tx` rolls back completely (zero orphan locks, matches, or chips).
6. **Record Idempotency Key**:
   - `INSERT INTO meow_encounter_requests(owner_id, request_id, match_id) VALUES ($1, $2, $3)`.
7. **Commit `tx`**:
   - Up to `tx.commit().await`: crash or DB failure leaves PostgreSQL untouched (zero matches, zero unit locks, zero leases).
8. **Post-Commit Publication**:
   - Only AFTER `tx.commit().await` succeeds:
     - `registry.register_committed(lease)`
     - `registry.allow_players(&game.players)`
     - `state.matches.lock().unwrap().insert(sid.clone(), game.clone())`
     - Broadcast `MatchFound` and initial `GameState` on `state.tx`
     - Return `201 Created { "state": "ready", "match_id": sid, "opponent_name": ... }`.

---

## 4. Crash, Failure, Uncertainty & Settlement Rules

1. **Concurrent same-owner starts**: Blocked on `SELECT id FROM lab_players WHERE id=$1 FOR UPDATE`. Winner commits match + locks + lease; loser sees active match (or matching `request_id`) and returns `409 Conflict` (or idempotent `200`) with zero duplicate matches or orphan locks.
2. **Pre-commit crash / DB failure**: PostgreSQL aborts transaction; nothing exists.
3. **Post-commit crash before in-memory publication**: `lab_matches`, `lab_match_units`, `lab_unit_locks`, `lab_match_chips`, `lab_checkpoints`, `meow_writer_leases`, and `meow_encounter_requests` are all durable in PostgreSQL. On reload/restart (`HostedService::restore()`), the server claims the active match lease and restores the exact `sid` (`tick = 0`) into memory; client reloads `/me/match` -> `Ready { match_id: sid }` and resumes.
4. **Uncertain HTTP response**: Browser treats network error / timeout on `POST /me/encounters/practice` as uncertain, NEVER retries automatically, and instructs the user to reload to check confirmed state (`/me/match` and `/me/roster`).
5. **Turn execution & Bot opposition**:
   - Human turns arrive as sequenced `TurnAction { match_id, expected_tick, action }` on authenticated `/ws` and commit via `CheckpointStore::checkpoint_typed` (`experimental_match_lease::guard` inside checkpoint `tx`).
   - Practice opponent turns execute only in the instance holding the valid `MatchLease` (`registry.token(sid).is_some()`) via `state.process_action_at(..., Some(tick))`, which likewise acquires the `meow_writer_leases` guard before committing.
6. **Terminal settlement & Next encounter**:
   - Terminal commit writes `lab_pending_results` in the same lease-guarded checkpoint transaction before broadcast.
   - `publish_lab_result` runs idempotent `lab::finalize` (`lab_outcome_units`, dead units, destroyed chips, `club::settle` advancing `club.day` and competition record, `lab_matches.state='completed'`, deleting `lab_unit_locks`), sets `effects_applied = TRUE`, and releases the finished match's writer lease (`registry.release_one`).
   - On startup (`HostedService::restore`), `lab::recover(&pool)` executes BEFORE restoring active matches so any crashed terminal decision completes settlement cleanly before `/me/match` reports `Waiting`.
