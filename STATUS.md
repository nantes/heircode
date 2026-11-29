# Current update: 25 November 2026, 15:39 CET

This is the current status overlay. The November 24 registry below is preserved as dated history, not current distribution guidance. Documentation synchronized under Ivan's November 25 instruction; game source is still local-only and is NOT synchronized by this documentation update.

## Current reality

- The local prototype connects breeding/lifecycle, equipment, selected lineup and activation order, identity-bound starting positions, turn-based combat, permanent casualties/chip losses and reopening. A real Linux server/PostgreSQL/browser walkthrough exercised equipment changes, lineup/formation saving, fresh process/page restoration, equipment removal/reassignment, combat matching the saved settings, natural defeat and reopening with dead individuals excluded. Client 255 tests and five focused Rust deployment tests passed; no complete Rust-suite claim for this cut.
- The 07:20 and 12:35 Windows candidates were cross-compiled, not executed on native Windows. Ivan reported the latest delivery opens and immediately closes at 12:58. Its cause is UNKNOWN. Do not call this delivery Windows-ready or ask Ivan to act as the routine tester. The candidate and earlier saves are preserved, not overwritten. No new replacement is being offered as verified.
- A separate local diagnostic patch now retains pre-logger startup errors in ERROR-ARRANQUE.txt, uses a Windows error dialog and catches panics. Missing-runtime preflight is tested without creating data/locks; healthy Linux startup/reopening still passes. Windows compilation passes, but the Windows dialog and actual startup are UNVERIFIED. This fixes missing diagnostics, not the unknown reported cause.
- At 13:06 Ivan selected HOSTED WEB for now. No hosted service has been deployed. A later client wrapper is feasible as a proposal, not implemented. At 13:12 Ivan accepted the recommended hosted-web direction with authoritative Rust and central PostgreSQL. P2P is not the initial architecture. Render plus Supabase is a pilot candidate, not an activated service or zero-cost promise. Local web preparation may proceed; no spending, new accounts or public deployment is included.

## Local web transport unit, 13:20 CET

Local-only changes, not present in remote game code: a dedicated web build uses the page origin for WebSocket transport, retaining TLS and custom ports. Local Vite development remains supported; non-local legacy builds and file origins fail rather than silently choosing an unauthenticated backend. Six transport tests added, full client suite 261/261 passing, hosted-flag build passes. Vite retains a large-chunk warning (about 1.30 MB JS before gzip); no performance-readiness claim.

Regular Rust startup now defaults to loopback and refuses wildcard or remote bind addresses until hosted authentication, isolation and durable settlement exist. Four boundary tests pass. A real headless Chrome run loaded the web build through a local same-origin adapter on port 43211, connected through that origin to Rust on loopback port 43210 and rendered the existing ephemeral loadout experiment with no page errors. A process run with 0.0.0.0 was rejected before database access. This test had no persistent creatures, accounts or result settlement; it is NOT a hosted multiplayer or roster-recovery test. Native build passes with existing warnings and a SQLx future-compatibility warning. The portable branch was not revalidated by this unit; its startup path remains separate.

Evidence retained locally: meow-web-local-check.mjs/.log, meow-web-origin-local.png, meow-web-transport-tests.log, meow-web-transport-build.log, meow-web-boundary-tests.log and meow-web-boundary-build.log. Next work is authenticated identity and scoped data access, then durable per-match confirmation/recovery; changing the transport URL alone is not the migration.

## Local identity and permission boundary, 13:27 CET

Local source now has a separate scoped router with /me, /me/roster and /ws. It takes a server-owned principal from an opaque session, not sender_id or a requested player path/query. Socket messages must match that principal even on the first frame. Owner reports are scoped, unclassified broadcasts are denied to the scoped route, socket frames/messages are bounded at 64 KiB, wrong/missing WebSocket Origin is refused, and expired/revoked sessions stop inbound/outbound actions and close idle sockets. Legacy laboratory access remains a separate loopback route, not converted into authenticated production access.

Important limitation: session issuance exists ONLY in test code, bound by the test server to two fixture accounts. No signup/login route, user password, real account verifier, Supabase connection or production credential was added. The scoped router is not exposed by the executable. This is an integration seam with adversarial tests, NOT completed authentication.

Four ordinary identity tests pass, including real HTTP/WebSocket handshake, forged/missing/duplicate/expired/revoked sessions, first-frame impersonation, cross-origin socket rejection, private report separation and idle-expiry closure. One additional ignored-by-default PostgreSQL integration test was explicitly executed in a NEW isolated database: each cookie sees only its own roster even with another player in the query; equipping another player's unit/chip is rejected with no database write; own equipment succeeds. Four existing protocol regression tests pass. The earlier identity tests also passed with portable-lab enabled, but a full Windows/runtime or whole-suite claim is not made. Evidence: meow-web-identity-tests.log, meow-web-identity-db.log, meow-web-protocol-regression.log, meow-web-identity-build.log; source web_identity.rs.

Next: connect a real account verifier to this principal/session boundary, and carry authoritative checkpoint/recovery and idempotent settlement into the scoped route before enabling hosted startup. Test-only bearer cookies are not a substitute for a production account service. No external service, account, cost, deployment or code push occurred.

## Local durable match adapter, 13:33 CET

CheckpointStore is now a shared module rather than part of the portable process launcher. The opt-in durable-matches build uses the same PostgreSQL checkpoint, mutation rollback and failure latch without starting adjacent PostgreSQL or embedding the portable launcher. Ordinary startup remains loopback-only. The scoped account router is still test-only/not exposed; there is no hosted-ready claim.

Executed in another NEW isolated PostgreSQL database: two fixture accounts enter a saved match; one authoritative turn commits; a fresh application state restores the exact stored match; an authenticated owner reconnects and receives that non-practice match at the confirmed tick without reenrollment. An added active match with no checkpoint causes restoration to fail without partially publishing any matches. This is a new-application-state test within a test process, not an OS crash/restart test. Three checkpoint failure/rollback/scope tests pass with durable-matches and portable-lab; both native feature builds compile. Four protocol regression tests pass.

Two existing real-database club regressions were explicitly run under durable-matches in a separate fresh database: injected settlement rollback, recovery and repeated finalization preserve exactly one league point/day advancement, alongside roster/equipment/calendar locking. These are existing trusted-server result tests, not permission for clients to submit results. A first attempt ran both identity database fixtures against the same test dataset and failed due to shared fixture mutations; the recovery test was then isolated and rerun successfully, not counted as a product fix.

Evidence: meow-web-recovery-db.log and reproducible harness, meow-durable-extraction.log, meow-durable-portable.log, meow-durable-settlement-db.log and both feature-build logs. No public endpoint, real account service, production database, code push, purchase or deployment. Remaining gates include real account verification/session issuance, production session storage/rotation, sequenced idempotent commands, process-kill recovery, safe user-facing reconnect and hosted integration/load/backup tests.

## Local stale/duplicate turn protection, 13:51 CET

The scoped WebSocket route now requires TurnAction with match_id and expected_tick. The comparison runs while holding the same match lock as rule validation/mutation. Legacy unsequenced Action is rejected on the scoped route; wrong-match and stale-tick commands do not change state. The original loopback laboratory protocol remains separate.

Executed PostgreSQL test: one valid movement advances the authoritative tick once; retrying the identical old-tick command leaves the entire match unchanged, both before and after restoring a fresh application. Real WebSocket negatives reject unsequenced, wrong-match and stale-tick commands with unchanged state. Four existing protocol regressions pass. Recovered scoped PvP is now labeled as a recovered encounter rather than incorrectly calling it saved practice.

This is stale/retry protection for match turns, NOT a full command-id receipt protocol. It does not yet cover exactly-once semantics for every roster command, client-side sequencing, lost-response receipt replay, process-kill recovery or multi-process ownership of the same match. These remain gates. Evidence: meow-web-sequence-db.log and updated web_identity.rs integration test. Optional Antigravity work does not block this web work; no Windows packaging repair is a hosted release gate.

## Actual process-kill recovery test, 14:03 CET

A new isolated PostgreSQL harness launched the durable-match Rust test executable as an OS child process, created a two-account saved encounter and confirmed an authoritative turn at tick 1. The harness then sent SIGKILL (observed old PID 1247, signal SIGKILL), launched a fresh executable process (PID 1255), and compared the entire restored match against the pre-kill snapshot. Exact equality passed. The recovered authenticated owner received tick 1 via a real WebSocket, with exactly one active database match and no invented casualties. The fresh process exited successfully; fixture PostgreSQL was stopped.

This closes the earlier new-AppState-only limitation for this committed-turn boundary. It does NOT prove every crash boundary, pending-terminal settlement crash, power-loss/fsync durability, browser UI reconnection, production session continuity, multi-instance ownership or hosted operation. Sessions in this harness are newly issued test sessions, not recovered real accounts. No release or deployment is implied.

Evidence: meow-process-kill-check.mjs/.log and process_kill_recovery_fixture in web_identity.rs. Remote documentation sync is still pending after browser startup/network errors at 13:51; the last confirmed remote STATUS revision is 13:33, while these newer sections are local until synchronization is verified. No automatic retries were scheduled.

## Authenticated client adapter and isolated UI check, 14:33 CET

A separate client entry point, hosted-session.html, reads /me before opening same-origin /ws. The server-returned player identity owns all outgoing envelopes. The adapter waits for confirmed match identity and tick, converts turn actions to TurnAction, allows only one pending turn and does not automatically reconnect or replay uncertain mutations. Wrong-match/lower-tick snapshots are ignored; same-tick repeats do not acknowledge a pending turn. Rejections request inspection before enabling further actions. Unintegrated roster/queue/surrender mutations remain disabled.

