$ErrorActionPreference = 'Stop'

$repoRoot = Split-Path -Parent $PSScriptRoot
$serverDir = Join-Path $repoRoot 'server'

$pgBin = if ($env:PG_BIN) {
    $env:PG_BIN
} elseif (Test-Path 'c:\src\meow-ag\.pg-runtime\pgsql\bin\initdb.exe') {
    'c:\src\meow-ag\.pg-runtime\pgsql\bin'
} else {
    $cmd = Get-Command initdb.exe -ErrorAction SilentlyContinue
    if (-not $cmd) { throw "PostgreSQL binaries (initdb.exe, pg_ctl.exe, psql.exe) not found. Set PG_BIN or add to PATH." }
    Split-Path -Parent $cmd.Source
}

Write-Host "=== Step 1: Verify baseline tag immutability ==="
Push-Location $repoRoot
$baseHash = (git rev-parse baseline-practice-1425).Trim()
if ($baseHash -ne '54aa31753033f7651756a41b17537c9dc98dd064') {
    throw "baseline-practice-1425 moved! Expected 54aa31753033f7651756a41b17537c9dc98dd064, got $baseHash"
}
Write-Host "baseline-practice-1425 = $baseHash OK"
Pop-Location

Write-Host "=== Step 2: Run full non-PG release suite (includes W1 model, non-PG W2, W5 FSM) ==="
Push-Location $serverDir
cmd /c "cargo test --release --features private-hosted 2>&1"
if ($LASTEXITCODE -ne 0) { throw "Release test suite failed with exit code $LASTEXITCODE" }

Write-Host "=== Step 3: Run W1 executable model & 8-mutant explorer (verbose) ==="
cmd /c "cargo test --features private-hosted lifecycle_model -- --nocapture 2>&1"
if ($LASTEXITCODE -ne 0) { throw "W1 lifecycle_model failed with exit code $LASTEXITCODE" }

Write-Host "=== Step 4: Run W5 disconnect-surrender FSM unit tests ==="
cmd /c "cargo test --features private-hosted disconnect_policy -- --nocapture 2>&1"
if ($LASTEXITCODE -ne 0) { throw "W5 disconnect_policy failed with exit code $LASTEXITCODE" }
Pop-Location

Write-Host "=== Step 5: Ephemeral PostgreSQL 18.7 for W2 + baseline lifecycle PG tests ==="
$pgData = Join-Path $env:TEMP "meow-epic-pgdata-$PID"
$pgLog  = Join-Path $env:TEMP "meow-epic-pg-$PID.log"
$port   = if ($env:MEOW_EPIC_PG_PORT) { [int]$env:MEOW_EPIC_PG_PORT } else { 55438 }

if (Test-Path $pgData) { Remove-Item -Recurse -Force $pgData }
if (Test-Path $pgLog)  { Remove-Item -Force $pgLog }

