# Proposal: new-account onboarding and single entry to the approved direction (30 Nov 2026)
Status: proposal only. Nothing implemented, nothing deployed, no rule or policy changed. Written from the existing code, runbook and Ivan's recorded direction.

## What exists today (read from code and docs)
- Accounts: operator-provisioned. Each participant is one `lab_players` row plus one `meow_private_accounts` mapping, entered with a one-use invitation (runbook section 4, `private_session_exchange.rs`). The session-admission plan deliberately has no HTTP signup or provisioning endpoint.
- Starting roster: no production code creates it. Founders and chips come from SQL fixtures (`lab_equipment_fixture.sql`, `lab_practice_fixture.sql`, run by `private_hosted_runner.rs` on first start) and from test helpers. The runbook checklist (line 128) lists "starting roster seed script" as required and undefined.
- Club: `club::create_club` (opt-in action) refuses with "Sin bichos todavía" when the account owns no units; `ensure` builds the club (league table in B) from owned units.
- Inherited constants already in the product: `rebuild` creates three adult units (triangle, square, circle) with genes 100/10/20/30, all repertoire options learned, formation 2, plus a class chip each.
- Entry: the club panel carries a link "Ranking: buscar rival humano..." to `/ranked-queue.html`; the ranked flow needs equipped units and a saved lineup. Practice vs bots exists and has no consequences.

## Approved direction this must follow (Ivan, 29 Nov)
One ranking per user, A/B divisions, start in B; no calendar fixtures; human PvP online; bots only as consequence-free practice; championships an aspiration without format.

## Minimal coherent flow
1. Account: keep the operator-issued invitation (identity design already made; open signup is not needed for a private version).
2. Provisioning: one function `provision_player(account)`, run by the operator command that issues the invitation, in one transaction: `lab_players` row, three starting units and their chips, club row, no rating row (unrated 1500, band B by existing rule). Reuse the rebuild constants so a new account and a rebuilt club start from the same three units. It replaces the SQL fixtures for real participants; idempotent; refuses an existing account.
3. First screen after the invitation is consumed: the ranking page (rating + band + queue), not the club panel. Where something is missing it says what to do next, in this order: equip (class chip + ability), save lineup, "Buscar rival". Roster management (breed, train, equip, lineup) is one link away.
4. Practice vs bots is labelled "Práctica sin consecuencias" and stays secondary.
5. League, cup, championship and friendly-with-consequences are taken out of the main flow (hidden behind a flag, not deleted). This is consistent with "no calendar fixtures". Deleting that code stays a separate step, as the approved plan says it needs explicit approval.
6. After a loss that leaves fewer than two living: the existing Reconstruir path. With two or more: breed as today.

## Technical defaults chosen here (stated, not questions for Ivan)
- Starting set equals the rebuild set (three units, gen 1, base genes). Reason: it is already in the product and keeps one definition of "base unit".
- Provisioning is operator-side, not a public endpoint (security design already in the repo).
- Hiding legacy modes is a flag, so reverting is trivial.

## Decisions that really are open (for product review, with recommendation)
1. Start units: three adults ready to fight (recommended, matches rebuild and avoids a dead first hour) vs fewer units or infants (adds a tutorial of waiting days; not recommended before real play).
2. Whether to delete legacy league/cup code once hidden (recommend keep for now; only affects maintenance).
3. Open signup instead of invitations (needs identity proof and abuse limits; outside a private version).

## Verification plan when implemented (not done now)
- Isolated PG test: provision → account has 3 units, 3 chips, one club, no rating row, band B; second call refused.
- Real client: invitation → ranking page shows next step → equip → save lineup → queue joins; two fresh accounts pair and play once. Two real devices are still outside local reach.
- Not covered: onboarding copy, theme text (AI, not cats) and the in-world meaning of breeding and rebuild remain open.

