# Meow local practice, Windows x64 candidate

Private build: 25 November 2026, 16:52 CET.

This is a standalone local AI practice candidate, not hosted PvP. It includes
Meow.exe, the compiled browser client and a complete PostgreSQL runtime.
No development tools, real account, invitation, hosting or internet login are
needed to play. A web browser and the required Windows runtime are prerequisites.

## Start with a new save

1. Keep any older Meow folder and save untouched. Fully close the older copy.
2. Extract this entire ZIP into a NEW writable normal folder. Do not run inside
   the ZIP, overwrite an old folder, or copy old datos/ into this build.
3. Open Meow.exe without administrator rights. It starts a loopback-only server
   and database and opens the local game in your browser. No service is installed.
4. If a browser does not open, use the local URL printed in the console.

The game creates datos/ beside the executable. Do not delete it, its locks or
PostgreSQL logs to fix a failure. Close through Guardar y salir de Meow. During
combat this surrenders the match, commits its result and advances the roster day.
Closing only the browser tab does not stop the application. An abrupt stop can
resume the last durable step, not unconfirmed actions. Old-save migration is
not validated. Never move or back up a live database as if it were a plain file.

## What to try

Keep the living roster, inspect genes and equipment, choose 1 to 3 available
adults, arrange their formation and save the lineup. Play league or friendly AI
matches with equipped skills and allied effects. Return to the roster to see
survivors, permanent casualties, aging and the next fixture. Breeding and
formation remain available. Experiment with combinations; no solved build is
prescribed. The interface is Spanish. This is a prototype, not balance or human
fun validation.

## Windows status and prerequisites

The exact executable was cross-compiled, NOT executed on a real Windows PC.
Its Windows startup, browser launch, security prompts and shutdown remain
unverified. PostgreSQL imports VCRUNTIME140.dll, VCRUNTIME140_1.dll and MSVCP140.dll
from the system. The app checks those dependencies before opening the database.
No Microsoft DLLs or redistributable installer are bundled or silently installed.
Do not disable security software or download individual DLLs from random sites.
If startup fails, keep the error and files for diagnosis. This is not yet a
verified zero-prerequisite Windows release.

The bundled PostgreSQL package is @embedded-postgres/windows-x64
19.0.0-beta.20, retained from the audited candidate. It is a local prototype
runtime, not a production database version recommendation. Licenses and prior
provenance are under THIRD-PARTY/POSTGRES-RUNTIME/.

## Evidence for this cut

On native Linux with real PostgreSQL and a real browser: a selected three-unit
team played 208 legal actions through tick 51 using movement and equipped skills;
a permanent casualty persisted, the result advanced the roster day, survivors
were retained, the next fixture started and an abrupt restart resumed the same
confirmed checkpoint. Mobile combat/result and desktop roster pixels were
inspected. These checks do not establish Windows compatibility, new breeding
coverage or a full cooperation regression suite.

INTEGRIDAD.txt contains SHA-256 hashes. Keep the whole folder together.
See THIRD-PARTY-NOTICES.txt for software notices and design inspirations.

## Test-only cargo feature: `season-test-clock`

`season-test-clock` (server crate) lets the season-close loop in `private_hosted_runner.rs` run on a shifted clock and a short tick,
so season closes can be tested without waiting weeks. It reads `MEOW_TEST_CLOCK_OFFSET_SECS` (added to the current UTC time) and
`MEOW_TEST_TICK_SECS` (loop interval, default 3600).

**WARNING: never enable this feature in the default build or in any deployable/released build.** Build it only into a separate
test binary, for example `cargo build --features private-hosted,season-test-clock`, copy the binary elsewhere, then rebuild the normal
one with `cargo build --features private-hosted`. Without the feature the loop uses the real clock and a 3600 s tick.
Test scripts: `timer.mjs`, `timer2.mjs`, `seasons-matrix.mjs` (harness, outside the repo).