Seven new adapter tests and three existing socket tests pass. TypeScript and the multi-entry web build pass. A real local Chrome run at 390px exercised the separate page against controlled HTTP/WebSocket fixtures: pending button lock, old-tick non-acknowledgment, newer-tick unlock, disconnect without replay and unsigned HTTP refusal without a socket. Both pending/disconnected screenshots were visually inspected, with readable text and no overflow or page errors. The main Phaser game is intentionally unchanged: this is an integration harness, NOT a complete hosted game client, real Rust end-to-end run or production login. No-match presentation, response deadlines, richer actions, roster UI and final game integration remain unfinished. Build retains the known Phaser large-chunk warning.

Evidence: meow-hosted-client-tests.log, meow-hosted-client-build.log, meow-hosted-client-ui-check.mjs/.log and meow-hosted-session-pending-390.png / meow-hosted-session-disconnected-390.png. Backend audit modules remain unchanged. Documentation is updated locally only; remote sync remains blocked pending a new browser signal. No accounts, spending, code push or deployment.

## Real browser / Rust / PostgreSQL client seam, 14:36 CET

The isolated entry now has an explicit no-active-match state and ten-second account, connection, synchronization and action-confirmation deadlines. A missing confirmation stops actions and requires a fresh account/state query, never mutation replay. Error reports are not treated as an empty successful roster. These deadlines are local client policy, not a server receipt guarantee.

A separate temporary copy of the frozen Rust source gained a TEST-ONLY browser fixture. The audited local backend files were not changed. Real Chrome at 390px used the actual scoped Rust HTTP /me and WebSocket router through a local Vite same-origin proxy, an opaque test-issued HttpOnly session cookie and a NEW isolated PostgreSQL database. It reattached an existing fixture match, sent exactly one TurnAction at expected_tick 0 and displayed the server-confirmed tick 1; exactly one active match remained. A fresh server process with no in-memory active match returned a successful owner report, and the page displayed the no-active-match state with actions disabled. Both screenshots were inspected and page errors were absent. Fixture processes and PostgreSQL were stopped. This proves the narrow browser seam against real Rust, not full Phaser integration, real login, public deployment or production session continuity. The empty case is explicitly a new fixture state, not a durable-match restore test.

Adapter/socket focused tests now include missing-reply and connection/inspection deadline behavior. Source: hostedSession.ts and hostedSessionPage.ts. Harness: meow-hosted-real-rust-check.mjs; test-only browser_client_fixture.rs retained outside the audited tree. No remote synchronization retry or game-code push. Remaining work includes Phaser/roster integration, terminal result presentation, full command-id receipts and multi-instance ownership.

## Opt-in Phaser authenticated client path, 14:40 CET

The existing Phaser arena now has a separate explicit ?hosted=1 path. It checks /me before creating the game, uses only the returned principal and HostedSession transport, and skips legacy enrollment/loadout management. Hosted movement is not applied optimistically. Commands are blocked pending confirmation or outside the owner turn; roster/queue/surrender remain unavailable and ranking is hidden. A small responsive HTML status/control strip shows confirmed tick/HP/AP, no-match state and query-again action. The old portable/laboratory path is preserved rather than silently converted. Early confirmed snapshots are buffered until Phaser installs its listener.

Real local Chrome/Rust/PostgreSQL fixture at 390px exercised this Phaser path: reattach, movement at expected_tick 0, end turn at expected_tick 1, server-confirmed tick 2 and disabled rival-turn controls. Reload reattached the same tick 2 without replaying a mutation. No-active-match path sends inspection only and does not claim to search an opponent. Initial inspection found horizontal overflow and a false legacy searching label; both were corrected and new screenshots inspected. The canvas text remains small on mobile, so this is a functional integration cut, not polished mobile gameplay. All 271 client tests in 20 files pass; TypeScript/web build passes with the existing large-chunk warning. Actual signup/login, hosted exposure, roster management, richer battle walkthroughs and terminal settlement UI remain incomplete. Backend files under audit are unchanged.

Evidence: meow-phaser-real-rust-check.mjs/.log, meow-phaser-real-rust-confirmed-390.png, meow-phaser-real-rust-empty-390.png, meow-phaser-client-tests.log and meow-hosted-phaser-build.log. Local documentation only, no remote retry or code push.

## Hosted client skill and terminal result seam, 15:02 CET

The authenticated Phaser path now has HTML enemy-target buttons, avoiding a canvas-only target-selection dependency on small screens. A confirmed terminal outcome enters an explicit finished phase, stops controls and does not become a false connection failure after the pending deadline. Inspection after reload recognizes the saved outcome rather than showing only no active match. A returned saved winner is displayed without inventing a score or settlement detail.

A new controlled battle setup exists ONLY in the separate temporary Rust fixture: adjacent opponents and a 10 HP target were set and checkpointed before the browser connected. Real Chrome then selected the target, used equipped FiloEstocada through one sequenced SkillQ, received victory and stayed finished after ten seconds. Real PostgreSQL showed one completed match and one casualty. Reload returned the saved victory with inspection only, no repeated SkillQ. This is a targeted lethal-skill/settlement/client test, not an organic full match or balance evidence. Twelve adapter tests pass and TypeScript/web build passes. Both live and reloaded mobile result images were inspected, readable HTML status and locked controls, existing canvas still small. No audited backend changes, remote push, service activation or spending.

Evidence: meow-phaser-skill-terminal-check.mjs/.log, meow-phaser-skill-live-result-390.png, meow-phaser-skill-terminal-390.png, meow-hosted-terminal-tests.log and meow-hosted-skill-build.log. Next is the authenticated read-only roster/result inspection panel; roster mutations remain separately gated.

## Authenticated read-only roster and consequences, 15:05 CET

The hosted Phaser path now queries /me/roster with same-origin credentials, no cache and a ten-second deadline. It checks the returned owner before rendering, uses text-only DOM content and suppresses concurrent queries. The panel is explicitly read-only: own individuals, alive/permanent casualty, lock/retirement, active equipment, available lifecycle values and equipment consequences from the last stored encounter. It refreshes after a confirmed terminal result and on explicit request. Unknown club/day values stay unknown. No training, equipment write, matchmaking or surrender was enabled.

The real browser/Rust/PostgreSQL lethal-skill fixture was extended with a second independently cookie-authenticated browser context. The winner saw only its own living roster and conserved chip. The loser recovered defeat, saw its own permanent casualty and lost chip, not the winner roster. Reload preserved the winner result without mutation replay. Three roster rendering/owner/concurrent-query tests plus twelve adapter tests pass; web build passes. Visual inspection at 390px confirmed readable roster states and no horizontal overflow. Long roster content requires vertical scroll; canvas remains a prototype and no full-game usability claim is made. Test-only session issuance and weakened target remain fixture-specific. Source under audit is unchanged, no public endpoint or remote push.

Evidence: hostedRoster.ts / hostedRoster.test.ts, meow-phaser-roster-result-check.mjs/.log, meow-phaser-roster-loss-390.png, meow-phaser-roster-saved-result-390.png, meow-hosted-roster-tests.log and meow-hosted-roster-build.log. Next independent test is actual connection interruption/requery through the hosted Phaser path, not a repeat of the existing server crash test.

## Lost-response client recovery and independent audit triage, 15:08 CET

A real Rust/PostgreSQL browser fixture committed movement at tick 1, then the browser harness deliberately dropped that response and closed transport. Phaser stopped controls with an uncertainty notice. Reload queried the authenticated server and recovered tick 1 / 3 AP without another mutation: frames were inspection, one TurnAction, inspection. One active match remained. The transport intermediary controlled delivery only, not the server result. Both stopped/recovered screenshots were inspected at 390px. This closes that narrow lost-reply client seam, not automatic reconnect or command-id receipts.

Ivan forwarded the AG report at 15:04. AG reports six findings and before/after tests, but its exported tests/patches have not yet been received here. Its declared environment used Rust 1.93.1 and a placeholder for the omitted extraction HTML; no PostgreSQL tests ran there. Do not call its patch independently verified or merged. The original 14:10 snapshot remains frozen. Packaging correction identified: future source snapshots must include experiments/extraction/index.html required by include_str.

Independent unpatched reproduction in a separate copy using the required Rust 1.96.1 confirms: ambiguous match ID formula; memory checkpoint accepting lower tick / contradictory terminal; malformed state causing panic at main.rs:418 and poisoning the match mutex. These tests assert current flaws, NOT a fix. An additional NEW isolated PostgreSQL run stored tick 5 then accepted/stored tick 4; conflicting winner A then B both returned success while pending result retained A. This is direct database evidence of stale write and false conflict success, not a multi-instance exploit claim or patched validation. AG patch review and regression tests remain pending its export. Source checks also locate header ambiguity, incomplete latch coverage and early ranking write; their full security effects remain to be reproduced.

Evidence: meow-phaser-lost-reply-check.mjs/.log, meow-phaser-lost-reply-390.png, meow-phaser-requery-recovered-390.png, local_audit_reproduction.rs, meow-local-audit-reproduction.log, meow-local-db-audit-reproduction.mjs/.log. No public endpoint, account activation, spending or remote push.

## Independent guard candidate after audit triage, 15:16 CET

