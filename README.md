# HEIRCODE

A private online PvP breeding game directed by Ivan Cetta and built with an
AI-assisted workflow. Previously known by the working title "Meow"
(Proyecto Poligono).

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

## Build and test

- Client: `cd client && npm ci && npx vitest run && npx vite build`
  (357 tests green at the time of this snapshot).
- Server: `cd server && cargo test --features private-hosted`
  (some integration tests are `--ignored` and need a local PostgreSQL
  `DATABASE_URL`; see `docs/`).

## License

MIT, copyright (c) 2026 Ivan Cetta. See `LICENSE`.
