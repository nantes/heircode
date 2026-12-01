# Match writer ownership, local prototype

25 November 2026. Not integrated into the game.

## Evidence so far

1. Actual checkpoint row lock plus tick comparison permits one of two different same-tick successors. This is conflict protection, not writer ownership.
2. Separate PostgreSQL lease prototype, new disposable tables, two independent connections:
   - concurrent acquire returns one owner;
   - non-owner writes reject;
   - expired owner cannot write;
   - takeover increments a monotonic token;
   - previous owner and previous renewal are rejected after takeover;
   - current owner write succeeds.

The test expires the lease by explicit fixture SQL, not by assuming a short wall-clock sleep. It protects a fixture snapshot in the same transaction as SELECT FOR UPDATE on the lease row. It has no game-state, settlement, broadcast or restore integration yet.

3. Experimental Rust API in a separate source copy also passed one NEW PostgreSQL test: concurrent acquire, successful live renewal, expired renewal refusal, takeover token increment, stale-owner guard rejection and current-owner guard acceptance. It remains test-only and is not loaded by the game executable. The API returns a guard inside the caller transaction; it does not itself commit game data.

## Intended integration contract

The game must not interpret a local in-memory mutex or successful last write as ownership. Each application instance gets its own unpredictable instance identifier and stores the acquired fencing token per match. PostgreSQL time decides lease validity. Renewal compares owner plus token and refuses expired leases, so an old owner cannot renew after takeover.

A protected mutation transaction locks the lease row, verifies owner/token/non-expiry, then performs the checkpoint write and terminal enqueue in that same transaction. A lease held only during an earlier check leaves a race. Lease checks outside the final transaction do not fence a paused process.

No broadcast or ranking/settlement side effect is allowed before the protected checkpoint succeeds. On failed ownership check, revert local speculative state and stop that instance from serving the match. Requery must not fabricate a terminal result or silently create another match.

Restore requires a distinction between reading a match snapshot and serving it as current writer. An instance may read a snapshot without owning it, but must acquire ownership before accepting mutations. Whether to route clients to the writer, return a retry response or use shared read-only views is a later serving decision, not solved by the lease table.

## Next tests before game integration

- Rust acquire/renew/commit APIs, with a new isolated PostgreSQL test.
- Two AppState instances restore the same match; exactly one accepts writes.
- Owner death, controlled expiry, takeover, then old-process resume cannot commit.
- Commit that began while live and then crosses expiration: row lock makes takeover wait until the transaction ends. Define this linearization point, do not advertise zero-overlap wall-clock ownership.
- Terminal settlement and release: committed result remains readable, expired owner cannot enqueue a different result, recovery can finish settlement safely.
- Crash after commit but before broadcast still recovers the confirmed state, no mutation replay.

No public endpoint or account provider is required for these tests. No production database should be used.

## Continuation checkpoint, 15:32 CET

- Current game source: /downloads/meow-integration. Lease API is NOT copied there.
- Experimental Rust API: /tmp/meow-own-fixes/server/src/experimental_match_lease.rs, declared cfg(test) at the end of that copy's main.rs. The source copy also has a browser fixture include; keep it out of the game tree.
- Database harness: /downloads/meow-own-db-guards.mjs --test=own_lease_fencing_api. It builds no code itself; first compile the intended test executable with CARGO_TARGET_DIR=/tmp/meow/server/target and pinned Rust.
- Do not claim the prototype protects real checkpoint writes. Next implementation should pass a lease into CheckpointStore's database transaction, lock/validate it before checkpoint comparison and write, then rollback speculative AppState on ownership error before any broadcast.
- Keep memory fixtures explicit. Do not silently add optional ownership enforcement that can be forgotten in hosted construction. A production writer constructor must require a lease/instance identity, while single-process local fixture constructors may remain separate.
- Do not extend lease by local time. PostgreSQL decides expiry and fencing token monotonically increases on takeover.
- The exact final source package 15:30 predates this prototype and the extended double-writer test. Current development docs/STATUS include the prototype limits. Preserve immutable audit tar and own earlier backups.

## AppState integration experiment, 15:33 CET

The separate copy now has a LeasedDatabase backend constructor requiring a MatchLease. Its checkpoint transaction verifies the token under lease row lock before checkpoint comparison/write. It is cfg(test) only; the normal Database constructor has not been converted to a production leased writer.

A NEW PostgreSQL run restored the same saved match into two real AppState instances. After fixture-controlled expiry/takeover, the old AppState attempted movement: checkpoint refused, local speculative state rolled back to tick 0, failure latch set, only ActionRejected was emitted. The current owner then committed tick 1 and emitted its confirmed snapshot.

