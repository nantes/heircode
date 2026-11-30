# New player: tokens or 3 adults, and a synthetic market (design, local, not approved to build)

Source: Ivan, 30 Nov 11:38, relayed by Main. New player gets tokens priced equal to the 3 starting adults. They may take the 3 adults, or spend the budget in a market of synthetics. Players may list any synthetic for sale. All numbers below are provisional proposals.

## State of the code
No unit market exists. `economy.rs` is a legacy cosmetics wallet (fragments/premium); not reusable for units. Provisioning, ownership, locks (`lab_unit_locks`), chips and the pending-result staging exist and are the base.

## Design
- One currency, "tokens", integer, ledger table (append-only), balance derived. No other source than: start grant, sales, and match rewards only if Ivan decides so later.
- Start grant = price of the 3 adults. Choice is made once: take the 3 adults, or keep the tokens.
- Listing: owner, unit, ask price. The unit is locked (cannot be equipped, bred, or queued) while listed. Cancel anytime if not sold.
- Purchase is one transaction: check buyer balance, check listing still open and unit alive, move tokens, move ownership and class chip, write ledger rows. Seller is paid the price minus a fee (sink).
- Dead or retired units cannot be listed. A unit that dies in a match while listed is impossible because it is locked from play.

## Risks and answers
1. Initial prices: with no sellers a token-only newcomer has nothing to buy. Fix: the "3 adults" path stays; the market path is only offered when at least N listings (adults) exist, else the screen says so. Needs a floor so the budget can always buy 3 equivalent adults at the reference price.
2. Inflation: tokens enter only by start grant, so each new player adds supply of 3 adults' worth. Population grows by synthesis and dies, so units are the real inflation. Fee on sales plus a listing fee remove tokens. Do not add token income from matches until prices are observed.
3. Seller without stock: listing locks the exact unit; buyer sees only open listings; a sold or dead listing fails the transaction cleanly with no partial state.
4. Abuse: one person with several accounts selling to themselves (token laundering, wash trading to farm anything); sniping mispriced listings; dumping dying units; ranking manipulation by buying strong units. Mitigations: purchase locks a bought unit from ranked for a short cooldown; ask price bounds (min/max around a reference); fee; per-account daily listing cap; ledger audit by operator. Multi-account cannot be fully closed while accounts are invited by hand, which is a current mitigation.
5. Permadeath interaction: a seller may sell a unit at the edge of death (low HP, recovering). Show HP, age, recovery state in the listing. Do not hide.
6. Rankings: units are bought, so rank depends on money. Rating belongs to the player, not the unit, which already holds (one ranking per user).

## What to build first (local)
1. Token ledger plus start grant and the take-3-or-tokens choice (extends `provision_player`), tests for parity and refusal.
2. Listing + atomic purchase with unit lock, isolated PG tests (double buy, buy dead, buy own, insufficient tokens, crash mid-purchase).
3. Client list/buy screen; then fee and bounds after seeing test prices.

## Decisions for Ivan
- Reference price of an adult in tokens, and fee size.
- Can a newcomer who chose tokens be left with an empty market (we propose: market path hidden until listings exist).
- Are match rewards in tokens ever allowed.

## Ivan's answers (30 Nov 11:46, relayed by Main): "ok a todo"
- Price of an adult is not fixed. It derives from its stats and what it is worth, including a perk that is both good and bad; value comes from that. (Pricing formula still to design.)
- Fee: a charge on each sale between players that removes tokens from circulation. Optional in V1.
- Market option stays hidden for now. It is a nice to have, documented here so it is not lost. Do not build it now.
- Priority: playable Meow (ranked play, breeding, teams) before the market.

## Standing rule (Ivan, 30 Nov 11:46): keep the door open
Every design or data change must stay compatible with the market. Check this for each change and note the hook here. Hooks that exist or must be kept:
- Unit identity: stable unit id, never reused; stats and perk stored on the unit (base of value).
- Ownership: single owner field changed only in one transaction (provisioning already does this for creation); no code may assume owner is immutable.
- Lock: `lab_unit_locks` is the place a "listed" lock goes; equip, breed and queue must read it.
- Chips: the class chip follows the unit on transfer.
- Ledger: any future token movement is append-only rows; do not store a mutable balance as the only truth.
- Rating stays on the player, not the unit.
- Provisioning (`provision_player`) is where the take-3-or-tokens choice attaches.