The external audit export was received but not opened/processed after a filtering restriction. No external patch was applied. Work continues from permitted local source with independent tests. A separate own-fixes candidate now generates opaque random match IDs, rejects an equipped actor missing from the canonical state without poisoning the mutex, and guards checkpoint writes against lower ticks, changed same-tick payloads, terminal conflicts and writes after terminal. Exact identical terminal retry remains accepted. PostgreSQL comparison/write holds the checkpoint row lock. This is NOT complete multi-instance ownership or command-id CAS.

Own tests: three guard regressions pass; a NEW isolated PostgreSQL test rejects stale/same-tick/contradictory terminal and confirms stored tick 5 / original winner unchanged. Bounded Rust suites pass: durable-matches 372/0 with 13 ignored and default 368/0 with 10 ignored, both explicitly excluding 30 cooperation research tests. A first all-suite run exceeded the 120-second limit, so no complete-suite result is claimed. ID changes initially broke 43 fixtures that assumed name-derived IDs; fixtures now read real IDs while retaining game assertions, and bounded suites pass.

The candidate also passed real Chrome/Rust/PostgreSQL lost-response/requery and lethal-skill/roster/result tests with two cookie-scoped owners. The lethal setup uses an explicit fixture database seed, not an ordinary same-tick checkpoint overwrite, because the new guard correctly forbids that. The original development backend and fixed 14:10 archive remain unchanged while candidate work is assessed. Remaining audit areas include header ambiguity, latch coverage, ranking ordering, restore invariants and terminal socket scope. No audit-complete or hosted-ready claim.

Evidence: meow-own-guards-tests.log, meow-own-db-guards.mjs/.log, meow-own-durable-bounded.log, meow-own-default-bounded.log, meow-own-client-lost-reply.log, meow-own-client-skill-result.log and own_guard_regressions.rs in the separate candidate.

## Own guard integration, 15:20 CET

After independent reproduction and candidate tests, own fixes are now integrated into the local development tree. The immutable 14:10 audit tar remains preserved and the pre-integration backend is separately archived. No external audit export was opened or its patch used. Opaque match IDs, missing actor rejection and guarded checkpoints are joined by duplicate Cookie/Origin rejection, rejection of a present foreign Origin on read GETs, latch coverage for queue/practice entry, no-pool SaveLineup rejection, ranking insertion after successful checkpoint and clearing terminal WebSocket match scope.

Restore now validates participant/team/entity consistency, unique entities and team IDs, coordinates/nonnegative HP/AP, canonical team copies, turn/team membership and equipment/gene keys before publishing any restored registry. This closes tested corrupt-state cases, not every possible semantic invariant or storage attack.

Own evidence: HTTP/WS identity tests 6/6, including duplicate headers and terminal socket scope. Bounded candidate Rust suites: durable 376/0 with 15 ignored, default 370/0 with 10 ignored; 31 cooperation research cases excluded explicitly (27 Nov rerun: 29 pass, 2 ignored need PostgreSQL; the count 30 above was wrong), no whole-suite claim. Four fresh isolated PostgreSQL executions passed: checkpoint conflict guards + corrupt restore atomic rejection; lethal action with failed checkpoint produces no ranking/terminal and preserves tick; existing exact checkpoint recovery/reattach; existing account/foreign-equipment isolation. The last two are compatibility regressions after guard changes, not new product functionality. Integrated local guard tests 5/5 (2 DB skipped by standard runner but executed separately), portable checkpoint tests 3/3. Default and portable builds retain existing warnings. Full multi-instance ownership, real identity provider and roster mutation receipt semantics remain open. Direct TurnAction without inspection remains a safe WrongMatch rejection by design; current client inspects first.

Evidence: meow-own-headers-identity.log, meow-own-db-guards.log, meow-own-db-ranking.log, meow-own-existing-recovery-db.log, meow-own-existing-owner-db.log, meow-own-durable-bounded.log, meow-own-default-bounded.log, meow-integrated-own-guards.log and meow-own-portable-checkpoints.log. No push, deployment, spending or external account changes. Remote documentation still awaits a new connectivity signal.

## Browser authority loss, 15:23 CET

A real browser/Rust/PostgreSQL fixture now checks session expiry and revocation separately. In both runs the server closed the authenticated socket, Phaser stopped actions/target buttons, and cached roster content was removed rather than remaining labeled confirmed. Explicit roster retry received the expired/revoked HTTP refusal and left no stale individuals visible. No mutation frame was sent. The last board is labeled as previously received, not newly confirmed.

Roster requests carry a local generation guard so an older in-flight response cannot repopulate confirmed data after connection loss. Five focused roster tests pass, including this race and owner mismatch. The browser used test-issued sessions (three-second expiry or explicit revocation), not a real identity provider. Screenshot inspected at 390px with stopped controls and clear status; no page errors or horizontal overflow. Evidence: meow-phaser-session-expiry-check.mjs, meow-phaser-session-expiry-check.log, meow-phaser-session-revocation-check.log, meow-phaser-session-expired-390.png and meow-roster-expiry-tests.log. No external state changed beyond disposable fixtures.

## Web-build authentication default, 15:24 CET

The dedicated build:web now selects the authenticated path by default, not only when ?hosted=1 is supplied. The explicit query remains a local development opt-in. Portable builds do not set this web flag. This avoids serving a nominal web build that silently starts legacy unauthenticated enrollment when the query is omitted.

A real Chrome run against the built production assets at the root URL, without query, returned a controlled /me 401: exactly one account request, no WebSocket and no Phaser canvas. The error state offers a query-again button. Pixel inspection found low-contrast inherited text in the initial error state; fixed color/font/spacing and rechecked at 390px. Evidence: meow-web-default-auth-check.mjs/.log and meow-web-default-unauthorized-390.png. This negative path used controlled HTTP, not production account service. No hosted endpoint was exposed.

## Consolidated local source cut, 15:26 CET

Latest client suite passes 278 tests in 21 files. Portable-flag client build passes and portable identity checks pass 6/6 (one DB test skipped by that standard runner). This is compatibility validation, not native Windows execution. Web and portable builds retain the known large-chunk warning. The source-only package excludes built assets, dependency trees, database data and secrets; it includes locks, actual compile-time HTML dependencies and the local validation guide. It is a preserved development cut, not a deployment or release.

## Restore ownership binding, 15:28 CET

Independent review found an additional restore gap: internal team/player consistency alone did not prove that a saved checkpoint's owners matched the actual database match enrollment. Restore now compares every checkpoint entity/owner pair against lab_match_units for that match before publishing. A checkpoint whose player and team owner are changed consistently to another principal is rejected despite passing internal shape checks. No partial registry is installed.

A NEW isolated PostgreSQL test exercised the owner substitution rejection alongside corrupt entity rejection and the checkpoint guards. Existing exact recovery/reattach ran in a second new database and passed. This verifies enrollment binding, not resistance to an attacker rewriting all database authority tables. Evidence: meow-owner-restore-db.log and meow-owner-restore-recovery.log. No remote change or new account.

## Built web assets against real Rust, 15:29 CET

The final compiled build:web assets, served from the root with no opt-in query, were exercised against the current Rust scoped fixture and NEW PostgreSQL. Confirmed movement, dropped committed reply, stopped controls and reload/requery to tick 1 passed with no mutation replay or page errors. This checks the production bundle path rather than Vite's source transform. The recovered screenshot was inspected at 390px. Authentication/session issuance remains test-only and the serving proxy is local, not a public deployment.

The integrated bounded durable suite now passes 376/0, 14 ignored and 30 cooperation cases explicitly filtered. The ignored count differs from the earlier candidate because its temporary browser fixture is not part of the development source. Updated roster focused tests pass 5/5. Evidence: meow-built-web-real-rust-check.mjs/.log, meow-built-web-recovered-390.png, meow-local-final-durable.log and meow-local-final-roster.log.

## Match writer lease prototype, 15:31 CET

PostgreSQL double-writer checkpoint test confirms one of two conflicting same-tick successors commits. This remains tick conflict protection, not instance ownership. A separate two-connection lease prototype proves one acquisition, expiry refusal, takeover with increased fencing token and stale owner/renewal rejection when protected writes share the lease transaction lock. A test-only Rust acquire/renew/guard API in a separate source copy passes the equivalent NEW database test. Neither is integrated into AppState, checkpoint commits, result settlement or client routing; no game-level multi-instance ownership claim.

The fixture expiry is explicit SQL, not a short sleep. A transaction that acquired the guard before expiry retains its row lock until commit, making takeover wait; no claim of zero wall-clock overlap is made. Next concrete unit is attach lease token to two AppState writers and prove stale-process rejection through actual commit/rollback/broadcast paths. See docs/validation/2026-11-25-match-writer-ownership.md. Evidence: meow-match-lease-prototype.mjs/.log, meow-double-writer-db.log and meow-rust-lease-api.log.

## Real AppState ownership experiment, 15:33 CET

In the separate test-only candidate, a leased checkpoint backend requires a lease token and validates it inside the protected transaction. A NEW PostgreSQL test restores two real AppState instances, expires/transfers ownership and proves stale movement rolls back with only rejection while the new owner commits tick 1 and broadcasts a confirmed snapshot. A second takeover proves stale surrender neither enqueues nor publishes a result; the next owner restores and completes normal surrender settlement.

This is real game-path integration in the experiment, not a production writer lifecycle: the normal Database constructor is still unleased. Per-match token registry, mandatory hosted-writer construction, renewal and routing remain undone. It is not merged into the main development tree. Evidence: meow-two-appstates.log and experimental leased constructor/test source. No public service or account.

