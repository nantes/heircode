# Windows-native packaging proposal, not yet executed

Prepared 25 November 2026, 17:00 CET. This is a proposed local build and test
path for an existing Windows development environment. It has not been sent to
AG or executed on Windows. It is not a claim that the game is ready to play.

## Why this path is distinct

Build the clean source on the Windows machine and assemble the whole package
there. No large executable has to cross the current delivery limits, no hosted
account is required, and nobody has to copy PostgreSQL by hand. Keep any existing
Meow project/save intact. Use a new working directory and fresh game data only.
Do not use a blocked export, private repository credentials, existing save or
real hosted identities. Do not change the ordinary hosted startup gate.

## Official sources checked

- Rust: https://rust-lang.org/tools/install/ . The project pins Rust1.96.1.
  Windows compilation may require Visual Studio C++ build tools. Toolchain or
  system installations are a separate step, not silently approved by this plan.
- Node: https://nodejs.org/en/download . Use an already available supported
  Windows x64 Node version satisfying the package-lock engines, then npm ci.
- PostgreSQL official Windows page: https://www.postgresql.org/download/windows/
  points to EDB's binary archives for application packaging.
- EDB index: https://www.enterprisedb.com/download-postgresql-binaries . Its18.7
  Windows x64 link resolved through
  https://sbp.enterprisedb.com/getfile.jsp?fileid=1260725 to
  https://get.enterprisedb.com/postgresql/postgresql-18.7-2-windows-x64-binaries.zip
  (200,389514869bytes). Official checksum response:
  https://get.enterprisedb.com/postgresql/postgresql-18.7-2-windows-x64-binaries.zip.sha256
  SHA25674f3740a2e7844118857f297c2067d226f8f2b0652de96022ce54bb27cd60a79.
- PostgreSQL license: https://www.postgresql.org/about/licence/ . Preserve all
  archive notices and supplied third-party notices when assembling the folder.
- Microsoft runtime terms and deployment:
  https://learn.microsoft.com/en-us/cpp/windows/redistributing-visual-cpp-files?view=msvc-170 .
  Do not silently install a redistributable or collect DLLs from unofficial sites.

EDB18.7 is a NEW runtime relative to the locally packaged beta19 runtime. It
must be treated as a compatibility candidate, not a verified substitution or
an upgrade path for prior saves. The archive was not downloaded or run here;
only the official destination, metadata and checksum were verified.

## Build on an already prepared Windows x64 development machine

1. Verify the source archive hash. Expand into a new normal folder. Reject any
   .env, datos/, keys, tokens or external symlinks. Keep old game folders closed.
2. Record rustc --version, cargo --version, node --version and npm --version.
   Stop if prerequisites are missing; report them instead of installing silently.
3. From client/: npm ci; npx tsc; set VITE_MEOW_PREVIEW=1 for the process and
   run npx vite build. In PowerShell use $env:VITE_MEOW_PREVIEW='1', not the
   POSIX-shell prefix in npm run build:portable. Clear it afterward.
4. From server/: cargo build --locked --release --features portable-lab.
   Build for native Windows x64. Never enable local-hosted alongside portable-lab.
5. Download the exact official EDB18.7 ZIP into a temporary build directory;
   compare Get-FileHash -Algorithm SHA256 to the pinned checksum above before
   extracting. Failure stops packaging. Do not execute an installer.
6. Discover the extracted folder containing bin/postgres.exe, bin/initdb.exe
   and bin/pg_ctl.exe. The packaging routine must copy that WHOLE runtime tree
   into a new output/postgres/, preserving bin/lib/share and all notices. This
   is work for the packaging routine, not an instruction for Ivan to mount PG.
7. Copy the new server.exe as output/Meow.exe, the supplied THIRD-PARTY tree,
   current README/Spanish guide and license/provenance files. Record the new
   runtime and compiler versions honestly. No datos/, .env, keys or logs in ZIP.
8. Generate SHA256 per file and ZIP the complete folder. Never overwrite the
   source, an old package or a save. Inspect ZIP contents and test extraction.

These are reproducible steps with pinned source/dependency locks and a pinned
PG checksum, not a bit-identical binary guarantee or an executed PowerShell
script. Compiler/environment and archive layout still need Windows verification.

## Windows validation that only the Windows runner can provide

- Start the exact assembled package from an extracted folder without developer
  tools on PATH. No administrator mode, security bypass or installer.
- Verify runtime preflight, first database creation, browser opening and new
  roster. If a dependency is missing, report its exact error and stop safely.
- With 1 to3 available adults, inspect genes/equipment, select equipped skills,
  change formation/order, save/reopen and play versus AI. Check allied effects,
  a real permanent casualty, result/day, survivors and next fixture.
- Close via Guardar y salir. Verify Meow and its PostgreSQL process stop; reopen
  and confirm durable progress. Closing a tab alone is not shutdown.
- In isolated fresh data only, check abrupt-stop recovery at last confirmed
  checkpoint. Never delete locks or data to force success.
- Inspect actual screenshots at390px and desktop. Preserve error logs separately
  from the distribution. Report exact executable/runtime hashes and what failed.

## Evidence already available, not Windows validation

The current source compiled native Linux and Windows GNU release. Real Linux
PostgreSQL/browser cycle:3selected adults,208legal movement/skill/actions through
tick51, permanent casualty, roster day advancement, survivor selection, next
fixture and abrupt-stop checkpoint recovery. Actual combat/result/roster pixels
were inspected. No new breeding coverage, complete cooperation regression,
balance validation or human fun claim. The existing full ZIP is49,636,093bytes,
SHA2565642387406413e6d2d453f38a5ac3b47399e8f8fc21625f26dc2a856745d9316,
but remains undelivered due to distribution limits and unexecuted on Windows.
