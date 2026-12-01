# Inactivity and ranking: calibrated, configurable proposal (2026-11-29)

Ivan (29 Nov 14:04): ranking should drop if a player does not play for a long time. The time is ours to configure. Research how others avoid unfun or disproportionate decay. Exact numbers are not fixed by him.

## What primary sources document
- League of Legends (https://support-leagueoflegends.riotgames.com/hc/en-us/articles/4405783687443): decay only for Diamond and up. Banked days: each match adds days (Diamond: 7 per match, max 28, 28 initial days). Only after the bank is empty is LP lost daily (Diamond: 50 LP). Lower tiers never decay.
- Overwatch 2 (https://overwatch.blizzard.com/en-us/news/23973730/competitive-play-update-teaming-up-for-better-matches/): hidden MMR is lowered during absence and uncertainty grows, so a returner moves fast in either direction (back up if still good, down if skill really fell). The displayed tier/division is removed if no games for a whole season. Blizzard states that adding MMR decay had an unintended effect: more players than wanted piled into the lowest tier (Bronze 5), and they made adjustments to let them climb out.
- Pokemon Showdown (https://pokemonshowdown.com/pages/ladderhelp/): rating floor 1000; decay applies only above 1400, scaled by how far above; 0 games in a day loses 1 point per 50 above 1400, playing more than 5 games stops decay. Their own note: purpose is to fight rating inflation.
- Lichess FAQ (https://lichess.org/faq): no point loss for absence; uncertainty grows; rating shown as provisional after about a year of inactivity; not on leaderboard.

## Observed vs my proposal
Observed: all four separate displayed rank from uncertainty; two of them (Riot, Showdown) apply visible decay only at the top; Riot gives a grace bank; Blizzard saw pile-up at the bottom after decay.
Proposal (mine, no numbers fixed): 
1. Two values: matchmaking strength (hidden) and displayed rank/band.
2. Absence first raises uncertainty (matchmaking widens, returner converges fast). No visible loss.
3. Visible decay only after a configurable grace period, only of the displayed band, in small steps, with a floor at the A/B band edge or the bottom band, so nobody falls out of the game. Playing a match refills part of the grace bank (Riot-like).
4. Decay never touches creatures, units, or lineage; only rank.
5. Returning player: first matches are placement-like (high uncertainty), not punished.
6. All values live in one config (grace days, bank per match, max bank, step size, floor), so we can tune them without code changes.
Starting values below are EXPERIMENTAL and reversible, read from config; they are enabled in the build branch (Ivan asked for decay), not declared final.

## Risks
- Decay pushes absent players down; the pile-up at the floor reduces the quality of low bands (Blizzard's experience). A floor shared with returners' uncertainty reduces it but does not remove it.
- With a very small population, decay of a few players moves the bands a lot.
- Displayed rank dropping while matchmaking strength does not, can feel dishonest; the UI must say which is which.

## Experimental initial values (v2, read from config, not final)
- Grace: 42 days since the last counted match. Every counted match resets the grace to 42 (Riot-style bank, but a reset instead of an increment, because v1 with +3 days per match emptied the bank for anyone playing every 20 days).
- Counted match = against an opponent whose strength is within 200 points of the player. Reason: otherwise returning to beat weak rivals keeps the rank for free.
- Decay after grace: 5 displayed points per day, cap 120 per absence, floor 1100 (nobody falls below the floor, Showdown-style), decay touches only the displayed rating. Never units or lineage.
- Uncertainty (matchmaking): grows with absence from 50 to 350 over about 100 days (Glicko-style), shrinks with each match, so a returner converges fast either way (Overwatch/Lichess observed behaviour).
- Explainability: the UI shows "Rank (visible)" separate from "Matchmaking confidence"; before decay starts it shows "X days of grace left".
## Simulation (arithmetic on the policy, not player behaviour; script ../archive/decay_sim.py, output ../archive/decay_sim_output.txt)
Start 1500 unless noted: 14d absence -> 1500, 28d -> 1500, 60d -> 1410 (-90), 180d -> 1380 (cap -120), start 1200 and 180d -> 1100 (floor). Plays every 20d or every 40d vs similar rival -> 1500, no decay. Plays every 20d only vs a 1100 rival: rule ON the displayed rating drifts to 1235 (the farm stops holding the rank), rule OFF it stays 1500. v1 (28d grace, 8/day, cap 150) bled a player who plays every 40d down to the floor while still playing, so it was rejected.
Not simulated: wins and losses, population effects, whether 42 days fits real play patterns, pile-up at the floor (Blizzard's reported side effect). The numbers need playtest data to tune.

## Corrections after review (14:15), supersede the v2 text above where they differ
- No "counted match by rival gap" rule. Any completed valid ranked match restarts the absence clock. A rival outside the usual range because of a small population is a legitimate match. Rematch farming and colluding accounts are a separate rule, to be designed, not decided by penalizing weak rivals.
- The floor (1100, experimental, not announced to users) only limits decay: it never raises anyone who is below it. It is not yet reconciled with any initial rating or general floor, because no per-user rating exists in the code today (only the legacy rankings table and league points; not studied further).
- Uncertainty is no longer the invented 50->350 over 100 days curve. It uses the published Glicko-2 time update for idle rating periods (phi' = sqrt(phi^2 + sigma^2) per period, https://www.glicko.net/glicko/glicko2.pdf), capped at the initial deviation. The rating-period length (7 days), volatility (0.06, Glicko-2 default) and the provisional threshold (110, the value Lichess documents for its own system) are explicit config values, not claimed as universal.
- UI: show the visible rating, plus an explained "provisional" state when the deviation is high. No "confidence" label and no common unit for rating and deviation.
- Absence is computed from a UTC timestamp of the last valid match, in whole days, as a pure function of (stored state, now). A clock that goes backwards counts as 0 days. Playing stores the already-shown decay as the new base.
- The simulation script decay_sim.py was based on the rejected counted-match rule and the invented sigma curve; its weak-rival rows no longer apply.

- Glicko-2 PDF re-read from text extraction (pdftotext worked locally, 6 pages): confirmed scale 173.7178, unrated 1500/350, volatility 0.06 default (application-dependent), Step 6 phi*=sqrt(phi^2+sigma^2) and that a non-competing player keeps rating and volatility while RD grows. Not in the PDF: the cap at 350, the 7-day period, the 110 provisional threshold. The PDF advises ~10-15 games per player per period.
