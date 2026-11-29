# W6 — Rating & Inactivity Decay Integration Design Note

## 1. Scope & Boundary

This document is a **pure integration design note** per W6: no speculative per-user rating table, background cron, or live matchmaking code is wired into `server/src/` yet. It specifies how `Unit A` (pure rating + Glicko-2 decay core) and `Unit B` (persistence + read-only display) in `docs/2026-11-29-implementation-plan-approved-direction.md` integrate cleanly with the trustworthy match-settlement pipeline fixed in W4 (`lab::finalize`, `lab_pending_results`, `free_practice`, `clock_timestamp()`).

### Owner-Decided vs Open

| Category | Item | Source |
| --- | --- | --- |
| **Owner-Decided** | One rating per user (hidden matchmaking strength + uncertainty, displayed rank/band); no league fixtures in new model. | `DECISIONS.md` (2026-11-29 14:04) |
| **Owner-Decided** | Consequence-free local practice vs bots (`free_practice = true`): zero effect on rating, inactivity grace clock, or permadeath. | `DECISIONS.md`; `docs/2026-11-29-direction-and-open-design.md` |
| **Owner-Decided** | Rating decays after long inactivity ("time set by us"); absence computes purely without touching units, lineage, or corpses. | `DECISIONS.md`; `docs/2026-11-29-inactivity-policy-proposal.md` |
| **Owner-Decided** | Disconnect surrender counts as a rating loss while survivors stay alive (`SurrenderOutcome`). | `docs/2026-11-29-implementation-plan-approved-direction.md` |
| **Open / Experimental** | Exact experimental initial values (v2 + 14:15 corrections): `grace_days = 42`, `decay_per_day = 5`, `max_decay_cap = 120`, `decay_floor = 1100` (only limits decay, never raises anyone below it), Glicko-2 Step 6 $\phi' = \sqrt{\phi^2 + \sigma^2}$ capped at `350`, `rating_period_days = 7`, `volatility = 0.06`, `provisional_rd_threshold = 110`, `scale = 173.7178`. | `docs/2026-11-29-inactivity-policy-proposal.md` |
| **Open Design** | Rematch farming & collusion mitigation rules, whether raw numeric MMR is shown alongside A/B bands, initial seeded rating for new accounts, exact mutual-disconnect rating weight, A/B band boundary thresholds. | `docs/2026-11-29-inactivity-policy-proposal.md` (14:15 review); `docs/2026-11-29-direction-and-open-design.md` |

---

## 2. Atomic Settlement Integration (`lab::finalize` + `meow_rating_ledger`)

A core invariant from W1/W4 is **exactly-once terminal settlement** even under writer crashes (`fail_before_publish`), orphaned-match recovery (`adopt_orphans`), or manual/HTTP retries (`recover_match` / `HostedService::restore`). Updating ratings outside `lab::finalize`'s transaction would recreate split-brain bugs (e.g., applying rating delta twice on recovery or losing the update on crash).

### Proposed Schema & Transaction Contract
1. **State table (`meow_player_ratings`)**:
   - `player_id TEXT PRIMARY KEY`
   - `mu DOUBLE PRECISION NOT NULL` (internal Glicko-2 mean or 1500-centered scale)
   - `rd DOUBLE PRECISION NOT NULL` (deviation $\phi$, capped at `config.max_rd`, e.g., experimental `350.0`)
   - `sigma DOUBLE PRECISION NOT NULL` (volatility $\sigma$, e.g., experimental `0.06`)
   - `displayed_rating INTEGER NOT NULL` (materialized post-decay base rating at `last_valid_match_at`)
   - `last_valid_match_at TIMESTAMPTZ` (`NULL` until first completed ranked/PvP match; updated strictly via PostgreSQL `clock_timestamp()`)
2. **Idempotency ledger (`meow_rating_ledger`)**:
   - `match_id TEXT NOT NULL`, `player_id TEXT NOT NULL`, `applied_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp()`, `delta_displayed INTEGER NOT NULL`, `pre_rating INTEGER NOT NULL`, `post_rating INTEGER NOT NULL`, `outcome TEXT NOT NULL` (`win` | `loss` | `draw` | `disconnect_forfeit`).
   - `PRIMARY KEY (match_id, player_id)`.
3. **Exactly-once application inside `lab::finalize`**:
   - Guard: `if free_practice { skip rating & absence clock update }` — matches W4-4's isolation boundary so local bot practice never resets the inactivity timer or mutates ratings.
   - Inside the single `BEGIN ... COMMIT` transaction of `lab::finalize` (after verifying `lab_matches.status != "completed"` and locking participant rows in sorted `player_id` order to prevent cross-writer deadlocks):
     1. `INSERT INTO meow_rating_ledger(match_id, player_id, ...) VALUES (...) ON CONFLICT (match_id, player_id) DO NOTHING RETURNING match_id`.
     2. Only when a row is newly inserted: materialize any accrued visible decay onto `displayed_rating`, advance `rd` for elapsed idle rating periods ($\phi' = \min(\phi_{\max}, \sqrt{\phi^2 + k \sigma^2})$ or iterated Step 6), apply the Glicko-2 match outcome (`SurrenderOutcome` counts as `loss` for the disconnected player), reset `last_valid_match_at = clock_timestamp()`, and commit together with `lab_matches.status = 'completed'`.
   - Recovery (`recover_one`, `adopt_orphans`, `HostedService::restore`): because `lab::finalize` owns both `lab_matches.status = 'completed'` and `meow_rating_ledger`, crashing before commit rolls back both, and crashing after commit replays idempotently without double-counting MMR or decay.

---

## 3. Pure Absence Calculation, Clock Safety & Tradeoffs

Following the **14:15 corrections** in `docs/2026-11-29-inactivity-policy-proposal.md`:
- **Pure read-time projection**: Displayed rank and provisional flag are computed lazily as a pure function of `(stored_row, now_utc)`:
  - Let `elapsed_days = floor(max(0, now_utc - last_valid_match_at) / 86400s)`.
  - **Clock safety**: If `now_utc < last_valid_match_at` (NTP step backward / skew), clamp `elapsed_days = 0` — never synthesize negative absence or raise rating.
  - All stored timestamps use PostgreSQL server `clock_timestamp()` UTC (`TIMESTAMPTZ`), never client clocks.
  - No nightly decay daemon is required: read queries (`GET /me/...`, leaderboard, queue band) project the exact same decay without background write amplification; playing a valid match materializes the already-shown decayed value as the new base before applying match gain/loss.
- **No "counted match by rival gap" penalty**: Any completed valid ranked PvP match resets the absence clock regardless of rating gap (under small pilot populations, matched players may span a wide gap legitimately). Rematch farming / collusion must be mitigated separately (e.g., diminishing rating updates or cooldowns against repeated opponent pairs — **open design**).
- **Floor semantics & Blizzard-observed pile-up risk**:
  - `decay_floor` (e.g., experimental `1100`) **only caps downward visible decay** (`post_decay = max(min(stored, decay_floor), stored - capped_loss)`): if a player is organically rated `950`, inactivity decay does **not** raise them to `1100`.
  - **Tradeoff / risk**: Both Blizzard (Overwatch 2 Bronze 5 pile-up) and Lichess/Riot observations warn that aggressive visible decay pushes dormant accounts toward the floor/lower bands. Separating `rd` growth (uncertainty expands via Step 6, marking the account `"provisional"` when `rd >= provisional_rd_threshold`) from capped visible decay avoids punishing a returning player in matchmaking while keeping visible tiers accurate. Final numbers remain deferred to playtest telemetry.