## Deferred package for the AG loop (Ivan, 30 Nov 11:47): "no tenemos que hacerlo, agregalo al loop de AG cuando toque"
Do NOT run now. When the market is resumed: Colab preferred (existing credits, no purchases, no paid LLMs), AG if Colab does not work (large package with header NEW/EXISTING window + folder).
- Batch 1: gene grid through `server/src/duel_probe.rs` (real `process_action`, practice policy on both sides). Each gene at 3-5 levels, one at a time vs the base unit 100/10/20/30, then pairs; swap sides and first turn; N per cell. CSV per match: both gene sets, winner, survivors, remaining HP, actions. Measures combat effect of genes only, with automatic policy; not market value, not balance with humans.
- Gaps: perk not measurable in the probe (unconfirmed whether the engine models it); damage dealt/taken, kills, ticks alive and ratings at play time are not recorded today.
- Known risk: Colab sessions were blocked before by Google re-verification needing Ivan's SMS code.
- Optional recording (not done, not cheap): additive columns on `lab_outcome_units` written in the finalize transaction (damage, kills, ticks alive, ratings, ranked flag). Touches the crash-safe settlement path and needs engine fields to be confirmed first.

## Package ready: batch 1 (not run at volume; launch "cuando toque", max out Colab, AG if Colab fails)
Rule (Ivan, 30 Nov 11:47-11:48): heavy compute goes to Colab with existing credits only (no purchases, no paid LLMs); AG with a large package (header NEW/EXISTING window + folder) if Colab does not work. Not before its time, playable first.
- Command (from `server/`, needs a Rust toolchain; CPU is enough, no GPU):
  `GRID_OUT=/tmp/grid.csv GRID_LEVELS=0,1,2,3,4 GRID_PAIRS=1 cargo test --features private-hosted grid_batch1 -- --ignored --nocapture`
- Test: `duel_probe.rs::grid_batch1` (commit 7ba6b83). Real `process_action`, practice policy on both sides. Cells = base unit with up to 1 (or 2 with GRID_PAIRS=1) genes raised to levels 0..4 (hp 100/110/120/135/150, speed 10/14/18/24/30, power 20/25/30/36/40, energy 30/33/36/40/45) vs the base 100/10/20/30. 4 variants per cell (swap positions x who moves first).
- CSV columns: cell,rep,swap_pos,b_first,a_hp,a_speed,a_power,a_energy,b_hp,b_speed,b_power,b_energy,winner,a_alive,a_hp_left,b_alive,b_hp_left,actions. Sample: `/downloads/grid_batch1_sample.csv` (452 duels).
- Measured locally on 1 CPU: 452 duels in 2.2 s of test time (about 5 ms per duel); build about 14 s. 1 million duels is roughly 1.4 h on one core; Colab CPU cores scale it by parallel processes.
- Determinism: repeating a cell gives identical results (checked, 0 differences in 60 duels), so GRID_REPS adds nothing. Volume must come from wider grids (finer levels, 3 and 4 gene combos, other opponents than the base unit), not repetition. Levels are currently a fixed table in the test; make them configurable when launching.
- Limits: genes only, automatic policy; no perk, no human decisions; not market value, not balance against humans. Damage/kills/ticks per unit still not recorded.
- Hook: results feed the stats+perk value base; unit identity and snapshot stay unchanged.

## Delivery rules (Ivan, 30 Nov 11:54)
- Colab has no queue: send work directly when it is time.
- AG has its own worker that picks the best option among what it receives. Every AG package starts with a short pitch on why it is the best option: what Ivan's project gains if AG takes it first (impact, prior evidence, cost, risk if postponed), then the header NEW/EXISTING window + folder. Packages are large, never crumbs.
- Pitch draft for batch 1 (use only if Colab fails): Impact: first measured value curve per stat, the base for pricing synthetics and for balance. Evidence: the test runs and writes CSV locally (452 duels in 2.2 s, deterministic, sample included). Cost: CPU only, no paid services. Risk if postponed: market pricing and stat balance stay guesses. Scope is genes only with automatic policy; no perk, no humans.
