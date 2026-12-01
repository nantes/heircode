# Implementation plan for the approved direction (2026-11-29)
Status: plan only. Nothing below is built except step 1. Numbers (window lengths, queue caps, grace days) are configuration, not decided.

1. DONE locally: consequence-free practice vs bots (free_practice flag; result only recorded). Evidence: docs/STATUS.md 14:06.
2. Rating per user (hidden strength + uncertainty) and displayed A/B band derived from it. No fixtures. Replaces the current league fixtures once approved for removal of the existing season code (existing systems stay until then).
3. Online queue: both players present and searching, window widens with wait up to a configurable cap; otherwise "no rival now". Needs a presence/queue mechanism that does not exist today (one encounter = one owner session; the rival is built server-side; the participant-as-rival guard stays until PvP is explicitly built).
4. Disconnect in ranked PvP: freeze turns and damage during a short configurable window with an anti-abuse cap; on expiry, surrender (survivors saved, fallen stay dead; rating counts a loss; repeat abandoners get escalating cooldowns).
5. Inactivity: uncertainty first, configurable grace, small visible steps, floor at the band edge; disabled by default. See docs/2026-11-29-inactivity-policy-proposal.md.
6. Theme: AI instead of cats; mechanics rationale (mixing two AIs, closing repertoire, permanent loss) and the name stay open.
Unknowns: population size, match length, disconnect frequency, team-strength balance. Measure before fixing numbers.

## Next approved unit (concrete)
Unit A: rating core as a pure Rust module (no DB, no matchmaking yet): strength + uncertainty per user, displayed value/band, configurable decay with the v2 experimental values, config struct. Unit tests: each scenario in research/decay_sim.py reproduced, counted-match rule, floor, cap, uncertainty growth and shrink. Acceptance: tests pass; no change to existing league code; not wired into play.
Unit B (after A): persistence of rating and a read-only display. Unit C: queue and presence. Unit D: disconnect freeze/surrender.
