# HEIRCODE

A private online PvP breeding game. Raise synthetics, mix their traits and
take your team through permadeath leagues and seasonal championships.

## What it is

Players breed units with stats and heritable mutations, equip them with class
chips, and fight other players online through a ranked queue. A unit that
falls in battle dies permanently and its chip is destroyed; breeding requires
two living, adult, recovered parents. There is one general Glicko-2 rating per
player with A/B bands: everyone starts in B, and bands change only at 8-week
season closes (top shares of eligible players, with a rating floor and a soft
reset). Inactive ratings decay as a visible projection with a grace period and
a floor. Bots exist only as consequence-free practice.

## Stack

- Authoritative Rust server (axum, tokio, sqlx) over PostgreSQL.
- TypeScript web client (Vite, Phaser for combat), served by the server.

## Status

Private pilot, not published. The hosted pilot runs on free infrastructure
(Render + Supabase) with synthetic data only.

## Known issues

- The mobile layout works but is not finished: arena labels and controls are still small at phone scale.
- The general ranking screen ships disabled behind an experimental flag and stays empty until the first rated matches settle.
- Legacy local leagues and cups against bots coexist with ranked PvP; they are relabelled, not yet merged or removed.
- Per-unit combat stats (damage dealt/taken, kills, ticks alive) are not recorded yet, which limits balance analysis.
- Backup and restore has been drilled locally only; no production restore drill yet.
- Disconnect windows, restore grace and the 24 h annulment notice are provisional values pending real play.

## Roadmap

- First live season close: band A/B promotion and demotion after the first 8-week season with real players.
- Seasonal championships for the top band.
- Player marketplace for units and tokens (designed; hooks in place, build deferred).
- New-player onboarding: single-entry intro from account creation to first lineup.
- Finish the mobile experience.
- Open the game beyond the private pilot.

## Build and test

- Client: `cd client && npm ci && npx vitest run && npx vite build`
  (357 tests green at the time of this snapshot).
- Server: `cd server && cargo test --features private-hosted`
  (some integration tests are `--ignored` and need a local PostgreSQL
  `DATABASE_URL`; see `docs/`).

## License

MIT, copyright (c) 2026 Ivan Cetta. See `LICENSE`.
