> Historical doc (Nov 25, pre-launch). The pilot is now live on Render — see README.

# Private Web Pilot Runbook

Status: **NOT DEPLOYED / NOT READY FOR REAL USERS**.  
Date: 2026-11-25  
This runbook documents the verified local architecture, configuration templates, and remaining operational gates required before any external private pilot is authorized.

---

## 1. Entry Points & Compilation Modes

1. **Client build (hosted web bundle)**:
   - Command (`work/client`):
     - POSIX: `VITE_MEOW_HOSTED=1 npm run build`
     - PowerShell: `$env:VITE_MEOW_HOSTED='1'; npx tsc; npx vite build`
   - Outputs `work/client/dist/index.html` and `work/client/dist/assets/*`.
   - Do **not** build with `VITE_MEOW_PREVIEW=1` for hosted use.

2. **Server binary**:
   - **Ordinary local-hosted binary** (`cargo build --locked --features local-hosted`):
     - Starts cleanly with `MEOW_LOCAL_HOSTED=1`, `MEOW_LAB=1`, `MEOW_LAB_EQUIPMENT=1`, loopback `MEOW_BIND_ADDR`, and explicit `DATABASE_URL`.
     - Uses `SessionRegistry::locked(...)` -> every authenticated route (`/me`, `/me/roster`, `/me/match`, `/me/equipment`, `/me/club/action`, `/me/lineup`, `/me/encounters/practice`, `/ws`) returns `401 Unauthorized` unless an explicit verifier & invitation gate are wired at startup.
   - **Isolated local development runner** (`cargo build --locked --features dev-hosted-runner`):
     - Requires BOTH `--dev-synthetic-hosted` CLI flag AND `MEOW_DEV_SYNTHETIC_HOSTED=1`.
     - Refuses to start unless `MEOW_BIND_ADDR` is loopback (`127.0.0.1`/`[::1]`), `DATABASE_URL` targets `127.0.0.1` or `localhost`, and `MEOW_DEV_ORIGIN` starts with `https://localhost` or `https://127.0.0.1`.
     - **Do NOT use `dev-hosted-runner` for an internet-facing pilot.**
   - **UNIMPLEMENTED PRODUCTION STARTUP GATE**: A dedicated non-dev `pilot-hosted` server entrypoint that binds behind a TLS-terminating platform proxy (reading `PORT`, `MEOW_ORIGIN` HTTPS public URL, TLS-enforced remote `DATABASE_URL`, and `PgSessionVerifier` + `private_access` without loopback `MEOW_LOCAL_HOSTED` restrictions) is **intentionally not implemented yet** and requires an explicit pilot authorization decision first.

---

## 2. Origin, HTTPS/WSS, and Bind/Port Configuration

- **Single shared HTTPS origin**: HTTP routes (`/`, `/me*`, `/session/exchange`) and WebSocket `/ws` share the exact same origin and port (`https://<host>` and `wss://<host>/ws`).
- **Reverse-proxy TLS requirement**:
  - Cookies issued by `/session/exchange` carry `HttpOnly; Secure; SameSite=Strict; Path=/; Max-Age=3600`.
  - Both `/session/exchange` and `require_session` enforce exact single `Origin` header match against the configured `https://...` origin (`403 Forbidden` on mismatch or duplicate `Origin` headers).
  - Browsers will reject `Secure` cookies over plain `http://`; always terminate TLS in front of the Rust HTTP listener (locally via `dev/run-local-hosted-dev.mjs`, remotely via managed platform TLS such as Render).
- **Port & bind rules**:
  - `server/src/web_boundary.rs` restricts `MEOW_BIND_ADDR` in regular builds to loopback IPs (`127.0.0.1:<port>` or `[::1]:<port>`). On managed PaaS where TLS terminates at the edge proxy and routes to `PORT`, an authorized production entrypoint must bind only the internal container/reverse-proxy target and still enforce `Origin` + `Cookie` checks on every authenticated request (network reachability is **never** trusted as authentication).

---

## 3. PostgreSQL Schema, TLS, and Connections

- **Base SQL migrations (apply once per fresh database in order)**:
  1. `server/migrations/20240312_init.sql`
  2. `server/migrations/20240322_rankings.sql`
  3. `server/migrations/20240325_teams_rosters.sql`
  4. `server/lab_schema.sql`
  5. `server/lab_equipment_schema.sql`
- **Hosted & durable tables (idempotently ensured by `HostedService::restore` & verifier migrations)**:
  - `lab_checkpoints`, `meow_clubs`, `meow_writer_leases`, `meow_encounter_requests`, `meow_private_accounts`, `meow_private_sessions`, `meow_private_exchanges`.
- **TLS & connection settings**:
  - `sqlx` uses `tls-rustls`. For any external PostgreSQL (e.g. Supabase), configure `DATABASE_URL` with `sslmode=require` (or `verify-full` with CA).
  - Never share one PostgreSQL database across unrelated environments or pilot cohorts without separate databases/schemas.
  - Keep `postgres://` credentials strictly in environment variables injected at runtime (`.env` excluded from git/archives/logs).

---

## 4. Invitation Issuance, Session Revocation & Logout