A second takeover tested terminal effects: the now-stale instance attempted surrender, emitted only rejection, retained its local match and inserted no pending result. A third AppState with the current token restored tick 1, surrendered and completed normal database settlement. This exercises actual game mutation/checkpoint/broadcast/settlement paths, not only fixture snapshot SQL.

Still incomplete: ownership is mandatory only for the experimental leased constructor. The development executable remains single-process loopback and has no production lease acquire/renew lifecycle, per-match token registry or routing. No claim that arbitrary Database(url) instances are fenced. The next step is a required hosted-writer mode that cannot use the unleased constructor, with safe renewal and failure handling. Existing portable mode must remain explicit and separately tested.

## Registry checkpoint, 15:34 CET

The experimental Rust WriterRegistry now stores per-match claims, renews live tokens, removes claims when renewal loses authority and validates route eligibility against PostgreSQL. NEW database test passes: first instance claims/routes, second cannot; takeover after fixture expiry makes old renewal remove its route, current owner remains eligible. This is route eligibility only, not HTTP redirect/proxy routing.

IMPORTANT UNFINISHED: no mandatory hosted-writer construction yet; normal Database(url) remains a bypass if used as hosted backend. Registry is not attached to AppState serving, automatic renewal task or shutdown. Do not call the requested mandatory lifecycle integrated. Current experimental file is /tmp/meow-own-fixes/server/src/experimental_match_lease.rs. Next change should make a dedicated hosted AppState construction require a registry and remove any unleased checkpoint path from that construction, then wire routing/renewal failure before serving commands. Do not rush by renaming Database or silently claiming all existing local fixtures are production leases.

## Hosted lifecycle integrated experiment, 15:37 CET

The experimental HostedService constructor now builds private AppState with the mandatory HostedDatabase registry backend. It cannot accept an ordinary Database store. Restore claims each match or removes it from local serving state. Auth middleware checks only the authenticated player's active database matches and denies WS upgrade with 503 if this service lacks valid ownership. Unrelated accounts are not blocked by someone else's active encounter. Hosted socket mode rejects all operations except inspection and sequenced turns; legacy enrollment cannot create an unleased match.

NEW PostgreSQL plus real HTTP/WebSocket test passes: first constructor owns the match; second owns none; first admits the player's WS and rejects unsupported enrollment; second rejects that player's upgrade while allowing an unrelated account. The renewal method succeeds live, then after controlled expiry/takeover removes the old match and route. Shutdown aborts renewal, stops writes, removes state and expires only matching owner/token leases; another constructor immediately acquires. No public listener was activated beyond test loopback.

Limit: cfg(test) candidate only, not the ordinary executable. The 10-second automatic task is wired but test invokes the same renewal method directly; no ten-second timer claim. No load balancer/proxy redirect, no login provider, no new-match enrollment lifecycle and no assertion that all ordinary Database construction is leased. The hosted constructor has no fallback; normal local construction is still separate. Existing WebSocket TCP lifetime is not centrally terminated by shutdown, but protected writes are blocked and state removed; graceful connection drain remains open. Candidate source is in /tmp/meow-own-fixes/server/src and exported with logs.

## Timer and socket lifecycle check, 15:39 CET

The candidate's real 10-second renewal task was observed extending PostgreSQL lease expiry after an 11-second wait. An already-upgraded WebSocket was observed ending within two seconds after shutdown. A second live WebSocket ended after the service's database pool was explicitly closed; renewal failure blocked writes and emptied local matches. The same full lifecycle test, including the previously untested shutdown write-block/state-clear reinforcement, passed in 20.18 seconds against a new database.

This simulates loss of the service's DB capability by closing its pool, not killing PostgreSQL, packet loss or a network partition. Renewal operations have a two-second timeout, but no network-blackhole test was run. Socket drain currently aborts reader/writer tasks, causing termination; it does not guarantee a graceful WebSocket close frame or a user-facing reason code. The client treats this as uncertain and requires requery. On any lost match lease the candidate conservatively blocks its whole hosted checkpoint store; per-match availability and recovery remain unfinished.

Experimental source remains separate. No promotion to ordinary executable or hosted service has been made. Test-owned sessions, existing saved matches only, no account provider and no new-match creation. Next review should address release-on-error/startup cleanup, fencing of read broadcasts after takeover and per-match rather than application-wide failure policy before production promotion.

## Actual PostgreSQL shutdown, 15:41 CET

