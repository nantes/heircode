# Private session and admission, 25 November 2026

## Current facts

The integrated local-hosted mode is loopback-only. It serves compiled client files and requires an AccountSessionVerifier, but its ordinary startup has no implementation and rejects everyone. Lab players are roster owners, not authenticated accounts. No password, email, provider subject, consent or account-to-roster identity binding exists in the current schema. A player ID must never become a login credential.

## Local work that needs no external provider

Implement a database-backed opaque-session verifier as a separate module. Store only a cryptographic digest of a high-entropy bearer token, account ID, expiry, revocation timestamp and schema version. Bind accounts to roster owners through an explicit unique mapping, not matching display names. Verify expiry/revocation on every HTTP request. Preserve server-side socket revocation checks; returning a fresh in-memory principal for every request alone does not revoke existing sockets.

Issuance must remain a separate operator-controlled path and must not be an HTTP endpoint accepting a player ID or an environment-provided known token. An implementation and CLI validation can be built without creating any real account or credential. Provisioning real accounts, assigning an existing roster and disclosing the resulting login material require their own explicit owner authority. Never emit session tokens in logs, archives, screenshots or build artifacts. Treat persistent credential collection through approved secret storage, not chat.

A one-use enrollment link can eventually exchange a short-lived credential for an HttpOnly, SameSite=Strict cookie. Production cookie must be Secure. Loopback testing requires a clearly separate local transport policy; never silently weaken hosted cookies to make localhost work. Check exact Origin, prevent replay with atomic consume, rotate session on exchange and offer logout/revoke. Rate limiting, audit-safe logging, TTL and cleanup are part of the implementation, not later polish.

No identity provider is technically required to build this private session adapter, but real identity proof and permission to bind people to accounts still are. Do not label operator-issued invitations as a real external identity verifier or use fixture authentication as a shortcut.

## Admission contract

First stage is existing-match-only: an authenticated account can inspect its roster and reattach only an active persisted match belonging to its mapped roster owner, served by the current lease holder. No browser-controlled account or owner parameter. Unknown owner, no match, wrong instance and expired session return distinct internal states without disclosing other players. Client can show a waiting state, never enroll silently.

Second stage requires a separate authenticated match-creation transaction: validate owner's selected roster, lock individuals, create match/enrollment/checkpoint, acquire writer authority before exposure and return a durable match ID. Legacy TrialJoin/queue enrollment must not be enabled as a substitute. Existing match creation is therefore independent work after session verification, not a choice of external provider.

## Next bounded implementation

1. Typed account-to-owner mapping and session-verifier schema, no provisioning execution.
2. PG-backed verifier and socket revocation monitor tested with synthetic accounts only inside ignored isolated tests.
3. Private ordinary runtime remains locked until a real provisioning route is explicitly authorized and securely completed.
4. Existing-match-only waiting/reattach contract, no new-match mutation.

External decisions are deferred until real activation is requested: whose accounts, which roster belongs to each person, login channel and external provider if desired, hosting audience and operating budget. None blocks implementing the local adapter and its tests. No spend or provider activation is required for that implementation.

## Implemented local verifier, 16:18 CET

Added pg_session_verifier.rs and direct sha2 0.10.9 dependency (already present transitively). Explicit migration creates unique account-to-roster-owner mapping and digest-only session table with expiry/revocation/version. Ordinary startup does not migrate, instantiate or activate this adapter automatically and remains locked. No provisioning or token issuance API exists. Tests alone insert synthetic accounts and random throwaway tokens into disposable PG, never emitting tokens.

Verifier rejects malformed/unknown tokens, joins explicit account mapping, caps principal TTL at 24 hours and uses two-second query deadlines. Live principals hold a weak revocation watch that checks once a second and fails closed on DB error, account disable, session revoke/expiry or mapping change. Dropped principals stop their watch. This is bounded periodic revocation, not instantaneous revocation or a production-scaled shared monitor. Worst normal detection is interval plus query timeout, then existing socket lifetime check.

