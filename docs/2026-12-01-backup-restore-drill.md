# Backup and restore drill (local, isolated, Postgres 17)

Result: PASSED locally on 2026-12-01. Not run against Supabase or Render.

Tools: official PGDG packages postgresql-17 and postgresql-client-17 (17.12), unpacked with `dpkg -x` into a private directory (no install, no cost).
The system pg_dump is 14 and refuses a newer server; the dump client must be the same major version or newer than the server.
Note: the extracted `psql` fails against the system libpq 14 (undefined symbol PQchangePassword). `pg_dump` and `pg_restore` work.

Procedure used:
1. Source cluster PG17 (port 55450). Server migrations ran on it from empty (idempotent, passed on PG17). Data: 31 rating rows, one season closed, 1 account with session and consumed exchange, 3 players, 9 units, 11 class chips.
2. `pg_dump -h HOST -p PORT -U postgres --format=custom --no-owner --no-privileges --file=meow-backup.dump DB` (58 KB).
3. Stop the service first (so no writer holds `meow_writer_leases`). Create an empty database on the target cluster.
4. `pg_restore --clean --if-exists --no-owner --dbname=TARGET meow-backup.dump` (exit 0).
5. Compared row counts of 11 key tables and an md5 over (user_id, visible, band, season_matches, rd) of all ratings: identical.
6. Started the normal server binary on the restored database: migrations idempotent, `/session/exchange` with a new credential for the restored account works, `/me/rating` shows the same values as before the dump (A, 1560, decay 90, last season 0), `/me/roster` returns the restored chips, and `--private-close-season 0` answers AlreadyClosed.

Not covered: real Supabase/Render hosts (TLS, `sslmode=require`, connection limits, pooler), a dump taken while matches are active (stop the service first), and restoring with lease rows from a live instance (runbook section 6: expire stale leases only with zero instances running).