A further isolated run stopped the PostgreSQL process while a hosted client socket was open. The candidate's real renewal loop detected the loss, blocked writes, cleared local matches and terminated the socket within the 15-second test deadline. The fixture independently confirmed its control database connection no longer answered. The full strengthened lifecycle test passed in 35.20 seconds. Socket assertions now require EOF, Close or transport error, not merely any received message. Shutdown lease-release queries have a two-second timeout; candidate Drop blocks writes and aborts the renewal task; broadcast forwarding also stops when the hosted failure latch is set.

Still no network-blackhole or blocked game-checkpoint test. The synchronous checkpoint worker creates its own DB connection and holds application match locks; its unbounded waits need attention before claiming full outage resilience. Startup currently restores before claiming, leaving a stale-read window during concurrent startup/commit; re-reading under claimed authority is required before promotion. These are real promotion blockers, not reasons to repeat client QA. No code promotion performed.

## Startup ordering and checkpoint deadline candidate, 15:44 CET

Candidate now claims writer authority before restoring owned snapshots. Restore skips matches whose live PG authority is not held, preventing the prior read-before-claim window. Startup claim/restore has a two-second budget and attempts token-scoped lease release on failure. That failure path has not yet been injected in a test. Large-roster startup will need a measured budget instead of assuming two seconds.

Checkpoint worker now bounds the complete DB future to two seconds. A real PG transaction deliberately held a checkpoint row lock: checkpoint returned the explicit deadline error within four seconds; lock rollback then completed. The existing two-AppState movement and terminal fencing test passed after this change. The full actual-PG-stop lifecycle test passed again, 37.22 seconds. These changes remain experimental, including the deadline wrapper, and have not been copied into normal game source.

A deadline can leave commit outcome uncertain if the acknowledgement is lost. The existing client policy remains no automatic replay, reconnect/requery only. No network-blackhole or commit-ack interruption was injected for this server candidate. Per-match shutdown/recovery, safe routed inspection after ownership changes, startup-failure injection, real account verification and public executable integration remain open. No promotion.

## Inspection and failed startup checks, 15:47 CET

Hosted LabInspect now rechecks the match's live PG authority with a two-second deadline before emitting a restored snapshot. If authority is gone it latches failure, clears candidate match state and terminates the socket. Test kept an existing authenticated socket through takeover and sent LabInspect; it ended without recovery of the stale match. This is a request-time authority check, not a guarantee that every broadcast is atomically authorized through delivery.

Invalid checkpoint payload was injected before construction. Startup failed and its acquired lease was observed expired, then repairing the payload allowed immediate startup. Full lifecycle including real PostgreSQL stop, row lock deadline, takeover inspection and startup cleanup: 1 passed, 37.24 seconds. Normal durable executable cargo check passed. Bounded durable suite: 376 passed, 0 failed, 18 ignored, 31 filtered using --skip cooperation. Explicit PG tests are reported separately and not counted into that run. The test-only lifecycle is not enabled in the executable.

Promotion remains withheld. Lifecycle code still needs maintainability cleanup, measured startup scaling, deliberate availability/recovery policy, normal executable wiring and deployment/account verification. No public server, new accounts, spending, code push or remote docs retry occurred.

### Final assertion tightening, 15:49 CET

Post-takeover inspection now explicitly fails the test on any application text frame before transport termination. The strengthened lifecycle passes in 37.23 seconds. Authenticated WS routing queries have two-second deadlines. No additional capability was promoted; full candidate source and harness are archived separately for continuation. Formatting tools were unavailable; the dense prototype still needs a readability pass before integration.

## Per-match recovery candidate, 15:55 CET

Supersedes the earlier global stop policy on a single lost lease. The hosted candidate now removes only lost matches and revokes sockets for their players. Unrelated sockets remain usable. Player generation counters survive recovery, so an old socket cannot regain authority merely because a new session restores that player's route. Full DB capability failure still stops the instance and requires restart.

An explicit local recover_match API acquires authority, reads and validates the current persisted checkpoint for that match, restores it and permits new authenticated sockets. It is not exposed to an unauthenticated endpoint and does not steal a live lease. Recovery failure releases only its matching token and leaves the player revoked. Lease loss by a failed action still trips the existing whole-store checkpoint latch; per-match classification of that path remains open.

Verified in real PG: old socket ends after takeover; unrelated socket still receives the expected protocol response; successor commits tick1; corrupt recovery fails and releases its token; repairing the payload lets the old instance recover tick1 and accept a new authenticated socket. Existing lifecycle checks pass in 37.24 seconds. Added generation test and ran changed-source bounded suite: 377 passed, 0 failed, 18 ignored, 31 filtered. Normal durable cargo check passed.