## Implemented 30 Nov (local, no deploy)
- `server/src/provisioning.rs` `provision_player(account, owner)` and operator flag `--private-provision ACCOUNT OWNER` (before `--private-issue`): one transaction creates the player, three base units (triangle, square, circle; genes 100/10/20/30), one class chip each and the account mapping, then the club via `club::ensure`. It refuses an existing owner or account and invalid ids with no partial rows. No HTTP endpoint. No rating row (unrated 1500, band B).
- Test `provisioning_creates_the_starting_set_equal_to_rebuild_and_refuses_existing` (isolated PG): passes; checks equality with what `rebuild` creates (units, chips, life values).
- Ranking page: when no lineup is saved it shows the next step (equip, save lineup of one to three, come back). Real client check: hidden when the lineup exists; visible with the text when cleared. Screenshot N-ranking-next-step.png.
- Not done: making the ranking page the first screen after login (the game page `/` is today's landing), hiding legacy league/cup/friendly behind a flag, and a full real-client run from a provisioned account (equip, save, queue, play). Those are the next chained items.

### Provisioned account, real client, end to end (local)
Demo server flag `MEOW_DEMO_PROVISIONED=1` makes the two demo players come from `provision_player` instead of seeding (script prov-e2e.mjs). Observed: 3 units and 3 chips each; ranking page shows the next-step hint; in the real club panel each player assigns a chip, includes a unit and saves the lineup; the hint disappears; both join the queue, are paired, confirm, the server creates the ranked encounter and both open the board (turn 0, own units 100 HP 4 AP). The match was not played to the end here; settlement, deaths and re-breeding were verified in earlier sections. Captures in /downloads/rq-provisioned-shots.

### Ranking as first screen (client only, local)
- First load of `/` in a browser session with no match to resume goes to `/ranked-queue.html` (sessionStorage `meow-landed`); the ranking page has "Mi plantel" linking to `/?hosted=1&roster=1`, which opens the club panel. Later visits to `/` in the same session open the club panel as before. A player with an active match is not redirected (admission "ready" opens the board).
- Real client check (kill9.mjs SC=L, capture L1-landing-ranking.png): first visit lands on the ranking page; the roster link opens the club panel; the second visit stays on the club panel.
- Legacy modes: the club panel already folds league/cup/friendly into a collapsed block titled as local bot mode not counting for the ranking (earlier cleanup). No flag was needed; nothing removed.

### Generation 3 through the real UI, provisioned account (local)
prov-gen3.mjs (server with `MEOW_DEMO_PROVISIONED=1`): Alba starts with units 1, 2, 3 (generation 1, no seeding). Real club panel: "Cruzar estos dos bichos" with parents #1 and #2 gives #7 (generation 2); five "Resolver entrenamiento y avanzar un día" clicks (day 5, #7 adult); the two parent selects ("Primer padre", "Segundo padre") set to #3 and #7; "Cruzar" gives #8, generation 3, parents #3 and #7 (DB row and journal line "Nació #8, generación 3, de #3 y #7"; capture /downloads/rq-gen3-shots/04-after-breed2.png inspected). This closes the earlier limit "generation 3 only through club actions on PG".
Correction: the parent selects only list recovered parents (client filter on fatigue, same rule on the server); #1 and #2 bred on day 0 and were recovered by day 5, so listing them was right. Deaths were not part of this run (death and chip destruction by combat were verified in the earlier run on the real UI).

## Real redemption check (30 Nov, local, TLS proxy)
Fresh PG, real binary, `--private-provision` then `--private-issue`, local TLS proxy with a self-signed cert for the configured origin, real Chrome. Credential redeemed through `POST /session/exchange` from the page origin: 204, session cookie set. `/ranked-queue.html` as a new player shows: "Rating no disponible por ahora", "No estás en la cola", the equip-first hint, "Buscar rival" enabled, link "Mi plantel". The roster page shows "Cuenta verificada: <owner> · Sesión privada", day 0, 3 alive. Observations only, nothing changed: a new player with no rating sees "Rating no disponible por ahora" (no mention of division B); "Buscar rival" is enabled before a lineup is saved (what the server does on that click is not verified here). Script: `/downloads/redeem.mjs`; captures in `/downloads/rq-redeem-shots`.

## Fixes after the redemption check (30 Nov, local)
- Cause found for "Rating no disponible por ahora" on a new player: the private runner never ran `rating_store::migrate`, so `user_ratings` did not exist and `/me/rating` answered unavailable. It was not a product wording issue. Fix: `rating_store::migrate` added to `private_hosted_runner.rs` (idempotent `CREATE TABLE IF NOT EXISTS`). Not covered by any test before: the migration was only called from tests. Settlement of a ranked match on the private runner would have hit the same missing tables (not run to confirm).
- New player now sees "Rating 1500 · banda B ... Los jugadores nuevos empiezan en la banda B." (approved fact: players start in B).
- "Buscar rival" is disabled until a lineup is saved, and enabled again after saving (verified: provisioned accounts save a lineup and pair).
- Harness note: `prov-e2e.mjs` now opens the roster with `&roster=1` (the first-load redirect to the ranking page had broken it).

## Independent review of the ranked loop (30 Nov): verification against the code
The review covered part of the package (it arrived truncated), so these are claims until checked.
- F-01 confirmed, fixed (lab.rs: void refused over a staged result; late result refused on a voided match). Test `void_and_staged_result_exclude_each_other...`; the staged-then-void path reproduced pre-fix.
- F-10 confirmed, fixed (recover tries every row, reports the first failure).
- F-02 confirmed, fixed (queue request id mixes a per-instance value; test reproduced pre-fix).
- F-06 confirmed, fixed (a failed start with a member who left dissolves the pair; test reproduced pre-fix).
- F-04 confirmed by reading, fixed: episode insert is atomic with the absence, a void only happens while somebody is still absent, a stale episode is dropped. Unit test covers the decision helper; the full both-absent scenario suite (6 scenarios) still passes. The race itself was not reproduced with real timing.
- F-05 partly: a failed void is now retried (technical 5 s pause) while the episode is current. Not exercised with an injected database failure. The other half (failure in the 45 s surrender path) is not checked.
- F-03: not a bug by the proposal. Scenario 3 of the both-absent suite encodes it on purpose ("si vuelven los dos sigue; si no, se anula"). The edge the review describes (one returns, the other stays away, annulled instead of surrender) is a product edge; not changed.
- F-07: not confirmed. `/me/queue` polling already calls `match_ended` when the match is no longer active (web_identity.rs:224).
- F-08: not confirmed by reading. `checkpoint_typed` locks the checkpoint row `FOR UPDATE` first, which serializes the writers before the pending-result read.
- F-09: lock order on the ranked path is consistent (initiator is the smaller id). Cross-path deadlock and bot/private validation not confirmed. Not tested.
Product: the "rival disconnected" notice is cleared when the result is final (client/src/main.ts handleGameOver); verified in Chrome real after a surrender settlement.
