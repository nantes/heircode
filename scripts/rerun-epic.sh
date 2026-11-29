#!/usr/bin/env bash
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
SERVER_DIR="$REPO_ROOT/server"

cd "$REPO_ROOT"
BASE_HASH="$(git rev-parse baseline-practice-1425)"
if [[ "$BASE_HASH" != "54aa31753033f7651756a41b17537c9dc98dd064" ]]; then
  echo "baseline-practice-1425 moved! Got $BASE_HASH" >&2
  exit 1
fi
echo "baseline-practice-1425 = $BASE_HASH OK"

cd "$SERVER_DIR"
cargo test --release --features private-hosted
cargo test --features private-hosted lifecycle_model -- --nocapture
cargo test --features private-hosted disconnect_policy -- --nocapture

PG_DATA="$(mktemp -d "${TMPDIR:-/tmp}/meow-epic-pgdata.XXXXXX")"
PG_LOG="$(mktemp "${TMPDIR:-/tmp}/meow-epic-pg.XXXXXX.log")"
PORT="${MEOW_EPIC_PG_PORT:-55438}"

cleanup() {
  if [[ -f "$PG_DATA/postmaster.pid" ]]; then
    pg_ctl -D "$PG_DATA" -m immediate -w stop >/dev/null 2>&1 || true
  fi
  rm -rf "$PG_DATA" "$PG_LOG"
}
trap cleanup EXIT

initdb -D "$PG_DATA" -U postgres -A trust --encoding=UTF8 --locale=C >/dev/null
pg_ctl -D "$PG_DATA" -l "$PG_LOG" -o "-p $PORT -k ${TMPDIR:-/tmp}" -w start >/dev/null

ADMIN_URL="postgres://postgres@127.0.0.1:${PORT}/postgres"
TPL_URL="postgres://postgres@127.0.0.1:${PORT}/meow_base_tpl"
export MEOW_FAULT_SEED="${MEOW_FAULT_SEED:-42}"

psql "$ADMIN_URL" -c "CREATE DATABASE meow_w2_compat;" >/dev/null
psql "$ADMIN_URL" -c "CREATE DATABASE meow_base_tpl;" >/dev/null

for sql_file in \
  migrations/20240312_init.sql \
  migrations/20240322_rankings.sql \
  migrations/20240325_teams_rosters.sql \
  lab_schema.sql \
  lab_equipment_schema.sql \
  lab_equipment_fixture.sql; do
  psql "$TPL_URL" -v ON_ERROR_STOP=0 -f "$SERVER_DIR/$sql_file" >/dev/null
  psql "$ADMIN_URL" -v ON_ERROR_STOP=0 -f "$SERVER_DIR/$sql_file" >/dev/null
done
psql "$TPL_URL" -c "CREATE TABLE IF NOT EXISTS lab_checkpoints(match_id TEXT PRIMARY KEY REFERENCES lab_matches(id), payload JSONB NOT NULL);" >/dev/null
psql "$ADMIN_URL" -c "CREATE TABLE IF NOT EXISTS lab_checkpoints(match_id TEXT PRIMARY KEY REFERENCES lab_matches(id), payload JSONB NOT NULL);" >/dev/null

DATABASE_URL="postgres://postgres@127.0.0.1:${PORT}/meow_w2_compat" \
  cargo test --features private-hosted lifecycle_fault_tests::w2_pg_finalize_without_free_practice_column_and_inspect_last_equipment -- --ignored --exact --nocapture

DATABASE_URL="$ADMIN_URL" \
  cargo test --features private-hosted lifecycle_fault_tests::w2_pg_ -- --ignored --skip w2_pg_finalize_without_free_practice_column_and_inspect_last_equipment --test-threads=1 --nocapture

idx=0
for t in \
  experimental_match_lease::tests::own_writer_registry_routing \
  experimental_match_lease::tests::own_lease_fencing_api \
  experimental_match_lease::tests::route_does_not_wait_for_held_lease_lock \
  existing_match_admission::tests::own_existing_match_admission \
  own_guard_regressions::own_checkpoint_restores_recorded_skill_events \
  own_guard_regressions::own_database_checkpoint_guards \
  hosted_encounter::tests::orphaned_active_match_is_adopted_after_previous_owner_stops \
  hosted_encounter::tests::atomic_creation_concurrency_crash_idempotency_and_exhaustion \
  hosted_encounter::tests::free_practice_changes_no_persistent_state_but_normal_loss_does \
  match_checkpoint::checkpoint_fault_injection_tests::lock_held_past_deadline_is_not_committed_and_recovers; do
  idx=$((idx + 1))
  db_name="meow_base_${idx}"
  psql "$ADMIN_URL" -c "CREATE DATABASE $db_name TEMPLATE meow_base_tpl;" >/dev/null
  echo "Running baseline PG test [$idx/10]: $t"
  DATABASE_URL="postgres://postgres@127.0.0.1:${PORT}/${db_name}" \
    cargo test --features private-hosted "$t" -- --ignored --exact --nocapture
done

echo "=== EPIC RERUN SUCCEEDED ==="