try {
    & (Join-Path $pgBin 'initdb.exe') -D $pgData -U postgres -A trust --encoding=UTF8 --locale=C | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "initdb failed" }

    $pgCtl = Join-Path $pgBin 'pg_ctl.exe'
    & $pgCtl -D $pgData -l $pgLog -o "-p $port -k $env:TEMP" -w start
    if ($LASTEXITCODE -ne 0) { throw "pg_ctl start failed" }

    $psql = Join-Path $pgBin 'psql.exe'
    $adminUrl = "postgres://postgres@127.0.0.1:${port}/postgres"
    $env:MEOW_FAULT_SEED = if ($env:MEOW_FAULT_SEED) { $env:MEOW_FAULT_SEED } else { '42' }

    # Create clean empty DB for W2 test 10 (pre-migration compat) and seeded template DB for isolated baseline PG tests
    & $psql $adminUrl -c "CREATE DATABASE meow_w2_compat;" | Out-Null
    & $psql $adminUrl -c "CREATE DATABASE meow_base_tpl;" | Out-Null
    $tplUrl = "postgres://postgres@127.0.0.1:${port}/meow_base_tpl"

    foreach ($sqlFile in @(
        'migrations\20240312_init.sql',
        'migrations\20240322_rankings.sql',
        'migrations\20240325_teams_rosters.sql',
        'lab_schema.sql',
        'lab_equipment_schema.sql',
        'lab_equipment_fixture.sql'
    )) {
        & $psql $tplUrl -v ON_ERROR_STOP=0 -f (Join-Path $serverDir $sqlFile) | Out-Null
        & $psql $adminUrl -v ON_ERROR_STOP=0 -f (Join-Path $serverDir $sqlFile) | Out-Null
    }
    & $psql $tplUrl -c "CREATE TABLE IF NOT EXISTS lab_checkpoints(match_id TEXT PRIMARY KEY REFERENCES lab_matches(id), payload JSONB NOT NULL);" | Out-Null
    & $psql $adminUrl -c "CREATE TABLE IF NOT EXISTS lab_checkpoints(match_id TEXT PRIMARY KEY REFERENCES lab_matches(id), payload JSONB NOT NULL);" | Out-Null

    Push-Location $serverDir

    Write-Host "--- W2 PG Test 10 on fresh schema without free_practice column (seed=$($env:MEOW_FAULT_SEED)) ---"
    $env:DATABASE_URL = "postgres://postgres@127.0.0.1:${port}/meow_w2_compat"
    cmd /c "cargo test --features private-hosted lifecycle_fault_tests::w2_pg_finalize_without_free_practice_column_and_inspect_last_equipment -- --ignored --exact --nocapture 2>&1"
    if ($LASTEXITCODE -ne 0) { throw "W2 PG compat test failed with exit code $LASTEXITCODE" }

    $env:DATABASE_URL = $adminUrl
    Write-Host "--- W2 PG Fault-Injection & Replay Suite (remaining 9 tests, seed=$($env:MEOW_FAULT_SEED)) ---"
    cmd /c "cargo test --features private-hosted lifecycle_fault_tests::w2_pg_ -- --ignored --skip w2_pg_finalize_without_free_practice_column_and_inspect_last_equipment --test-threads=1 --nocapture 2>&1"
    if ($LASTEXITCODE -ne 0) { throw "W2 PG suite failed with exit code $LASTEXITCODE" }

    Write-Host "--- Baseline PG Lifecycle & Fault-Injection Tests (10 isolated-DB tests) ---"
    $baselinePgTests = @(
        'experimental_match_lease::tests::own_writer_registry_routing',
        'experimental_match_lease::tests::own_lease_fencing_api',
        'experimental_match_lease::tests::route_does_not_wait_for_held_lease_lock',
        'existing_match_admission::tests::own_existing_match_admission',
        'own_guard_regressions::own_checkpoint_restores_recorded_skill_events',
        'own_guard_regressions::own_database_checkpoint_guards',
        'hosted_encounter::tests::orphaned_active_match_is_adopted_after_previous_owner_stops',
        'hosted_encounter::tests::atomic_creation_concurrency_crash_idempotency_and_exhaustion',
        'hosted_encounter::tests::free_practice_changes_no_persistent_state_but_normal_loss_does',
        'match_checkpoint::checkpoint_fault_injection_tests::lock_held_past_deadline_is_not_committed_and_recovers'
    )
    $idx = 0
    foreach ($t in $baselinePgTests) {
        $idx++
        $dbName = "meow_base_$idx"
        & $psql $adminUrl -c "CREATE DATABASE $dbName TEMPLATE meow_base_tpl;" | Out-Null
        if ($LASTEXITCODE -ne 0) { throw "Failed creating isolated DB $dbName" }
        $env:DATABASE_URL = "postgres://postgres@127.0.0.1:${port}/$dbName"
        Write-Host "Running baseline PG test [$idx/$($baselinePgTests.Count)]: $t"
        cmd /c "cargo test --features private-hosted $t -- --ignored --exact --nocapture 2>&1"
        if ($LASTEXITCODE -ne 0) { throw "Baseline PG test failed: $t" }
    }

    Pop-Location
    Write-Host ""
    Write-Host "=== EPIC RERUN SUCCEEDED (release suite + W1 + W5 + 10 W2 PG + 10 baseline PG) ==="
}
finally {
    if ((Get-Location).Path -eq $serverDir) { Pop-Location }
    $pgCtl = Join-Path $pgBin 'pg_ctl.exe'
    if (Test-Path $pgData) {
        cmd /c "`"$pgCtl`" -D `"$pgData`" -m immediate -w stop >nul 2>&1"
        Remove-Item -Recurse -Force $pgData -ErrorAction SilentlyContinue
    }
    if (Test-Path $pgLog) { Remove-Item -Force $pgLog -ErrorAction SilentlyContinue }
}