Lifecycle implementation now names shutdown/renewal helpers and shares renewal behavior between timer and test entry. Startup queries moved inside deadline. Candidate remains isolated, no ordinary executable promotion, account activation or external deployment. Remaining: action failure classification, recovery coordination races, durable startup scaling, orderly Close frames, normal startup API and real identity verifier.

### Recovery coordination and action classification, 15:58 CET

Recovery calls are serialized. Two concurrent recovery requests were exercised: both succeed against the same restored match, without a second claim stealing its lease. Ownership-specific checkpoint failures now revoke/remove that match without tripping the store-wide failure latch. Real takeover during an EndTurn attempt leaves persisted tick1 unchanged and removes only the stale local match. Other DB failures remain systemic and fail closed. Surrender uses the same classification but its new hosted isolation branch has not yet had its own injected test.

Socket receive, forwarding and lifetime all check player generation, so recovery cannot restore the authority of the old transport during the lifetime-loop interval. Latest explicit PG lifecycle passed in 37.29 seconds. Bounded changed-source suite again 377 passed, 0 failed, 18 ignored, 31 filtered; normal durable check passes. Candidate still not promoted. Error classification currently matches internal error strings and should become a typed API before ordinary wiring.

## Typed checkpoint and coordinated recovery, 16:00 CET

OwnershipLost is now a typed CheckpointError, separate from Unavailable. Action and terminal paths use the typed entry; the legacy string adapter remains for existing callers. Explicit stale surrender under takeover was injected: local stale match is removed without global latch, no terminal pending result appears. Existing stale action isolation still passes.

Renewal and recover_match share a coordination mutex, preventing delayed lease-loss cleanup from removing a newly recovered match. Registry removal also compares owner/token before deleting, so a stale route check cannot erase a newer token. Lifecycle implementation and test body are separate files. Full explicit PG lifecycle passes 37.26 seconds. Writer-registry PG check passes; latest bounded suite 377/0, 18 ignored, 31 filtered and normal durable check pass. No ordinary executable promotion yet.

## Opt-in ordinary local startup, 16:03 CET

Candidate-only Cargo feature local-hosted now compiles the lifecycle into an ordinary binary. It requires MEOW_LOCAL_HOSTED=1, explicit DATABASE_URL, equipment-lab flags and the existing loopback bind guard. It is incompatible with portable-lab. Default modes are unchanged. This is a locked integration seam: an empty session registry denies all users, with no login endpoint or debug token issuer. It is not a playable release or production authentication.

Built and ran the ordinary binary against fresh isolated PG. /me and /me/roster deny an invented cookie; legacy roster access is denied; SIGINT exits cleanly. First run exposed missing checkpoint/club migrations in the constructor, now fixed. An incorrect harness expectation of 404 on an unauthenticated unknown route was corrected to accept authentication middleware's 401; no access was loosened. local-hosted bounded suite passes 377/0, 18 ignored, 31 filtered. This is candidate-local execution, not promotion into the main development tree.

Before a future authenticated executable: ensure shutdown drains upgraded sockets before waiting for graceful HTTP shutdown, verify account/session creation through a real verifier and add client static delivery. The locked seam has no accepted sockets, so its SIGINT check does not prove authenticated executable drain. The service/router lifecycle itself has separate socket-drain evidence above.

## Local server shutdown contract, 16:06 CET

serve_until now owns the HTTP server and service shutdown order. Shutdown signal first fails the local state closed, letting upgraded sockets terminate, then waits for HTTP drain and releases matching leases. Real authenticated WS lifecycle uses that same method: socket closes, serving task finishes within three seconds, immediate next owner can restore. Latest complete lifecycle passes 37.31 seconds. Ordinary locked binary startup/SIGINT test rerun passes. local-hosted suite remains 377/0, 18 ignored, 31 filtered; normal durable cargo check passes.

Invalid MEOW_LOCAL_HOSTED values now fail startup instead of silently entering legacy mode. Requesting the mode without its compiled feature also fails closed. Hosted mode cannot be combined with portable modes. Memory fixture constructors remain test-only, not present in the local-hosted runtime API. Schema migration has a bounded two-second deadline.

### Integration decision