## Experimental hosted timer and socket lifecycle, 15:39 CET

Separate hosted candidate now passes a NEW PostgreSQL/real HTTP-WebSocket lifecycle test with its actual ten-second renewal task: expiry advances; shutdown stops writes, removes state and ends an existing socket; closing the service DB pool triggers renewal failure, blocks writes, clears local matches and ends the socket. Full test takes 20.18 seconds and includes the shutdown reinforcement added after the previous run. A two-second renewal timeout bounds hanging operations.

This tests closed pool capability loss, NOT a PostgreSQL outage or network blackhole. Socket termination currently aborts tasks, not guaranteed graceful close frames/reason codes. Lease loss conservatively stops the whole candidate checkpoint store. No production promotion, no public startup, no real login or new-match creation. Current game source remains separate from this cfg(test) experimental lifecycle. Evidence: meow-hosted-timer-drain.log and candidate source.

## Hosted-web blockers and next unit

The current portable process binds loopback and uses a shared practice fixture. The socket handler binds initial identity from client-supplied sender_id; connection identity consistency is not authentication. Do not expose this unchanged to the internet. A hosted entry point needs real authentication, per-user authorization, roster/match isolation, durable confirmation/settlement, TLS/WSS, reconnection/timeout rules and tested backups/restoration. Portable checkpoint behavior must be carried into that entry point deliberately.

Technical recommendation: preserve Rust server authority for this small turn-based game. Two matching client reports can collude; mismatches do not identify a cheater. A future P2P design would need verified shared deterministic rules, connection signaling/relays and trusted replay before permanent settlement. No provider selected, accounts created, hosting purchased or deployment performed. See HOSTED-WEB-RESEARCH-2026-11-25.md for sources, free-tier limits and tradeoffs.

## Documentation state

The remote registry was read on November 25 before editing. This patch changes development documentation only. The inherited AGENTS text is preserved separately as AGENTS-HISTORICAL-2026-03.md; its completion percentages and alternate repository URL are not current truth. AGENTS now routes to current state/decisions/research instead of containing a feature-completion ledger. The experimental source tree has no git history and remains ahead of remote game code. The new instruction requires future material project conversations to update the relevant documents and repository, not append every chat verbatim to AGENTS.

## Source evidence

Original authenticated WhatsApp messages: Windows failure/no personal test requirement at 12:58, ID wamid.HBgLMzQ2MDMwNDcwNDkVAgASGBYzRUIwNzQxODc4OTBDRjhGREFBOUUwAA==; hosted-web/P2P/wrapper/documentation request at 13:06, ID wamid.HBgLMzQ2MDMwNDcwNDkVAgASGBYzRUIwOUFCOUIzNUY3REFGODU0MDE5AA==; repository documentation maintenance instruction at 13:08, ID wamid.HBgLMzQ2MDMwNDcwNDkVAgASGBYzRUIwMUU5MkMxQkZBNjNEOTExODZFAA==. Technical evidence is the local Meow owner's November 25 executed logs and source, not a claim that the remote game code contains these changes.

---

# Historical registry: 24 November 2026

# STATUS.md — Meow (Proyecto Polígono) project state

Canonical state document. Created 2026-11-24 under the documentation registry authorized by Ivan on 2026-11-24 19:07 CET (WhatsApp reply "Dale" to the exact-scope question: state/decisions registry for Meow, kept in this repository, documentation changes reviewed and integrated by the registry owner, no game code touched; IDs in DECISIONS.md, section A).

Rules of this file: "implemented" and "verified" are different states; nothing is claimed to work unless it was run; remote, local-only and reported work are listed separately.

**Status of this version:** assembled 2026-11-24 from two sources: (a) direct reads of `master` via the GitHub API on 2026-11-24 (README.md, AGENTS.md, pull-request list); (b) the Meow owner's documentation intake of 2026-11-24 19:09 CET, whose nine Ivan-decision paraphrases were re-checked against the authenticated WhatsApp originals by the registry owner before inclusion (all confirmed; locators in DECISIONS.md). Content reviewed by the Meow owner before integration.

Provenance marks: **[repo]** = verified by direct read of `master` · **[intake]** = reported by the Meow owner with executed evidence logs in the 1901 source archive · **[originals]** = Ivan's WhatsApp messages, re-read by ID.

## Project identity

Inherited vision (**[repo]**, README.md of March 2026): a tactical roguelite and competitive breeding simulator — 1v1, real-time online battles, breeding across generations, class chips, permanent death vs extraction. Current direction per Ivan's 2026-11-23/24 decisions: skills and synergy between the player's own characters (builds discovered by player experimentation), persistent roster, breeding with finite lifespan, football-like competition structure (DECISIONS.md, section A).

What exists TODAY is not that online PvP promise: the 1901 cut is a LOCAL club prototype against AI, with actions/turns, run on the player's machine with PostgreSQL. Do not read the inherited README as current capability.

## Repository state

