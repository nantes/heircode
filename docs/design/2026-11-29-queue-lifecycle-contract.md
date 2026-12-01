# Queue lifecycle contract (local demo, nothing deployed; all numbers experimental)

States per user: not_queued, waiting, pair_found (reservation, no match started), rival_left (told once), no_rival_now (told once, entry dropped), disconnected (told once, entry dropped).
Rules (queue_service.rs, one lock, atomic):
- Join is idempotent: an already queued/paired user keeps position and reservation.
- Poll is a heartbeat and is idempotent. A user is in at most one pair; a reserved member is never taken by a third player.
- Cancel at any time, including after pair_found. The rival is told once (rival_left), keeps its join time and is matched again.
- A paired member without heartbeat past the presence timeout is dropped (disconnected for them, rival_left for the other).
- No-rival timeout applies only to unpaired waiting users.
Integration with the match-lifecycle track (not done): on pair_found the real start must (1) take the reservation, (2) pass its participant-rival guard/lifecycle, (3) remove both from the queue, (4) call rating_store::apply per participant keyed by match id on settlement. Until then the service only reports.
Out of scope here: persistence/multi-instance, rematch-abuse rule, final timeouts/windows.