Do not promote this candidate into main yet. It now supports ordinary locked loopback startup and protected lifecycle, but offers no authenticated playable user path. No real verifier exists, no static client route is attached and existing/new-match admission has not been given a normal application contract. Next bounded unit: define a verifier-backed session interface without a fixture token shortcut, connect an explicitly local client-serving path and test fail-closed behavior. Choosing or activating an external identity provider is separate and not authorized by this local wiring.

## Verifier-backed session seam, 16:08 CET

SessionRegistry can now require an asynchronous AccountSessionVerifier. It receives only the opaque cookie token, has a two-second deadline, and its result must still be live/unrevoked. Unknown token, duplicate cookie token, verifier error and revoked principal all fail closed. The ordinary locked startup has no verifier and accepts nobody. In-memory session maps and test-token issuance are cfg(test) only; the ordinary binary contains no fixture-token path. A server-only principal constructor validates bounded claims but grants no account authentication by itself. A future verifier remains responsible for account ownership, expiry, revocation and session origin.

Verifier contract test passes. Bounded local-hosted suite: 378 passed, 0 failed, 18 ignored, 31 filtered. Ordinary locked binary rebuilt, rerun and denies fake cookies with clean SIGINT. No identity provider selected or activated. Static client delivery is intentionally still absent from this checkpoint, pending a separate route-isolation check.

## Explicit static client delivery, 16:10 CET

Candidate local startup optionally accepts MEOW_LOCAL_CLIENT_DIST. It serves only the compiled index at / and the assets subtree, never a project-directory catch-all. Missing index/assets and symbolic links anywhere in the configured build are rejected. Dist contents must remain immutable while serving; this check is not a defense against a local actor replacing files after startup.

Rebuilt build:web and ran ordinary local-hosted binary with its compiled dist. Root and referenced JS return 200, fake cookie/account routes remain denied, project source paths never return 200. Real Chrome opened the compiled root: visible session-unavailable message with retry control, no WS and no canvas. Screenshot inspected at 1280x800. This confirms route wiring and unauthorized behavior, not a playable account. No UI redesign was attempted. Missing favicon is non-blocking and not currently served.

Added static-build rejection test. Bounded local-hosted suite: 379 passed, 0 failed, 18 ignored, 31 filtered. Latest isolated lifecycle evidence predates static/verifier additions; their direct tests pass, but a final combined authenticated lifecycle rerun is still due before promotion. No promotion into main source, no external identity or deployment.

Next local work: final combined lifecycle test using verifier-backed sessions rather than SessionRegistry test map; verify static delivery does not bypass protected routing with authenticated accounts; then assess promotion with a clear existing-match-only contract. Real login provider activation and new-match creation remain separate.

## Combined verifier/static lifecycle, 16:11 CET

The complete lifecycle now uses AccountSessionVerifier with an explicitly test-only verifier implementation instead of the SessionRegistry test map. Compiled root returns 200; /me without a valid token returns 401; the verifier-bound opaque token resolves its account; a player-name cookie is rejected. Existing HTTP/WS takeover, recovery, fencing, timers, shutdown and actual PG outage checks pass in the same run, 37.27 seconds. No real account provider was configured. This closes the combined routing check, not production identity.

Promotion decision remains separate. Preserve the candidate for review, do not overwrite the main game server merely because lifecycle tests pass. Next bounded work is a reproducible patch/integration plan with exact default-feature matrix and lifecycle ownership checks, then promotion only of verified local support, never a fixture-authenticated public startup. Current source: /tmp/meow-own-fixes/server. Main tree code unchanged by this candidate; docs updated.

## Verified local-support integration, 16:14 CET

Exact clean overlay was compiled for durable-matches and its explicit PG lifecycle passed in 37.26 seconds, including verifier/static routing, per-match recovery, stale action/terminal fencing, real renewal, socket drain and real PostgreSQL shutdown. Baseline hashes were then checked for every affected file, complete pre-integration server backup preserved, and the eight-file overlay copied into the main local development server. Post-copy hashes match the tested overlay. No remote code push or deployment.

This promotes local support only. local-hosted is opt-in, loopback-only, no runtime fixture tokens and no real verifier implementation configured. The ordinary mode remains locked for all users. Default/portable behavior is not switched. The combined PG test uses its own test-only verifier, never an executable login shortcut. Matrix and bounded suite evidence above remain applicable to the exact content integrated.

Concrete gap to playable hosted cut: implement real account verification and secure session issuance, then define persisted existing/new-match admission through authenticated runtime. Static delivery and protected lifecycle are in place, but no human can log in to this ordinary mode yet. Activating external provider/deployment remains separate from local implementation. Do not call the game publicly playable.