New isolated PG test passed in 3.05 seconds: mapped account resolution, identity/unknown token denial, expiry, revoke, disabled account, existing real WebSocket termination after DB revocation, live principal invalidation and closed-pool failclosed. Wire-format unit passed; ordinary local-hosted cargo check passed. This does not repeat prior lifecycle/client QA and is not an end-to-end login proof.

Remaining: shared monitor/rate limiting and expiry-shortening policy, real provisioning/credential exchange with explicit authority, secure cookies and account identity proof, then existing-match admission. Do not activate the adapter by passing credentials through environment or chat. No real accounts created or provider activated.

## Consolidated bounded monitor, 16:20 CET

Replaced per-principal tasks with one weakly owned monitor per PgSessionVerifier. One batch query per second covers up to 256 active session digests. Same session principals share a revocation flag, while their own expiry remains bounded. Dropped principals are removed; dropping the verifier invalidates remaining watched principals. Batch failure invalidates the queried watches, without touching digests registered after the batch snapshot.

Verification limits are conservative local safety ceilings: 32 concurrent DB checks and 120 format-valid attempts per rolling minute per verifier. Above limit fails closed; these limits are not a fair public anti-abuse design and an unauthenticated caller could exhaust the global budget. Do not expose publicly without an edge/client-aware limiter. Raw tokens are never retained by the monitor, only digests and account-owner mapping. Capacity of 256 fails closed rather than silently accepting unmonitored sessions; cap branch is implemented but not separately load-tested.

Isolated PG test passes in 3.03 seconds after refactor, including same-token principals sharing one watch, concurrency rejection, rate-budget rejection, real WS close on DB revoke, expiry/disable and DB loss. Ordinary local-hosted cargo check passes. No previous client/lifecycle QA repeated. Ordinary startup remains locked, adapter is not instantiated and no real account is provisioned.

Next playable-cut gap is not more monitoring: secure authorized session issuance and account ownership proof, followed by authenticated existing-match admission. The local adapter is now bounded enough for a private integration test, not a public login system. Any future exposure must review rate-limit fairness and recovery policy.

## Local exchange core and read-only admission, 16:22 CET

Implemented private_session_exchange.rs as an unexposed core API, not a login endpoint or provisioning command. It consumes an already-existing one-use grant atomically in the same transaction that writes a new random session digest. Credential and session differ; OsRng supplies 32 random bytes for the session. Exact Origin and HTTPS expected-origin policy precede any consume. Returned cookie is HttpOnly, Secure, SameSite=Strict, Path=/, Max-Age=3600. The result has no Debug/serialization/token accessor, only a consuming Set-Cookie method. No real grant issuance or credential disclosure occurred. No URL carries a session token.

Synthetic PG test passed in 0.02 seconds: two concurrent exchanges produce exactly one session, replay fails, wrong origin and HTTP fail before consume, expired grant fails, cookie flags verified and issued session resolves through PG verifier. Deadline/commit loss is explicitly uncertain and must not auto-replay. HTTP handler, logout route, CSRF/rate-limit integration and real enrollment remain unimplemented. This is not login ready.

Implemented authenticated read-only /me/match contract: waiting, ready with own durable match ID, other_instance, unavailable. It never creates/enrolls, derives owner only from verified principal, checks PG active ownership, current lease and restored local membership. Multiple active matches fail closed. Synthetic PG admission test passed in 0.03 seconds including waiting, wrong instance, unrestored refusal, unrelated owner isolation, real persisted equipment match ready and DB loss. Ordinary local-hosted check passes. Startup still locked and does not activate PG verifier/exchange.

No extra Ivan authority is needed for implementing these modules and synthetic tests. Authority will be needed only when creating a real account/grant, assigning a real roster to a person, delivering a credential or exposing beyond loopback. Proposed minimum future decision: which named participant should own which existing roster, and approval to issue that person one expiring private invitation through a chosen secure route. Not asking now because no real provisioning action is in flight.

Next independent unit: client read-only waiting/ready use of /me/match and synthetic integration test that verifies no silent enrollment; then unexposed HTTP exchange handler contract tests without enabling the route in ordinary startup. Keep missing identity proof and secure grant delivery explicit.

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
