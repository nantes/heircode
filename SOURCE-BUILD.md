# Source handoff,25November2026 17:00CET

This archive is source and notices, NOT a playable Windows package. README.md
and LEEME-PRIMERO.txt describe the corresponding undelivered complete binary
candidate. No PostgreSQL binary, node_modules, target, dist, save or secret is
included. The full binary ZIP remains preserved separately with recorded hash.

Build client with npm ci in client/, then the portable environment:
POSIX: VITE_MEOW_PREVIEW=1 npm run build
PowerShell: $env:VITE_MEOW_PREVIEW='1'; npx tsc; npx vite build
Build server: cargo build --locked --release --features portable-lab
The client dist must exist before server compilation; Rust build.rs embeds it.
The project pins Rust1.96.1. Native Windows needs its toolchain/prerequisites.
Output Meow.exe requires the complete postgres/ runtime tree beside it.

Do not install tools or widen access silently. For a Windows-native full-package
proposal and verification gates read docs/2026-11-25-windows-native-packaging-proposal.md.
That proposal has not been sent to AG or run on Windows. Official-runtime18.7
compatibility is not established. Normal hosted startup remains locked and no
real-user grants or provider accounts are activated by this archive.

Checks performed: current client build, native portable build and Windows GNU
release build; real native PostgreSQL/browser club cycle3adults/208actions/tick51,
casualty/result/day/survivors/next fixture/recovery. No all-skills regression,
new breeding test, Windows execution, save migration, balance or human fun claim.

Update17:12: includes durable club comparison and hosted allied-area info/tests. Current client must be built as portable before portable server; dist is intentionally not included. Validation harnesses reference this development environment and are evidence/reproduction guidance, not standalone Windows tests. Old binary ZIP remains1652 and unexecutedWindows; no new binary package attempted.