- **How access currently works (`private_session_exchange.rs` + `pg_session_verifier.rs`)**:
  - Each participant has one row in `lab_players(id)` and one unique mapping in `meow_private_accounts(account_id, owner_id, disabled)`.
  - One-use invitation grant: 32 random bytes encoded as 64 lowercase hex chars (`invite_secret`). Only `SHA-256(invite_secret_utf8)` is stored in `meow_private_exchanges(digest, account_id, expires_at)`.
  - Browser submits `{ "credential": "<64-hex>" }` via `POST /session/exchange`. Server atomically marks `consumed_at = clock_timestamp()` and inserts `SHA-256(session_token)` into `meow_private_sessions` (1-hour TTL) and returns `Set-Cookie: meow_session=...; Path=/; Max-Age=3600; HttpOnly; Secure; SameSite=Strict`.
- **Revocation / Force-Logout (SQL operational procedure)**:
  - Revoke all sessions for an account immediately (`PgSessionVerifier` watches live sockets every 1s and closes revoked WebSockets):
    ```sql
    UPDATE meow_private_sessions
    SET revoked_at = clock_timestamp()
    WHERE account_id = '<target_account_id>' AND revoked_at IS NULL;
    ```
  - Disable an entire account (blocks new exchanges, invalidates active sessions/sockets within ~1s):
    ```sql
    UPDATE meow_private_accounts
    SET disabled = TRUE
    WHERE account_id = '<target_account_id>';
    ```
  - Cancel unconsumed invitations:
    ```sql
    DELETE FROM meow_private_exchanges
    WHERE account_id = '<target_account_id>' AND consumed_at IS NULL;
    ```
- **UNIMPLEMENTED IN THIS CUT**:
  - Self-service browser "Cerrar sesión" (`POST /session/logout`) button and endpoint.
  - Admin invitation-generation CLI with out-of-band delivery tracking.

---

## 5. Free-Tier Platform Behavior, Sleep/Restart & WebSockets

Reference constraints checked 2026-11-25 (`https://render.com/docs/free`, `https://render.com/docs/websocket`, `https://supabase.com/pricing`):

1. **Render Free web service**:
   - Sleeps after ~15 minutes without inbound traffic; cold wake takes ~1 minute.
   - Local container filesystem is **ephemeral** — never store PostgreSQL data, logs with secrets, or living rosters on container disk.
   - 750 free instance-hours/month shared across workspace.
   - **Render Free PostgreSQL expires after 30 days** — unsuitable as durable roster home.
   - Active WebSocket (`WSS`) connections drop on sleep, deploy, or instance replacement:
     - `HostedService::restore` claims active matches via `meow_writer_leases` (30s lease TTL), runs `lab::recover` for any pending terminal settlements, and restores `lab_checkpoints`.
     - Browser receives clean reload prompt (`"Consultar cuenta y partida de nuevo"`) and never auto-replays unconfirmed mutations.
     - Note: during rapid restart right after abrupt crash, an old un-released lease takes up to ~30 seconds (`expires_at`) to become claimable unless graceful `SIGTERM` shutdown runs `release_owned`.
2. **Supabase Free PostgreSQL**:
   - 500 MB database storage limit.
   - Pauses after 7 days of database inactivity (waking requires manual resume or traffic). Not a 24/7 SLA.

---

## 6. Backup, Restore & Data Reset / Removal

- **Logical backup before changes or shutdown**:
  ```sh
  pg_dump --format=custom --no-owner --no-privileges --file=meow-backup-$(date +%F).dump "$DATABASE_URL"
  ```
- **Restore**:
  1. Stop the web service first so no writer holds `meow_writer_leases` or writes stale checkpoints.
  2. Restore into a clean target database: `pg_restore --clean --if-exists --dbname="$TARGET_DATABASE_URL" meow-backup-YYYY-MM-DD.dump`.
  3. If migrating hosts abruptly, clear expired/stale writer leases only while zero old instances are running (`UPDATE meow_writer_leases SET expires_at = clock_timestamp()`), then start the service so `lab::recover` + `HostedService::restore` validate checkpoints before serving traffic.
- **Full pilot reset / participant removal**:
  - To retire a pilot database cleanly without affecting other data, export any final audit rows if desired, stop the application, delete/revoke `meow_private_*` rows, and drop/destroy the isolated database or schema.
  - Never delete only `lab_unit_locks` or reset HP in SQL manually to "unstick" a live match — let `lab::finalize` / `lab::recover` settle or mark outcomes consistently.

---

## 7. Pre-Pilot Authorization Checklist (Required Before Any Live Provisioning)

- [ ] Confirm existing provider accounts/projects and explicit operator authorization (Render/Supabase or alternative).
- [ ] Confirm region, data retention policy, and no-spend billing caps/alerts.
- [ ] Define named participant roster (`account_id` <-> `owner_id` bindings) and starting roster seed script.
- [ ] Implement audited `POST /session/logout` + authorized production entrypoint (`PORT`, public `https://` Origin check, TLS-required DB URL).
- [ ] Establish secure out-of-band single-use invitation delivery (never URL query params, logs, or screenshots).
- [ ] Verify backup/restore drill against the target PostgreSQL instance before inviting real users.