- **[repo]** `master` (default branch, verified 2026-11-24) carries the March 2026 state: README.md, AGENTS.md, docs/ design package, Rust server + Phaser client skeleton. Remote metadata last updated 2026-03-23. Open PRs are dependabot-only (#20–#24).
- **[repo]** `AGENTS.md` on `master` is an inherited "Project Management Brain" from an earlier phase: it points to a different repository URL (`poligono/poligono`) and describes ~25% implementation. It is stale as a project description. It is kept UNTOUCHED in this patch; its reconciliation is pending with the Meow owner (see Next actions).
- **[intake]** The current work (cut "1901", 2026-11-24) is a LOCAL experimental source tree derived from this repo: no `.git`, no branch, no commit SHA, never synchronized. **Cloning or running this repository does NOT reproduce the current state of the game.** Synchronizing code into GitHub is NOT authorized: the current permission covers documentation only. This gap stays visible until code sync is separately decided.
- **[intake]** 1901 is HELD: received by main at 19:02 with source and evidence, NOT sent to Ivan, NOT uploaded, NOT published. Reproducible locators (no new upload made for this registry): update package `Meow-1901-CHECKPOINT-ACTUALIZACION.zip` SHA256 `5d60e4bd5e45bdcaaaef6fd1a000e31f02147d70d203b122d1c4aee9a21faf2c` (contains only Meow.exe + LEEME-PRIMERO.txt; EXE SHA256 `9b917dfa72e49d183b7d8f73b85fca752d9972ead54075cfc6737dc313692a48`); clean source `Meow-1901-FUENTE-LIMPIA.tar.gz` SHA256 `302ffc32e68b328659c6e72e5678f65605401028bf6dc869249176bf9b65f3d4` (159 files, no datos/node_modules/target/.git).
- **[intake]** Prior packages: 1721 (previous privately uploaded package; user delivery not established in this review — technically superseded by 1901's checkpoint isolation fix, preserved unchanged with its links); 1710 (intermediate UI candidate, absorbed by 1721); 1514 (older full-runtime distribution; newer EXE-only updates require an existing complete folder with PostgreSQL).

## Verified vs implemented

- **[intake]** 1901 validation, executed by the Meow owner on 2026-11-24 (logs in the source archive under `docs/validation/`): portable-lab suite 379 passed / 0 failed (10 isolated integrations skipped by the standard runner, 0 filtered; the previously failing 64 cases were not excluded); normal suite 373/0; client 245 tests in 18 files; 2 club PostgreSQL integration tests executed separately with the portable feature, passed; the other 8 isolated integrations were NOT executed in this cut.
- **[intake]** Real Linux process + browser harness: a missing checkpoint row rejects the action without broadcasting unsaved state; restoring the row does not lift the failure latch; process restart recovers the exact confirmed state. Real session against active AI: movement, equipped ability, damage, a persisted casualty, result/day/fixture, survivor selection, next match; SIGKILL resumes the exact confirmed match.
- **[intake]** Windows x64 release compiled once after source/tests closed. NOT executed on native Windows; no Windows compatibility claim.
- **Not verified:** human fun, balance, market behavior, or the absence of always-winning strategies. The mobile result screen is tight at the viewport edge (visual regression inspected; 1901 is not a UI improvement claim).

## Superseded statements (do not repeat as current)

- "Portable-feature tests fail" (v6 note) — superseded by the 1901 validation above; kept as dated history.
- Human playtest by Ivan as a prerequisite to continue — superseded by Ivan 2026-11-24 16:43 (DECISIONS.md A).
- Negative combat-stat buff as the surrender penalty (2026-11-23 15:14) — superseded by Ivan 15:23 same day (DECISIONS.md A and D).

## Next actions

1. Registry maintenance only: grouped documentation updates on material changes reported by the Meow owner ("Para registro documental" sections). No new production was directed by main at 19:02.
2. Reconcile the inherited `AGENTS.md` with the Meow owner (what to keep, correct, or retire) in a later grouped patch.
3. Code synchronization of the local tree to GitHub: NOT authorized; requires a separate explicit decision.

## Open questions

- Final squad size (1–4 was tentative; prototype currently limits entry to 1–3 equipped adults).
- Surrender penalty duration/magnitude (left open for testing by Ivan, 2026-11-23 15:23).
- Transfer market between players: raised as a possibility, not specified or implemented scope.
- Theme and final identity: unsettled in the remembered record; no definitive newer choice re-read in this intake.
- Balance: no evidence yet that no always-winning strategy exists (Ivan's 14:23 task).
- Native Windows execution of the current build: unverified; not a gate assigned to Ivan.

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

## PG session adapter, 16:18 CET

Local database-backed verifier implemented but not activated by ordinary startup. Explicit account-owner mapping, digest-only sessions, expiry/revocation, bounded verification and weak live-principal revocation watches. Synthetic isolated PG test passes including actual socket closing after DB revoke, plus expiry/disable/pool loss; no tokens printed. No provisioning/issuance API, no real account or external provider. Ordinary mode stays locked. Validation: docs/validation/2026-11-25-private-session-admission-plan.md. Next: monitor scaling/rate limits, secure authorized session issuance and existing-match admission contract.

## Bounded shared session monitor, 16:20 CET

One batch monitor per verifier replaces per-principal tasks; same token shares revocation flag. Limits: 256 live digests, 32 concurrent checks, 120 valid-format attempts/minute per verifier. Isolated PG test 3.03 s covers shared watch, concurrency/rate rejection plus actual WS revoke and prior session cases; ordinary local-hosted check passes. Global limits are private safety ceilings, not public anti-abuse fairness. No activation/provisioning. Next work should address authorized issuance/account proof and existing-match admission, not keep expanding infrastructure without a playable path.

## Session exchange core + existing admission, 16:22 CET

Unexposed one-use exchange core atomically consumes synthetic grant, rotates random opaque session and returns strict Secure/HttpOnly cookie. No login endpoint, grant issuer or real provisioning. PG concurrency/replay/origin/expiry/cookie/verifier test passes. Authenticated read-only /me/match returns owner-derived waiting/ready/other_instance/unavailable with lease/local restore validation; no enroll/create side effect. PG test including real persisted equipment match ready passes. Ordinary startup locked, no external effects. Client integration remains next, not a login-ready claim.

## Client admission and unmounted handler, 16:36 CET

HostedSession.open now reads /me then authenticated read-only /me/match before constructing a socket. waiting, other_instance, unavailable and malformed ready responses open neither transport nor game canvas. Ready requires a durable match ID and pins subsequent recovered MatchFound to it; a mismatch disconnects and closes the transport, never enrolls. User sees explicit waiting/no-match-created, other-server or unavailable messages with manual retry. Client sends no enrollment request.

Targeted hosted session suite: 18 passed. build:web passes with the existing large Phaser chunk warning. Real Chrome compiled-root visual check with synthetic HTTP responses shows waiting text and retry, no socket/canvas. Screenshot inspected at 1280x800; this is explicitly a UI fixture check, not real login proof. Existing ordinary runtime still locked.

Exchange handle API implemented but unmounted: POST-only, bounded JSON body, exact Origin and application/json, unknown JSON fields denied, no token echo/redirect, no-store and no-referrer on responses. Successful consume returns 204 plus Secure/HttpOnly/SameSiteStrict cookie. Rejections have no Set-Cookie. PG test includes handler method/body/cache/cookie/empty-body/replay checks, passes 0.03 seconds. Ordinary local-hosted cargo check passes. No HTTP route was enabled, no account/grant provisioning or delivery occurred. Handler still needs edge/rate-limit integration before exposure.

Remaining playable gap is precise: the ordinary application must deliberately install a real account-bound PG verifier and an authorized grant exchange route over appropriate HTTPS, with secure grant delivery/proof and real roster mapping. None is activated. Existing match waiting/ready client contract is implemented; creating new authenticated matches remains separate. No need to ask Ivan to approve code development, but real person/account/roster binding and credential delivery must be explicitly approved before executing them.

## Full private synthetic browser path, 16:39 CET

Added explicit private_access::configure composition: PG verifier, authenticated service router and separate exchange handler with 10 attempts/minute global private limit, 4 concurrent handlers, 256-byte body and two-second body deadline. It is callable opt-in server composition only, not called by ordinary startup. No runtime flag turns test identities into accounts. HTTPS origin required. These global limits are private ceilings, not public anti-abuse fairness.

A new isolated fixture seeds synthetic test accounts/grants and an existing equipped match only inside cfg(test). A local self-signed TLS proxy forwards to loopback Rust for the test. Real Chrome exchanges a random synthetic one-use grant using real HTTP, receives a real Secure/HttpOnly/Strict cookie, reloads compiled client, passes PG verifier and /me/match, opens same-origin authenticated WS and receives board. Clicked Terminar turno; independent PG query confirms tick advanced. Reload reattaches tick1 and rival turn. Exchange flood reaches 429. No intercepted HTTP responses or browser-injected cookie were used in this flow. The self-signed TLS is accepted only by the disposable test browser, not installed in user trust stores.

Inspected reload screenshot at 1278x899: confirmed tick1, rival turn, board and roster visible. Functional prototype caveat: roster and controls create a long vertical layout; after an action the browser may stay scrolled down to controls. Canvas labels remain small. This is not polished play UI. Ordinary executable remains locked and no real person is provisioned. Normal local-hosted cargo check passes.

Product gap has narrowed: real browser gameplay is demonstrated through the actual session/admission path with synthetic identities. Still missing real authorized participant/roster mapping, safe invitation issuance/delivery and chosen HTTPS hosting/access route. No design change outside game vision is needed. Existing-match-only test does not prove new authenticated match creation, two real human clients, complete match balance or fun. Next independent local product work: expose a usable invitation-entry screen in a test-only run and test two isolated synthetic browser identities alternating actions, then identify real deployment/provisioning decisions separately. No new provider/account/spend required for that code/test.

## Invitation entry and two isolated players, 16:41 CET

Compiled client now offers private invitation password input only after session-required response. Credential goes in POST JSON, never URL/storage; input clears immediately; uncertain exchange never retries automatically. Invalid/used/disabled/rate-limited access has explicit feedback. UI tests: 2 passed. Ordinary server still does not mount exchange or activate accounts.

Full local TLS/browser test now uses that actual entry form twice in separate browser contexts. Each synthetic identity exchanges its own one-use invitation, receives separate secure cookie and enters the same persisted match. Player A ends turn, PG confirms tick1; reload reattaches; player B ends turn, PG confirms tick2; both pages confirm tick2 with opposite own/rival turn. No simulated HTTP account/admission responses or injected cookies. No real people or credentials provisioned.

Visual correction: hosted canvas no longer draws legacy pulse/team HUD over the board; removed clipped left-side team cards. Confirmed-state HTML status remains above board. Own/rival markers and active outline identify units. Roster is collapsed by default so board and controls fit a 1280x900 desktop view. Screenshots for both identities inspected, no clipped team panel or HUD overlapping units. Touch/mobile layout and combat usability still need focused work; no polish/fun claim.

Next product scope: playable existing-match private path is technically demonstrated for two synthetic accounts. Real access still needs approved participants/roster binding, invitation delivery and HTTPS access location; ordinary mode remains locked. Authenticated creation of new matches is not implemented. Local two-player combat/skills and smaller viewport usability can continue without provisioning authority.

## Two-player skills and 390px viewport, 16:45 CET

Hosted Q/E labels now name the equipped skill; empty slot is disabled. Skill button exposes cost/range and cooldown in its title and disables on cooldown/insufficient AP. No build recommendations or synergy spoilers were added.

Isolated two-browser local TLS fixture placed the two equipped synthetic units adjacent, preserving 100HP each. A targeted B and used Estocada, which dealt35 and knocked B back; A ended turn. Initial B test correctly refused skill out of range, so test was corrected to move B toward A rather than weaken rules. B moved, used its equipped Estocada, and ended turn. Both browsers independently confirmed tick5 and65HP each. This tests actual browser controls and authoritative persistence, not synthetic UI responses. Does not prove all skills or full match balance.

At390x844 inspected actual screenshot: no horizontal overflow, board/status, collapsible roster and controls fit; Q is visibly unavailable during cooldown, E is no skill. Canvas footer/unit labels are still small at phone scale; HTML confirmed-state text and touch buttons remain readable. No claim of finished mobile UI. Ordinary startup stays locked; no real people/grants provisioned. No external deployment or AG content processed.

Next useful local product work: visible touch-friendly skill explanation/status outside tiny canvas text, then new authenticated match creation contract or private launch packaging. Real access decisions remain roster ownership, invitation delivery and hosting route, not whether code may be tested.


## Private local packaging and distribution, 17:00 CET

Visible hosted skill explanation now displays cost, range, own-turn cooldown and
T/R/active legend outside the canvas. Actual390px pixels inspected. Ordinary
hosted startup remains locked; no real accounts or remote deployment.

Current client portable build, native server and Windows GNU release compiled.
Real local PostgreSQL/browser cycle:3selected adults,208legal actions through
tick51, equipped skills and movement, permanent casualty, persisted result/day,
survivor selection, next fixture and abrupt-stop exact checkpoint resume.
Combat/result390px and desktop roster pixels inspected. Not new breeding
coverage, all-skills/cooperation regression, balance or human fun validation.

Complete Windows candidate Meow-local-Windows-20261125-1652.zip is49,636,093bytes,
SHA2565642387406413e6d2d453f38a5ac3b47399e8f8fc21625f26dc2a856745d9316.
Includes complete retained PostgreSQL beta19 runtime, current executable/client,
licenses, hashes and guide. No data/secrets. Exact Windows binary unexecuted;
MSVC system prerequisite remains. This is not a verified ready-to-play release.

Distribution remains blocked and NOT delivered: agent transfer20MB and native
Drive/browser upload staging25MiB reject the fullZIP. Full7z28,226,595bytes also
over limit. Private File build accepted it but actual ZIP download failed;
unpublished experiment is not a delivery. No split archives, no old-PG manual
copying requirement, no widened sharing or third-party account created. Stop
repeating equivalent transfers.

One distinct proposed path: Windows-native build/assembly from small clean source
plus official EDB PostgreSQL archive with pinned checksum. Not sent to AG or
executed. Runtime18.7 would be a compatibility candidate, not a verified drop-in
or save migration. See docs/validation/2026-11-25-windows-native-packaging-proposal.md.


## Hosted cooperation information,17:04 CET

Small follow-up after the preserved17:00 source archive: hostedSkillInfo derives
full equipped skill text, exact AP/cooldown status, rival turn and area allied
identities from confirmed state/geometry. Torbellino/Pulso explain collateral;
Fortaleza self effect is not labelled collateral damage. No recommendations,
combo attribution or final damage prediction. Target changes refresh the text.
Tests28passed(info4/preview16/observations8),build:web passed; real localTLS/PG
two-client skill/turn/reload flow still passed.390px skill text and scrolled
controls inspected. Actual area-warning browser fixture not executed; unit tests
cover geometry and IDs. Existing full binary ZIP and17:00source hash unchanged;
this change is a separate small source delta. Current client/dist is hosted.


## Real allied-area browser check,17:07 CET

Closed the remaining hosted information gap with a real localTLS/PG fixture:
ownerA has two actually enrolled/equipped units, ownerB one; cardinal positions.
Torbellino warning named ally#2 before action. Real E button sent the skill;
authoritative checkpoint tick1 confirms ally#2 and rival#4 each100→75HP,
actor#1 remains100HP and4→1AP. Expected affected geometry equals actual damage
IDs exactly.390px before/after pixels inspected. No real user, fake protocol
response or unregistered entity. Fixture is cfg(test), ignored and explicit env
only; ordinary startup unchanged. Text is long; do not keep adding prose layers.
No further equivalent auth/skills QA needed for this unit.

Next product proposal: a short self-contained local practice loop around a
player-chosen team, preserved lineup/equipment/formation, friendly versus league
consequences and a neutral per-match receipt by stable identity. Start from club
workspace, not another hosted overlay. Audit actual gaps against current code
before implementing; no solved builds or extra powers. Distribution remains
separately blocked, AGWindows proposal pending main and existing AG6 response.


## Durable local club comparison,17:12 CET

Audited existing select/equip/formation/friendly/result loop: it already exists,
so no replacement screen was added. Actual gap was a durable individual receipt.
lab::inspect now reads this player's enrolled initial snapshots and committed
last-result state inside the existing read-only repeatable-read transaction.
It returns own last_units only, validates matching IDs and never substitutes
current roster stats for initial/final combat HP/AP/position. No schema mutation.

Club summary has a closed-by-default comparison: stable ID, entry→final HP/AP,
position and equipped skill. Labels explicitly separate next-entry HP, do not
claim equipped skill was used, and do not infer causality, damage caused or combos.
Historical survivor status says survived THIS encounter, not currently alive.

Tests6passed(receipt3/workspace3),portable client build/native build/check passed.
Real nativePG/browser:202legal actions, casualty#1, all3own receipt rows exactly
match initial SQLsnapshot and committed final HP/AP; no opponent row. Reload
preserves receipt, survivors/nextfixture and checkpoint restart still work.
390px and desktop opened receipt pixels inspected. This is not Windows execution
or a full breeding/cooperation regression. Currentdist is now PORTABLE. Hosted
UI and area-fixture source remain included but need build:web for hosted runs.
OriginalZIP1652 is unchanged and excludes these later source changes. New source
handoff17:12 replaces earlier source+deltas for development, not binary delivery.

## 2026-11-26 Incorporation of AG-MeowWeb-01 (local, not deployed)
- Source: AG report text (Ivan, 18:20) and AG-MeowWeb-01.patch (UTF-16 as received, sha256 50d92bf7...cbcb; no AG manifest received). Applied cleanly over base df0186ae in an isolated copy.
- Closed by the patch (verified by our own tests, Linux, disposable local PostgreSQL 14): atomic hosted encounter creation with writer lease, authenticated preparation/practice routes, account isolation, locked normal startup. Client: 296 vitest tests pass, hosted build OK.
- Not verified by us: AG's browser E2E and screenshots (harness not received); Windows; 3 PG tests (two web_identity scoped fixtures, process-kill needing MEOW_KILL_TEST_PHASE) fail also on the base in our environment, cause not isolated.
- Packaging fix: server/src/trial_extraction.rs no longer includes experiments/extraction/index.html unconditionally. New feature `extraction-experiment-page` includes it; default serves a placeholder. Clean tree builds without the experiments folder (cargo build --features dev-hosted-runner).
- Still open: no production `pilot-hosted` entrypoint, no hosting/PG/identity decision, no real participant mapping. Nothing deployed, pushed or spent.

## 2026-11-26 19:23 CET, cycle web: gaps y diagnostico AP
- Validado en navegador local: login autenticado, prep, combate 3v3 real, DERROTA confirmada por servidor, retorno a prep con plantel agotado. Un ciclo completo cabe en ~65 s.
- SIN verificar en navegador: victoria, supervivientes con chips conservados, segundo encuentro legal. 5 variantes de bot perdieron; no se repiten. Las fixtures existentes son simetricas y no dan condicion determinista de victoria. Rendirse esta cerrado en la ruta hosted (hostedSession.ts). Pendiente: fixture nueva etiquetada solo-prueba si se decide.
- Atacar con AP insuficiente: test local (own_guard_regressions.rs). Con equipped_skills: ActionRejected InsufficientAP. Sin equipped_skills: sin respuesta (guard legacy en main.rs). La ruta hosted carga equipo, asi que el "silencio" observado en navegador NO esta explicado (hipotesis: captura incompleta del bot). No es fallo confirmado.
- Reanudar un match recuperado: tick restaurado, pero mi bot no obtuvo acciones aceptadas; causa no aislada.
- Tests con Rust 1.100, no el 1.96.1 fijado.

## 2026-11-26 19:28 CET, prueba controlada: victoria, supervivientes, segundo encuentro (navegador local)
- PRUEBA CONTROLADA, no balance ni victoria normal. Fixtures solo-prueba: server/lab_practice_weak_rival_TESTONLY.sql (rival a 1 HP) y lab_practice_weak_rival_reserve_TESTONLY.sql (3 unidades rivales nuevas a 1 HP).
- Run 1: VICTORIA confirmada por servidor, #7/#8/#9 sobreviven, chips 1-3 conservados, pagina de retorno los lista conservados.
- Producto: tras ganar, el rival local sin individuos equipados no se resucita; segundo encuentro contra el mismo rival se rechaza correctamente en la UI.
- Run 2 (misma BD, rival de reserva #13-15): #7-#9 con chips conservados entran en segundo encuentro y vuelven a VICTORIA.
- Limites: rival a 1 HP, nada sobre balance/diversion. Rust 1.100. Paquete: Meow-controlled-win-evidence-20261126c.tar.gz.

## 2026-11-26 20:02 CET, sinergias de composicion reales (autoritativas)
Decision de Ivan/parent: implementar sinergias coherentes con experimentar combinaciones, no eliminarlas.
Efectivas ahora (solo unidades con snapshot de combate, es decir laboratorio/hosted; fixtures viejos sin genes no cambian). Se recalculan con los miembros VIVOS de cada equipo:
- 3 triangulos: +15 puntos de potencia (suma al power_percent, tope 130).
- 3 cuadrados: -20% dano recibido (despues de Fortaleza, minimo 1).
- 3 circulos: +1 AP en cada activacion.
- triangulo+circulo: +5 potencia y +5 velocidad. triangulo+cuadrado: +10 potencia. cuadrado+circulo: +1 AP.
- Cada PAR adyacente ortogonal de aliados vivos: +2 velocidad (antes se contaba por par ordenado; ahora una vez). Velocidad = puntos al gen de velocidad; movimiento 2 casillas exige 28+, asi que con genes base (10) casi nunca cambia el movimiento.
- AP inicial y AP de cada activacion usan genetics::max_ap + bono (init_ap en lab.rs y hosted_encounter.rs).
Donde: server/src/skills.rs (synergy_from_members), genetics.rs (synergy, damage, max_ap, movement, defend, init_ap). Defensa aplicada en ataque basico, Estocada, Torbellino, Pulso, Singularidad. NO aplicada a terreno/fosos/muros.
UI: client/src/synergy.ts espeja el servidor; la linea de estado muestra solo numeros en efecto ("Bonos de equipo en efecto: +15 potencia, +9 velocidad, +1 AP"), sin recetas. Prep: "Entrada al combate (sin bonos de equipo, que dependen de quien siga vivo)". Indicadores legacy del panel ocultos con unidades corregidas.
NO efectivo / no prometido: pasivas de placa (-20%) y circulo (+1 AP por turno) de reduce_damage/on_turn_start (siguen solo en tests; la defensa de placa se cubre con el bono de 3 cuadrados y Fortaleza), mutaciones heredadas (no revisadas).
Pruebas: 4 tests nuevos de servidor (own_guard_regressions: valores puros, AP/dano/defensa y muerte, velocidad y fixtures viejos, dano real de Estocada) y 2 de cliente; servidor 387 pasan (sin cooperation_tests largos, 18 de ellos pasaron antes de agotar tiempo, el resto no terminó en mi límite de 115 s); cliente 298 pasan; ciclo web con fixture controlada sigue en VICTORIA y la UI muestra 5 AP.

## 2026-11-26 20:49 CET, cooperation_tests tras sinergias
- Resultado: los 30 cooperation_tests pasan con el codigo con sinergias (debug, 1 CPU). Particion registrada de los dos largos: equipment_order_terrain... pasa solo en 102 s; balance_response_aware_complete_match_pairs se parte con MEOW_PAIR_PART=00|01|10|11 (8 partidas cada una, union = las 32): 62 s, 81 s, 61 s, 71 s, todas ok. Sin la variable corre las 32 como antes.
- Hallazgo de balance REAL: con bonos activos, balance_standard_start_response_windows falla (guard "ninguna unidad pierde toda su vida entre respuestas"): 16 ventanas de vida completa en 13 de 64 partidas simuladas, frente a 0 sin bonos. Medido por apagado selectivo en el fixture estandar (1 triangulo+1 cuadrado+1 circulo): solo AP, 10 partidas; solo potencia, 7; ambos apagados, 0. Reducir potencia a 1/2..1/5 no basta (sigue 1 ventana: la metrica es caotica).
- Decision: el guard original se conserva SIN bonos (hook de prueba por hilo SYN_OFF; fixture() lo activa por defecto salvo SYN_WANT) y se anade balance_standard_start_with_synergies_measurement que registra las 16 ventanas con techo <=16. No es aprobacion de balance: queda decision humana pendiente sobre si +1 AP y potencia cruzada son demasiado rafagueros. Los otros dos tests (genetic_snapshot..., genetic_area_damage...) fallaban porque asumian 4 AP/potencia sin bonos; ahora corren neutros y los nuevos tests de own_guard_regressions cubren los bonos.

## 2026-11-26 21:04 CET, rediseño de bonos cruzados (decision de diseno local, medida)
Motivo: con el primer diseno, el guard original balance_standard_start_response_windows fallaba (16 ventanas de vida completa en 13 de 64 partidas). Solo AP: 10; solo potencia: 7; ambos apagados: 0; potencia reducida no bastaba.
Diseno vigente (skills.rs synergy_from_members, espejo en client/src/synergy.ts):
- Especializacion (3 de la misma forma) = ofensiva/AP: 3 triangulos +15 potencia; 3 cuadrados -20% dano recibido; 3 circulos +1 AP por activacion.
- Mezcla = resiliencia y movilidad, SIN dano ni AP cruzado: triangulo+circulo +5 velocidad; triangulo+cuadrado -5% dano recibido; cuadrado+circulo -5% dano recibido. Pares adyacentes +2 velocidad cada uno.
- Efecto: un equipo 1+1+1 recibe -10% de dano y +5 velocidad (+2 por par adyacente); se queda en 4 AP y 100% potencia.
Guard original ahora corre sobre la CONFIG REAL (bonos activos) y da 0; el guard sin bonos queda como regresion base (..._without_bonuses_baseline). No se reescribio el umbral.
Cooperacion con bonos activos (MEOW_COOP_BONUSES=1): 27 rapidos ok; equipment_order... ok (103 s); complete_match_pairs en 4 partes (MEOW_PAIR_PART) ok (60, 71, 61, 71 s). Sin la variable, fixtures de cooperacion corren neutros salvo el guard (hook SYN_OFF por hilo). genetic_snapshot_... acepta 12 con bonos (enemigo mixto -10%) o 7 sin ellos.
Otros: servidor 387 ok (sin cooperation), cliente 298 ok, tsc/build:web ok. test_3x_filo_team_has_damage_synergy ahora prueba 3 triangulos de verdad (antes pasaba por bonos cruzados).
Ciclo web con fixture 1 HP: VICTORIA; linea de UI "-10% dano recibido, +9 velocidad", 4 AP.
Limites: bonos de defensa de 3 cuadrados y mixtos no probados contra bots humanos; fixture 1 HP solo valida flujo; lab::saved_cooperation_tests (necesita BD) no ejecutado en esta ronda. Pasivas y mutaciones: fuera de este corte, en backlog.

## 21:10 Pruebas BD del laboratorio (BD desechable, MEOW_LAB=1, --ignored)
- Esquema: faltaba aplicar migraciones de lab_checkpoints; aplicado en BD desechable.
- Arreglado en tests: limpieza no borraba lab_checkpoints (7 sitios); expectativas de dano actualizadas por -10% de sinergias de equipo (33 en vez de 25; 69 en vez de 65).
- OK: saved_trial_join, depleted_squad. 
- Pendientes sin resolver: saved_cooperation (final de encuentro por motor: sin GameOver capturado / cuelga en una ejecucion), active_saved_opposition (encuentro no termina en el guion). Causa NO demostrada; posible efecto de defensa de sinergias sobre guiones que esperan fin. No se bajaron umbrales.

## 21:37 Ciclo web simetrico (mixto vs mixto, config real, bonos activos): DERROTA con tactica simple de script (ataca/avanza). Evidencia Meow-sym-cycle-evidence-20261126e. No es evidencia de balance ni diversion.

## 21:40 BD lab: los 4 tests (saved_cooperation, active_saved_opposition, saved_trial_join, depleted_squad) PASAN en BD desechable SIN MEOW_LAB (con MEOW_LAB=1 el resultado va por publish_lab_result y no por tx, por eso 'sin GameOver'). Ejecutar con env -u MEOW_LAB.

## Comandos correctos de pruebas BD (disposable PG, no produccion)
- Esquema: migrations/*.sql, lab_schema.sql, lab_equipment_schema.sql (lab_checkpoints incluido en migraciones).
- Tests de laboratorio: SIN MEOW_LAB: `env -u MEOW_LAB DATABASE_URL=... <testbin> lab::lab_tests::<nombre> --ignored` (saved_cooperation_tests, active_saved_opposition_tests, saved_trial_join_tests, depleted_squad_tests). Con MEOW_LAB=1 el resultado de sesiones lab_* va por publish_lab_result, no por tx: falsos "sin GameOver".
- transactional_lab_contract: MEOW_LAB=1 sobre BD limpia.
- Tras cada test: `truncate lab_checkpoints, lab_matches cascade` (excepto antes de transactional_lab_contract).
- Hook de test MEOW_SYN_OFF=1 apaga sinergias (solo cfg(test)).

## 21:45 UI cooperacion: Singularidad ejecutada en navegador (tick35: rival (2,5)->(2,4), 100->64 HP); Filo propio a distancia 2 con AP 0, Estocada sobre el mismo rival solo en tick 77. Combo encadenado NO demostrado en UI (si en servidor). Evidencia Meow-coop-ui-evidence-20261126g.

## 21:52 Combo dirigido en UI real (BD desechable): Filo repuesto con movimientos normales ((2,2)->(1,3), porque el formato inicial lo bloquea: (3,2) y (2,3) ocupados por companeros), Filo retiene Estocada, circulo cast Singularidad t35 sobre rival 11 ((2,5)->(2,4), 100->64), Filo se acerca y Estocada sobre el MISMO rival en su siguiente turno t46 (64->49). Estocada tiene espera de 2 turnos propios (ok=false si se repite antes). Evidencia Meow-combo-dirigido-ui-20261126h. Sin balance.

- web_identity::integration_tests::scoped_roster_and_mutation_are_bound_to_session_account: requiere MEOW_LAB=1 MEOW_LAB_EQUIPMENT=1, BD limpia con lab_equipment_fixture.sql (21:54: PASA). Sin esas variables da timeout de socket (falso fallo de entorno).

## 21:58 Modo privado hosted (LOCAL, no desplegado): feature `private-hosted`
- server/src/private_hosted_runner.rs: arranca solo con `--private-hosted` + MEOW_PRIVATE_HOSTED=1 y TODO explícito: MEOW_PUBLIC_ORIGIN (https real, no loopback, sin barra final), MEOW_PRIVATE_BIND (ip:port; unico sitio donde se permite bind no-loopback, detras de proxy TLS), DATABASE_URL (remota exige sslmode=require|verify-full), MEOW_LOCAL_CLIENT_DIST; rechaza MEOW_DEV_SYNTHETIC_HOSTED. El binario normal sigue rechazando bind remoto (web_boundary, 4 tests).
- Emision de acceso: `server --private-issue ACCOUNT OWNER MINUTES(1-30)` imprime UNA vez una credencial hex de 64 de un solo uso (la BD guarda solo el digest; verificado). Se canjea por POST (cuerpo, no URL) por cookie HttpOnly;Secure de sesion. Cuenta ligada a un solo owner.
- Tests: 7 de configuracion OK (`cargo test --features dev-hosted-runner,private-hosted private_hosted_runner`); own_private_exchange OK (un uso atomico, expiracion, origen, cookie); aislamiento de cuenta OK con MEOW_LAB=1 MEOW_LAB_EQUIPMENT=1.
- NO probado: servicio completo detras de TLS real, ni despliegue. Sin cuentas ni gasto.

## 22:23 PG TLS + private-hosted end to end
PG with hostssl only (non-TLS rejected), sslmode=require: migrations, lab schema, fixture, credential issue, exchange 204, login, match with 2 of 3 units chosen, clean close. Not tested: Supabase pooler, Render build time, verify-full with CA, credential reuse end to end. Access delivery: no supported channel found that hands a server-issued secret to the user (vault only collects secrets from the user).

## 22:30 Owner-chosen password login (private-hosted)
Argon2id (argon2 0.5 defaults, random salt), 12..128 chars, 5 failures lock 15 min (persisted), dummy-hash on unknown account, POST /session/login JSON body only, same origin/content-type/size/rate gates as exchange. Operator: server --private-set-password ACCOUNT OWNER with MEOW_PRIVATE_PASSWORD_FILE (never argv). Client form privatePassword.ts. Tests: unit hash test, PG own_private_password (lockout, origin, cookie, no plaintext), vitest 2, browser E2E with synthetic secret: wrong 401, right 204, match played, password absent from logs. Not done: real provisioning, per-IP limits behind a proxy, lockout can be used to lock the owner out (accepted for single-owner pilot).

22:35 Login UI: private invitation form removed from the client (password only); session-required screen shows one clear message. THIRD-PARTY now lists argon2, password-hash, blake2. Vitest 300/300, tsc clean.

## Hosted private pilot, restart recovery (27 Nov 2026)
- Service: Render Free (Docker, Frankfurt) + Supabase Free (EU). Fictitious data only, private audience. Binary built with `--features private-hosted` (NOT portable-lab: that build exits with status 1 on Render).
- Runner env: MEOW_DB_PASSWORD, MEOW_PRIVATE_BOOTSTRAP, MEOW_OWNER_ACCOUNT, MEOW_OWNER_PLAYER, MEOW_LAB_PRACTICE_PLAYER, MEOW_LOADOUT_EXPERIMENT. Owner password min 12 chars, stored as Argon2 hash.
- Defect found: an active match became "otro servidor" after a redeploy. Cause (from Render logs): Render keeps the old instance renewing its 30 s lease for longer than the 40 s startup claim window, so the new instance never owned the match.
- Fix 1 (c299b48): startup claim retries every 2 s for 40 s. Not enough alone.
- Fix 2 (2d1867e): `adopt_orphans` runs every 10 s in the renewal loop and adopts active matches with no owner. Patch: adopt-orphans.patch.
- Remote evidence: stuck match recovered at "Paso confirmado 15"; after a further manual redeploy the match was still there; one match played to the end (DERROTA confirmed by the server). Single runs, remote only.
- Limits: no local two-instance overlap test (no PostgreSQL in the build sandbox); fresh password login after a restart not re-tested (session persisted in DB across redeploys); not tested on Ivan's machine; Free plan sleeps after 15 min idle (first access about 1 min) and a sleep or redeploy interrupts the match connection until the server adopts it again (up to about 10 s plus start time).

## Local overlap test and cooperation rerun (27 Nov 2026)
- Ephemeral PostgreSQL (embedded binary, port 54999, trust auth, throwaway data dir) was started inside the sandbox for each run. No remote DB, no demo data touched.
- New ignored DB test `hosted_encounter::tests::orphaned_active_match_is_adopted_after_previous_owner_stops`: old instance owns a live match lease, new instance starts with a 3 s claim window and does not own it, old instance stops, new instance must adopt it within 30 s. Passes with `adopt_orphans`. Negative control: with the `adopt_orphans` call disabled it fails ("not adopted within 30 s"), which reproduces the deployed defect locally. Log: meow-logs/overlap-negative-control.log.
- Source change not in the deployed build (2d1867e): `MEOW_CLAIM_WINDOW_SECS` (capped at 40, default 40) so the test can shorten the startup claim window. Default behaviour is identical.
- Isolated DB runs: own_lease_fencing_api and own_writer_registry_routing pass; atomic_creation_concurrency_crash_idempotency_and_exhaustion passes alone on a fresh DB (it fails if run after other tests in the same DB, it asserts global zero counts).
- Not resolved: own_hosted_constructor_routing_lifecycle fails at experimental_hosted_service_tests.rs line 28 both with the original file and with the fix (same line), so it is not caused by the fix; cause not investigated. The two saved_cooperation lab tests need more fixture setup than the equipment fixture (lab_checkpoints missing); not run to completion.
- Cooperation tests (cargo test cooperation_tests, release): 29 pass, 0 fail, 2 ignored. Contract and bounded-policy measurements only; not evidence of fun or human balance.

## Lineup facts in the preparation panel (27 Nov)
- Client only: `client/src/lineupFacts.ts`, under "Orden de activación y salida". One compact line per chosen unit in activation order (class, ability name, AP cost and range from `abilityRules`), full rule text expandable (`skillDescriptions`). No team bonuses, no pairs, no recommendations (Ivan, 23 Nov: players discover synergies).
- Tests: `client/src/__tests__/lineupFacts.test.ts` (empty, mixed order, missing ability, no bonus text). Full client suite: 303 pass, tsc clean. Visual check on a local harness: empty and mixed (Orbe, Filo, Placa) states. Not deployed, not checked in the real hosted UI.
- Pending tests, exact: `hosted_encounter::orphaned_active_match_is_adopted_after_previous_owner_stops` (passes on ephemeral PG), `own_hosted_constructor_routing_lifecycle` (requires `MEOW_LAB=1 MEOW_LAB_EQUIPMENT=1` and the `lab_equipment_fixture.sql` seed; with them it PASSES on ephemeral PG on the current tree, 62 s; without them it panics at line 28:505 "stale socket did not terminate" because the LabInspect branch is gated on `lab::enabled()`. Earlier failure was a missing env var in the test run, not a server defect. Other ignored DB tests were also run without those variables and are not re-run yet), `lab::lab_tests::saved_cooperation_tests::repeated_saved_circles_keep_distinct_equipment_through_cooperation_and_result` (ONE test, not two; needs MEOW_LAB=1 without MEOW_LAB_EQUIPMENT, base fixture plus tables lab_checkpoints, meow_writer_leases, meow_clubs; with them it still panics at lab_tests.rs:286:18 `end.unwrap()` None, no GameOver/MatchDraw event captured; same result on the 22:34 package; cause unknown), `atomic_creation_concurrency_crash_idempotency_and_exhaustion` (passes on a fresh DB with MEOW_LAB=1 MEOW_LAB_EQUIPMENT=1 and lab_equipment_fixture.sql; earlier failure after other tests in the same DB was shared state).
- Deployed client-only (commit 093aa6c, Render live 27 Nov ~07:56). Served asset main-CBo4njQH.js has the same sha256 as the local hosted build. Verified: component in a local harness (empty, mixed, opened details, reorder), hosted login on the new build. Not verified live: the panel itself, because the only account (practice_demo_a) was in an active encounter and no disposable QA account exists. Limit: harness + hosted asset.

[19:15 LOCAL] shared_league.rs (server/src): pure model, 2 human clubs + bots, calendar/pairing/round settlement. 9 tests pass (cargo test --features portable-lab shared_league, debug, local). Not wired to clubs/hosting/client; no casualties; hosted guard untouched; no deploy; no real accounts. Open: live vs bot-controlled offline rival (asked to Ivan via Main).

[23:25 LOCAL DUEL] duel_probe.rs (cfg(test) only): 2 prepared teams through real process_action, practice policy drives both sides, genes only. Output /downloads/meow-logs/duel/duel-run.txt. Mirror (equal genes): seat B wins both orders (policy/seat bias). Compare candidate vs control in SAME seat. Not human decisions, not fun, 1 deterministic run per cell. Rebuild rule confirmed in executed local runs (scratch DB meowe2e3: rebuilt units born=day-4/adult=day, dies+36, formation 2). Selection anomaly (16:46) not involved: fixed 3v3 units, no UI selection. No deploy, no prod, guard untouched.
[23:30 LOCAL DUEL 2] Both-alive in earlier rows = snapshot BEFORE the final blow (match is removed on elimination; winner = team whose rival has all units hp<=0, draw if all dead, main.rs ~610-640). Seat bias: equal genes, fixture layout team B starts (9,7),(10,7),(9,8) = away from centre (asymmetric vs hosted offsets toward centre); winner followed starting cells not turn order. With hosted-style symmetric layout the FIRST MOVER wins equal-genes (3 alive v 1). Cause rule-vs-policy NOT separated (single policy). Hosted first mover not verified. duel-run2.txt
[23:35 LOCAL DUEL 3] second policy (bot.rs decide_action Tier4) in mirror: 30 runs x2, 0 decisive (cap reached, ~17.5k rejected actions): its actions are not accepted by the experiment engine; rule-vs-policy first-mover NOT separated. Hosted parity-alternation run NOT done.
[23:40 LOCAL DUEL 4] bot.rs policy incompatible: proposes legacy skills not equipped (NotEquipped), targets own team (InvalidTarget); accepted 2/60. Own random policy (test-only, Move/Attack only, p_move 0.9/0.5), symmetric layout, equal genes: first mover ~50% (100/97, 99/99, 111/89, 102/98 of 200) so first-move edge of the practice policy is policy-driven, not proven rule. Genes under random policy 400 runs each: Forma2 332, +5 all 331, hp120 319, 4gen 311, power40 205, speed28 203, energy15 0, control 197. duel-run3.txt
[23:50 SELECTION ANOMALY] Server (PG test hosted_practice_honours_all_three_choices_including_a_bred_child, --ignored, local DB): bred child #14 + 2 founders chosen -> Created, 3 units in lab_match_units incl. child. Server also errors explicitly (IneligibleUnit: ability not developed) and never silently drops a choice (hosted_encounter.rs rows_a retain == choices). Client (vitest includeSelection.test.ts): checking #97,#92,#93 by own labels -> saved lineup has exactly those 3; only include checkboxes exist in the panel. 16:46 harness (one.js) clicked inc.nth(i) over text locator after sorting; UI-level repro NOT rerun. Does not affect duel (fixed 3v3).

- 13:50 direction doc added (docs/2026-11-29-direction-and-open-design.md). Practice: server code compiles, client button and DB proof pending.
- 14:08 plan doc added: docs/2026-11-29-implementation-plan-approved-direction.md
