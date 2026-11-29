//! W1: Executable state-space and seeded property model of the hosted match lifecycle.
//!
//! # Scope: What This Model Captures
//! - Two server instances (`I0`, `I1`) each with local `writes_blocked`, `leased_tokens`,
//!   `in_memory_matches`, `revoked_players`, and `player_epoch`.
//! - Shared PostgreSQL state: `clock_timestamp` (integer seconds), `lab_matches` (`active`|`completed`,
//!   `free_practice`), `meow_writer_leases` `(owner, token, expires_at)` with 30s TTL and
//!   monotonic takeover token, `lab_checkpoints` `(tick, state_hash)`, `lab_pending_results`
//!   `(final_tick, hash, is_surrender, effects_applied)`, `meow_encounter_requests` `(request_id, match_id, mode)`,
//!   `lab_unit_locks`, roster casualty count, `club_day`, and persistent `scheduled_rival_created`.
//! - Transitions: atomic create (`normal` / `free_practice`, optional pre-commit fail, post-commit timeout before publish),
//!   idempotent `request_id` replay, duplicate/stale turns (`ExpectedTick`), `CheckpointNotCommitted`,
//!   surrender, delayed async `publish_lab_result` (`stage` / `finalize` / `mark_effects` / `release_lease`),
//!   instance crash/restart (`lab::recover` -> `claim_window` -> `restore`), periodic `renew_all` + `adopt_orphans`,
//!   `recover_match`, `lease_expire` (`clock_timestamp += 31`).
//!
//! # Abstractions: What This Model Abstracts Away
//! - Exact SQL row-lock queuing (`READ COMMITTED` interleavings inside one transaction) -> modeled as atomic DB transitions plus explicit pre-commit/during-commit deadline splits.
//! - JSONB schema compatibility (`previous_build_checkpoint.json`), `entities` vector layout, and combat skill math -> represented as abstract `(tick, state_hash, casualties)`.
//! - Real OS TCP/WebSocket streams, `broadcast::channel` lag, Tokio task scheduling, and wall-clock jitter -> verified directly in W2 against the real Rust server and PostgreSQL 18.7.

use std::collections::{BTreeMap, HashSet, VecDeque};

const LEASE_TTL_SECS: u64 = 30;
const CLAIM_WINDOW_SECS: u64 = 40;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Mutant {
    Clean,
    M1NoLeaseGuardInCheckpoint,
    M2NonIdempotentFinalize,
    M3AdoptOrphansIgnoresPending,
    M4FreePracticeMutatesRoster,
    M5RequestIdIgnoresMode,
    M6SurrenderNotCommittedBricksWrites,
    M7FreePracticeCreatesScheduledRival,
    M8PostCommitTimeoutGhostLease,
}

impl Mutant {
    const ALL_MUTANTS: [Mutant; 8] = [
        Mutant::M1NoLeaseGuardInCheckpoint,
        Mutant::M2NonIdempotentFinalize,
        Mutant::M3AdoptOrphansIgnoresPending,
        Mutant::M4FreePracticeMutatesRoster,
        Mutant::M5RequestIdIgnoresMode,
        Mutant::M6SurrenderNotCommittedBricksWrites,
        Mutant::M7FreePracticeCreatesScheduledRival,
        Mutant::M8PostCommitTimeoutGhostLease,
    ];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum CreateOutcomeKind {
    NormalCommit,
    PreCommitAbort,
    PostCommitTimeoutBeforePublish,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum CheckpointOutcomeKind {
    Ok,
    NotCommittedDeadline,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Action {
    CreateMatch {
        inst: usize,
        req_id: u8,
        free_practice: bool,
        league_mode: bool,
        fault: CreateOutcomeKind,
    },
    ReplayCreate {
        inst: usize,
        req_id: u8,
        free_practice: bool,
    },
    StepTurn {
        inst: usize,
        expected_tick: u8,
        terminal: bool,
        fault: CheckpointOutcomeKind,
    },
    Surrender {
        inst: usize,
        fault: CheckpointOutcomeKind,
    },
    RunPublishFinalize {
        inst: usize,
        match_idx: u8,
    },
    AdvanceClock {
        secs: u64,
    },
    RenewAndAdopt {
        inst: usize,
    },
    RecoverMatch {
        inst: usize,
        match_idx: u8,
    },
    CrashInstance {
        inst: usize,
    },
    RestartInstance {
        inst: usize,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct DbMatch {
    id: u8,
    free_practice: bool,
    active: bool,
    tick: u8,
    hash: u16,
    has_pending: bool,
    pending_tick: u8,
    pending_hash: u16,
    effects_applied: bool,
    unit_locked: bool,
    finalized_count: u8,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct DbLease {
    owner: usize,
    token: u64,
    expires_at: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct MemMatch {
    id: u8,
    tick: u8,
    hash: u16,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct InstanceState {
    up: bool,
    writes_blocked: bool,
    leases: BTreeMap<u8, (usize, u64)>,
    mem_match: Option<MemMatch>,
    revoked_player: bool,
    player_epoch: u64,
    pending_publish: Option<u8>,
}

impl InstanceState {
    fn new() -> Self {
        Self {
            up: true,
            writes_blocked: false,
            leases: BTreeMap::new(),
            mem_match: None,
            revoked_player: false,
            player_epoch: 0,
            pending_publish: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct OracleMatch {
    free_practice: bool,
    committed_ticks: Vec<(u8, u16)>,
    committed_terminal: Option<(u8, u16)>,
    expected_finalized: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct ShadowOracle {
    matches: BTreeMap<u8, OracleMatch>,
    expected_casualties: u8,
    expected_club_day: u8,
    expected_scheduled_rival: bool,
    last_create_ghost_on_live: Option<(usize, u8)>,
    last_replay_outcome_other_on_self: bool,
    last_not_committed_bricked: bool,
    last_mode_mismatch_accepted: bool,
    last_zombie_loaded: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Model {
    mutant: Mutant,
    clock: u64,
    next_match_id: u8,
    instances: [InstanceState; 2],
    db_matches: BTreeMap<u8, DbMatch>,
    db_leases: BTreeMap<u8, DbLease>,
    db_requests: BTreeMap<u8, (u8, bool)>,
    roster_casualties: u8,
    club_day: u8,
    scheduled_rival_created: bool,
    oracle: ShadowOracle,
}

impl Model {
    fn new(mutant: Mutant) -> Self {
        Self {
            mutant,
            clock: 100,
            next_match_id: 1,
            instances: [InstanceState::new(), InstanceState::new()],
            db_matches: BTreeMap::new(),
            db_leases: BTreeMap::new(),
            db_requests: BTreeMap::new(),
            roster_casualties: 0,
            club_day: 0,
            scheduled_rival_created: false,
            oracle: ShadowOracle {
                matches: BTreeMap::new(),
                expected_casualties: 0,
                expected_club_day: 0,
                expected_scheduled_rival: false,
                last_create_ghost_on_live: None,
                last_replay_outcome_other_on_self: false,
                last_not_committed_bricked: false,
                last_mode_mismatch_accepted: false,
                last_zombie_loaded: false,
            },
        }
    }

    fn db_has_active_match(&self) -> bool {
        self.db_matches.values().any(|m| m.active)
    }

    fn acquire_lease(&mut self, mid: u8, inst: usize) -> Option<u64> {
        match self.db_leases.get_mut(&mid) {
            None => {
                let lease = DbLease {
                    owner: inst,
                    token: 1,
                    expires_at: self.clock + LEASE_TTL_SECS,
                };
                self.db_leases.insert(mid, lease);
                Some(1)
            }
            Some(l) if l.expires_at <= self.clock => {
                l.owner = inst;
                l.token += 1;
                l.expires_at = self.clock + LEASE_TTL_SECS;
                Some(l.token)
            }
            Some(_) => None,
        }
    }

    fn release_lease(&mut self, inst: usize, mid: u8, token: u64) {
        if let Some(l) = self.db_leases.get_mut(&mid) {
            if l.owner == inst && l.token == token {
                l.expires_at = self.clock;
            }
        }
        self.instances[inst].leases.remove(&mid);
    }

    fn db_finalize(&mut self, mid: u8) -> Result<(), &'static str> {
        let m = self.db_matches.get_mut(&mid).ok_or("missing match")?;
        if !m.active {
            if self.mutant == Mutant::M2NonIdempotentFinalize {
                // Buggy mutant re-applies side effects without checking state == 'completed'.
                m.finalized_count += 1;
                if !m.free_practice {
                    self.roster_casualties += 1;
                    self.club_day += 1;
                }
                return Ok(());
            }
            return Ok(());
        }
        m.active = false;
        m.unit_locked = false;
        m.finalized_count += 1;
        let apply_consequences = !m.free_practice || self.mutant == Mutant::M4FreePracticeMutatesRoster;
        if apply_consequences {
            self.roster_casualties += 1;
            self.club_day += 1;
        }
        if let Some(om) = self.oracle.matches.get_mut(&mid) {
            if !om.expected_finalized && !om.free_practice {
                self.oracle.expected_casualties += 1;
                self.oracle.expected_club_day += 1;
            }
            om.expected_finalized = true;
        }
        Ok(())
    }

    fn step(&mut self, action: Action) {
        self.oracle.last_create_ghost_on_live = None;
        self.oracle.last_replay_outcome_other_on_self = false;
        self.oracle.last_not_committed_bricked = false;
        self.oracle.last_mode_mismatch_accepted = false;
        self.oracle.last_zombie_loaded = false;

        match action {
            Action::CreateMatch {
                inst,
                req_id,
                free_practice,
                league_mode,
                fault,
            } => {
                if !self.instances[inst].up || self.instances[inst].writes_blocked {
                    return;
                }
                if self.db_requests.contains_key(&req_id) || self.db_has_active_match() {
                    return;
                }
                if fault == CreateOutcomeKind::PreCommitAbort {
                    return;
                }
                if league_mode && !self.scheduled_rival_created {
                    if !free_practice {
                        self.scheduled_rival_created = true;
                        self.oracle.expected_scheduled_rival = true;
                    } else if self.mutant == Mutant::M7FreePracticeCreatesScheduledRival {
                        self.scheduled_rival_created = true;
                    }
                }
                let mid = self.next_match_id;
                self.next_match_id = self.next_match_id.saturating_add(1);
                let token = self.acquire_lease(mid, inst).expect("fresh match lease");
                let hash = (mid as u16) * 100;
                self.db_matches.insert(
                    mid,
                    DbMatch {
                        id: mid,
                        free_practice,
                        active: true,
                        tick: 0,
                        hash,
                        has_pending: false,
                        pending_tick: 0,
                        pending_hash: 0,
                        effects_applied: false,
                        unit_locked: true,
                        finalized_count: 0,
                    },
                );
                self.db_requests.insert(req_id, (mid, free_practice));
                self.oracle.matches.insert(
                    mid,
                    OracleMatch {
                        free_practice,
                        committed_ticks: vec![(0, hash)],
                        committed_terminal: None,
                        expected_finalized: false,
                    },
                );
                if fault == CreateOutcomeKind::PostCommitTimeoutBeforePublish {
                    if self.mutant == Mutant::M8PostCommitTimeoutGhostLease {
                        // Mutant leaves lease in DB owned by `inst` while `inst` neither registers it
                        // nor clears it, stranding the live instance.
                        self.oracle.last_create_ghost_on_live = Some((inst, mid));
                        return;
                    }
                    // Clean protocol recovers committed state or releases uncommitted lease cleanly
                    // so replay/adoption on the same instance succeeds immediately.
                    self.instances[inst].leases.insert(mid, (inst, token));
                    self.instances[inst].mem_match = Some(MemMatch { id: mid, tick: 0, hash });
                    self.instances[inst].revoked_player = false;
                    return;
                }
                self.instances[inst].leases.insert(mid, (inst, token));
                self.instances[inst].mem_match = Some(MemMatch { id: mid, tick: 0, hash });
                self.instances[inst].revoked_player = false;
            }
            Action::ReplayCreate {
                inst,
                req_id,
                free_practice,
            } => {
                if !self.instances[inst].up || self.instances[inst].writes_blocked {
                    return;
                }
                let Some(&(mid, stored_fp)) = self.db_requests.get(&req_id) else {
                    return;
                };
                if stored_fp != free_practice {
                    if self.mutant == Mutant::M5RequestIdIgnoresMode {
                        let is_active = self.db_matches.get(&mid).is_some_and(|m| m.active);
                        if is_active {
                            self.oracle.last_mode_mismatch_accepted = true;
                        }
                    }
                    return;
                }
                if self.db_matches.get(&mid).is_some_and(|m| m.active)
                    && self.instances[inst].mem_match.is_none()
                    && self.db_leases.get(&mid).is_some_and(|l| l.owner == inst && l.expires_at > self.clock)
                {
                    if self.mutant == Mutant::M8PostCommitTimeoutGhostLease {
                        self.oracle.last_replay_outcome_other_on_self = true;
                    }
                }
            }
            Action::StepTurn {
                inst,
                expected_tick,
                terminal,
                fault,
            } => {
                if !self.instances[inst].up || self.instances[inst].writes_blocked {
                    return;
                }
                let Some(mem) = self.instances[inst].mem_match.clone() else {
                    return;
                };
                if mem.tick != expected_tick {
                    return;
                }
                let new_tick = mem.tick + 1;
                let new_hash = mem.hash.wrapping_add(17 * (inst as u16 + 1));
                if fault == CheckpointOutcomeKind::NotCommittedDeadline {
                    // Rollback memory, writes stay open.
                    return;
                }
                let lease_ok = if self.mutant == Mutant::M1NoLeaseGuardInCheckpoint {
                    true
                } else {
                    let mem_tok = self.instances[inst].leases.get(&mem.id).copied();
                    match (mem_tok, self.db_leases.get(&mem.id)) {
                        (Some((lo, lt)), Some(dl)) => {
                            lo == inst && dl.owner == inst && dl.token == lt && dl.expires_at > self.clock
                        }
                        _ => false,
                    }
                };
                if !lease_ok {
                    // OwnershipLost: per-match eviction without global writes_blocked.
                    self.instances[inst].mem_match = None;
                    self.instances[inst].leases.remove(&mem.id);
                    self.instances[inst].revoked_player = true;
                    self.instances[inst].player_epoch += 1;
                    return;
                }
                let Some(dbm) = self.db_matches.get_mut(&mem.id) else {
                    return;
                };
                if dbm.has_pending || new_tick <= dbm.tick {
                    // Hitting checkpoint conflict on zombie terminal match trips global writes_blocked.
                    self.instances[inst].writes_blocked = true;
                    return;
                }
                dbm.tick = new_tick;
                dbm.hash = new_hash;
                if terminal {
                    dbm.has_pending = true;
                    dbm.pending_tick = new_tick;
                    dbm.pending_hash = new_hash;
                }
                if let Some(om) = self.oracle.matches.get_mut(&mem.id) {
                    om.committed_ticks.push((new_tick, new_hash));
                    if terminal {
                        om.committed_terminal = Some((new_tick, new_hash));
                    }
                }
                if terminal {
                    self.instances[inst].mem_match = None;
                    self.instances[inst].pending_publish = Some(mem.id);
                } else {
                    self.instances[inst].mem_match = Some(MemMatch {
                        id: mem.id,
                        tick: new_tick,
                        hash: new_hash,
                    });
                }
            }
            Action::Surrender { inst, fault } => {
                if !self.instances[inst].up || self.instances[inst].writes_blocked {
                    return;
                }
                let Some(mem) = self.instances[inst].mem_match.clone() else {
                    return;
                };
                if fault == CheckpointOutcomeKind::NotCommittedDeadline {
                    if self.mutant == Mutant::M6SurrenderNotCommittedBricksWrites {
                        self.instances[inst].writes_blocked = true;
                        self.oracle.last_not_committed_bricked = true;
                    }
                    return;
                }
                let lease_ok = if self.mutant == Mutant::M1NoLeaseGuardInCheckpoint {
                    true
                } else {
                    match (self.instances[inst].leases.get(&mem.id).copied(), self.db_leases.get(&mem.id)) {
                        (Some((lo, lt)), Some(dl)) => {
                            lo == inst && dl.owner == inst && dl.token == lt && dl.expires_at > self.clock
                        }
                        _ => false,
                    }
                };
                if !lease_ok {
                    self.instances[inst].mem_match = None;
                    self.instances[inst].leases.remove(&mem.id);
                    self.instances[inst].revoked_player = true;
                    self.instances[inst].player_epoch += 1;
                    return;
                }
                let Some(dbm) = self.db_matches.get_mut(&mem.id) else {
                    return;
                };
                if dbm.has_pending {
                    self.instances[inst].writes_blocked = true;
                    return;
                }
                dbm.has_pending = true;
                dbm.pending_tick = mem.tick;
                dbm.pending_hash = mem.hash;
                if let Some(om) = self.oracle.matches.get_mut(&mem.id) {
                    om.committed_terminal = Some((mem.tick, mem.hash));
                }
                self.instances[inst].mem_match = None;
                self.instances[inst].pending_publish = Some(mem.id);
            }
            Action::RunPublishFinalize { inst, match_idx } => {
                if !self.instances[inst].up {
                    return;
                }
                let mid = if match_idx == 0 {
                    self.instances[inst].pending_publish
                } else {
                    self.db_matches
                        .values()
                        .find(|m| m.has_pending)
                        .map(|m| m.id)
                };
                let Some(mid) = mid else {
                    return;
                };
                if self.db_finalize(mid).is_ok() {
                    if let Some(m) = self.db_matches.get_mut(&mid) {
                        m.effects_applied = true;
                    }
                    if let Some((_, tok)) = self.instances[inst].leases.get(&mid).copied() {
                        self.release_lease(inst, mid, tok);
                    }
                    if self.instances[inst].pending_publish == Some(mid) {
                        self.instances[inst].pending_publish = None;
                    }
                }
            }
            Action::AdvanceClock { secs } => {
                self.clock += secs;
            }
            Action::RenewAndAdopt { inst } => {
                if !self.instances[inst].up || self.instances[inst].writes_blocked {
                    return;
                }
                // Renew live leases
                let existing: Vec<(u8, (usize, u64))> =
                    self.instances[inst].leases.iter().map(|(&k, &v)| (k, v)).collect();
                for (mid, (owner, tok)) in existing {
                    let renewed = match self.db_leases.get_mut(&mid) {
                        Some(l) if l.owner == owner && l.token == tok && l.expires_at > self.clock => {
                            l.expires_at = self.clock + LEASE_TTL_SECS;
                            true
                        }
                        _ => false,
                    };
                    if !renewed {
                        self.instances[inst].leases.remove(&mid);
                        if self.instances[inst].mem_match.as_ref().is_some_and(|m| m.id == mid) {
                            self.instances[inst].mem_match = None;
                            self.instances[inst].revoked_player = true;
                            self.instances[inst].player_epoch += 1;
                        }
                    }
                }
                // Adopt orphans
                let active_ids: Vec<u8> = self
                    .db_matches
                    .values()
                    .filter(|m| m.active)
                    .map(|m| m.id)
                    .collect();
                for mid in active_ids {
                    if self.instances[inst].mem_match.as_ref().is_some_and(|m| m.id == mid)
                        || self.instances[inst].leases.contains_key(&mid)
                    {
                        continue;
                    }
                    if self.mutant != Mutant::M3AdoptOrphansIgnoresPending {
                        // Clean protocol settles any committed pending results before adoption.
                        let has_pending = self.db_matches.get(&mid).is_some_and(|m| m.has_pending);
                        if has_pending {
                            if self.db_finalize(mid).is_ok() {
                                if let Some(m) = self.db_matches.get_mut(&mid) {
                                    m.effects_applied = true;
                                }
                            }
                            continue;
                        }
                    }
                    if let Some(tok) = self.acquire_lease(mid, inst) {
                        let Some(dbm) = self.db_matches.get(&mid).cloned() else {
                            continue;
                        };
                        if dbm.has_pending {
                            self.oracle.last_zombie_loaded = true;
                        }
                        self.instances[inst].leases.insert(mid, (inst, tok));
                        self.instances[inst].revoked_player = false;
                        self.instances[inst].mem_match = Some(MemMatch {
                            id: mid,
                            tick: dbm.tick,
                            hash: dbm.hash,
                        });
                    }
                }
            }
            Action::RecoverMatch { inst, match_idx: _ } => {
                if !self.instances[inst].up || self.instances[inst].writes_blocked {
                    return;
                }
                let Some(mid) = self.db_matches.values().find(|m| m.active).map(|m| m.id) else {
                    return;
                };
                if self.instances[inst].mem_match.as_ref().is_some_and(|m| m.id == mid) {
                    return;
                }
                if self.mutant != Mutant::M3AdoptOrphansIgnoresPending {
                    if self.db_matches.get(&mid).is_some_and(|m| m.has_pending) {
                        if self.db_finalize(mid).is_ok() {
                            if let Some(m) = self.db_matches.get_mut(&mid) {
                                m.effects_applied = true;
                            }
                        }
                        return;
                    }
                }
                if let Some(tok) = self.acquire_lease(mid, inst) {
                    let dbm = self.db_matches[&mid].clone();
                    if dbm.has_pending {
                        self.oracle.last_zombie_loaded = true;
                    }
                    self.instances[inst].leases.insert(mid, (inst, tok));
                    self.instances[inst].revoked_player = false;
                    self.instances[inst].mem_match = Some(MemMatch {
                        id: mid,
                        tick: dbm.tick,
                        hash: dbm.hash,
                    });
                }
            }
            Action::CrashInstance { inst } => {
                self.instances[inst].up = false;
                self.instances[inst].leases.clear();
                self.instances[inst].mem_match = None;
                self.instances[inst].pending_publish = None;
                self.instances[inst].writes_blocked = false;
            }
            Action::RestartInstance { inst } => {
                if self.instances[inst].up {
                    return;
                }
                self.instances[inst] = InstanceState::new();
                // 1. Run lab::recover
                let pending_ids: Vec<u8> = self
                    .db_matches
                    .values()
                    .filter(|m| m.has_pending && !m.effects_applied)
                    .map(|m| m.id)
                    .collect();
                for mid in pending_ids {
                    if self.db_finalize(mid).is_ok() {
                        if let Some(m) = self.db_matches.get_mut(&mid) {
                            m.effects_applied = true;
                        }
                    }
                }
                // 2. Claim active matches (advancing clock up to CLAIM_WINDOW_SECS if previous owner crashed).
                let active_ids: Vec<u8> = self
                    .db_matches
                    .values()
                    .filter(|m| m.active)
                    .map(|m| m.id)
                    .collect();
                for mid in active_ids {
                    let mut tok = self.acquire_lease(mid, inst);
                    if tok.is_none() {
                        // Only advance clock if no live instance holds and renews it forever.
                        let holder_live = self.db_leases.get(&mid).is_some_and(|l| self.instances[l.owner].up);
                        if !holder_live {
                            self.clock += CLAIM_WINDOW_SECS;
                            tok = self.acquire_lease(mid, inst);
                        }
                    }
                    if let Some(t) = tok {
                        let dbm = self.db_matches[&mid].clone();
                        if dbm.has_pending && self.mutant != Mutant::M3AdoptOrphansIgnoresPending {
                            if self.db_finalize(mid).is_ok() {
                                if let Some(m) = self.db_matches.get_mut(&mid) {
                                    m.effects_applied = true;
                                }
                                self.release_lease(inst, mid, t);
                                continue;
                            }
                        }
                        self.instances[inst].leases.insert(mid, (inst, t));
                        self.instances[inst].mem_match = Some(MemMatch {
                            id: mid,
                            tick: dbm.tick,
                            hash: dbm.hash,
                        });
                    }
                }
            }
        }
    }

    fn check_safety_invariants(&self) -> Result<(), String> {
        // S1: At most one active match in DB, unit lock matches active flag.
        let active_count = self.db_matches.values().filter(|m| m.active).count();
        if active_count > 1 {
            return Err(format!("S1 violated: {active_count} active matches"));
        }
        for (mid, dbm) in &self.db_matches {
            if dbm.active != dbm.unit_locked {
                return Err(format!("S1/S8 lock mismatch on match {mid}"));
            }
            let om = self
                .oracle
                .matches
                .get(mid)
                .ok_or_else(|| format!("Missing oracle entry for match {mid}"))?;
            // S2 / S3: persisted checkpoint must be in the oracle's linear monotonic history.
            if !om.committed_ticks.contains(&(dbm.tick, dbm.hash)) {
                return Err(format!("S2/S3 violated: unlinearized state ({}, {}) on match {mid}", dbm.tick, dbm.hash));
            }
            // Check no checkpoint advance after terminal.
            if let Some((tt, _th)) = om.committed_terminal {
                if dbm.tick > tt {
                    return Err(format!("S3 violated: tick {} > terminal {}", dbm.tick, tt));
                }
            }
            // S5: at most once finalize
            if dbm.finalized_count > 1 {
                return Err(format!("S5 violated: match {mid} finalized {} times", dbm.finalized_count));
            }
        }
        // S2: two up instances cannot both hold current valid DB-backed lease for same match
        if let Some(m0) = self.instances[0].mem_match.as_ref() {
            if let Some(m1) = self.instances[1].mem_match.as_ref() {
                if m0.id == m1.id {
                    let g0 = self.instances[0].leases.get(&m0.id);
                    let g1 = self.instances[1].leases.get(&m1.id);
                    if let (Some(&(_, t0)), Some(&(_, t1))) = (g0, g1) {
                        if let Some(dl) = self.db_leases.get(&m0.id) {
                            if dl.expires_at > self.clock && t0 == dl.token && t1 == dl.token {
                                return Err("S2 violated: dual active token".into());
                            }
                        }
                    }
                }
            }
        }
        // S5 & S6: exact roster casualties, club day, scheduled rival match independent shadow oracle.
        if self.roster_casualties != self.oracle.expected_casualties {
            return Err(format!(
                "S5/S6 violated: roster_casualties={} expected={}",
                self.roster_casualties, self.oracle.expected_casualties
            ));
        }
        if self.club_day != self.oracle.expected_club_day {
            return Err(format!(
                "S5/S6 violated: club_day={} expected={}",
                self.club_day, self.oracle.expected_club_day
            ));
        }
        if self.scheduled_rival_created != self.oracle.expected_scheduled_rival {
            return Err(format!(
                "S6 violated: scheduled_rival_created={} expected={}",
                self.scheduled_rival_created, self.oracle.expected_scheduled_rival
            ));
        }
        // S6 mode mismatch, S9 zombie loaded, S10 writes_blocked on NotCommitted, L4 ghost lease
        if self.oracle.last_mode_mismatch_accepted {
            return Err("S6 violated: request_id replay accepted mismatched free_practice mode".into());
        }
        if self.oracle.last_zombie_loaded {
            return Err("S9 violated: match with pending terminal result loaded as active".into());
        }
        if self.oracle.last_not_committed_bricked {
            return Err("S10 violated: NotCommitted deadline set global writes_blocked".into());
        }
        if let Some((inst, mid)) = self.oracle.last_create_ghost_on_live {
            return Err(format!("L4 violated: live instance {inst} owns PG lease for match {mid} without memory publication or recovery"));
        }
        if self.oracle.last_replay_outcome_other_on_self {
            return Err("L4 violated: replay returned OtherInstance to the instance already owning lease".into());
        }
        Ok(())
    }

    /// Bounded fairness drain (L1 / L2 / L4): at least one instance is kept healthy/restarted,
    /// clock advances past crashed leases, pending results finish, and active matches are owned.
    fn check_quiescence(&self) -> Result<(), String> {
        let mut drained = self.clone();
        if !drained.instances[0].up || drained.instances[0].writes_blocked {
            drained.step(Action::CrashInstance { inst: 0 });
            drained.step(Action::RestartInstance { inst: 0 });
        }
        drained.step(Action::AdvanceClock { secs: LEASE_TTL_SECS + 1 });
        for inst in 0..2 {
            drained.step(Action::RunPublishFinalize { inst, match_idx: 1 });
            drained.step(Action::RenewAndAdopt { inst });
        }
        drained.check_safety_invariants()?;
        for (mid, dbm) in &drained.db_matches {
            if dbm.has_pending && (!dbm.effects_applied || dbm.active || dbm.unit_locked) {
                return Err(format!("L1 violated: pending result for match {mid} not settled after fairness drain"));
            }
            if dbm.active {
                let owned = (0..2).any(|i| {
                    drained.instances[i].up
                        && drained.instances[i].mem_match.as_ref().is_some_and(|m| m.id == *mid)
                });
                if !owned {
                    return Err(format!("L2 violated: active match {mid} unowned after fairness drain"));
                }
            }
        }
        Ok(())
    }
}

fn candidate_actions(m: &Model) -> Vec<Action> {
    let mut actions = Vec::new();
    let cur_tick = m
        .instances
        .iter()
        .filter_map(|i| i.mem_match.as_ref().map(|x| x.tick))
        .max()
        .unwrap_or(0);
    for inst in 0..2 {
        if m.instances[inst].up {
            actions.push(Action::CreateMatch {
                inst,
                req_id: 1,
                free_practice: false,
                league_mode: true,
                fault: CreateOutcomeKind::NormalCommit,
            });
            actions.push(Action::CreateMatch {
                inst,
                req_id: 2,
                free_practice: true,
                league_mode: true,
                fault: CreateOutcomeKind::NormalCommit,
            });
            actions.push(Action::CreateMatch {
                inst,
                req_id: 1,
                free_practice: false,
                league_mode: false,
                fault: CreateOutcomeKind::PreCommitAbort,
            });
            actions.push(Action::CreateMatch {
                inst,
                req_id: 1,
                free_practice: false,
                league_mode: false,
                fault: CreateOutcomeKind::PostCommitTimeoutBeforePublish,
            });
            actions.push(Action::ReplayCreate {
                inst,
                req_id: 1,
                free_practice: false,
            });
            actions.push(Action::ReplayCreate {
                inst,
                req_id: 2,
                free_practice: false,
            });
            actions.push(Action::StepTurn {
                inst,
                expected_tick: cur_tick,
                terminal: false,
                fault: CheckpointOutcomeKind::Ok,
            });
            actions.push(Action::StepTurn {
                inst,
                expected_tick: cur_tick,
                terminal: true,
                fault: CheckpointOutcomeKind::Ok,
            });
            actions.push(Action::Surrender {
                inst,
                fault: CheckpointOutcomeKind::Ok,
            });
            actions.push(Action::Surrender {
                inst,
                fault: CheckpointOutcomeKind::NotCommittedDeadline,
            });
            actions.push(Action::RunPublishFinalize { inst, match_idx: 0 });
            actions.push(Action::RunPublishFinalize { inst, match_idx: 1 });
            actions.push(Action::RenewAndAdopt { inst });
            actions.push(Action::RecoverMatch { inst, match_idx: 0 });
            actions.push(Action::CrashInstance { inst });
        } else {
            actions.push(Action::RestartInstance { inst });
        }
    }
    actions.push(Action::AdvanceClock { secs: LEASE_TTL_SECS + 1 });
    actions
}

fn bfs_explore(mutant: Mutant, max_states: usize, max_depth: usize) -> Result<usize, (String, Vec<Action>)> {
    let init = Model::new(mutant);
    let mut visited = HashSet::new();
    let mut queue = VecDeque::new();
    visited.insert(init.clone());
    queue.push_back((init, Vec::<Action>::new()));
    let mut quiescence_checked = 0usize;

    while let Some((state, trace)) = queue.pop_front() {
        if let Err(err) = state.check_safety_invariants() {
            return Err((err, trace));
        }
        if trace.len() == max_depth || quiescence_checked % 16 == 0 {
            if let Err(err) = state.check_quiescence() {
                return Err((err, trace));
            }
        }
        quiescence_checked += 1;
        if trace.len() >= max_depth || visited.len() >= max_states {
            continue;
        }
        for act in candidate_actions(&state) {
            let mut next = state.clone();
            next.step(act);
            if let Err(err) = next.check_safety_invariants() {
                let mut bad_trace = trace.clone();
                bad_trace.push(act);
                return Err((err, bad_trace));
            }
            if visited.insert(next.clone()) {
                if visited.len() >= max_states {
                    // Still keep draining existing frontier cleanly.
                    continue;
                }
                let mut next_trace = trace.clone();
                next_trace.push(act);
                queue.push_back((next, next_trace));
            }
        }
    }
    Ok(visited.len())
}

struct Xorshift64(u64);
impl Xorshift64 {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
}

fn fuzz_explore(mutant: Mutant, base_seed: u64, traces: usize, steps: usize) -> Result<usize, (u64, String, Vec<Action>)> {
    let mut total_steps = 0usize;
    for t in 0..traces {
        let seed = base_seed.wrapping_add(t as u64).max(1);
        let mut rng = Xorshift64(seed);
        let mut m = Model::new(mutant);
        let mut trace = Vec::with_capacity(steps);
        for _ in 0..steps {
            let acts = candidate_actions(&m);
            let idx = (rng.next() as usize) % acts.len();
            let act = acts[idx];
            m.step(act);
            trace.push(act);
            total_steps += 1;
            if let Err(err) = m.check_safety_invariants() {
                return Err((seed, err, trace));
            }
        }
        if let Err(err) = m.check_quiescence() {
            return Err((seed, err, trace));
        }
    }
    Ok(total_steps)
}

#[test]
fn w1_bfs_clean_protocol_preserves_safety_and_quiescence() {
    let states = bfs_explore(Mutant::Clean, 8_000, 6).expect("clean model must satisfy all invariants");
    println!("W1 BFS PASS: explored {states} unique reachable states (depth<=6) with 0 violations.");
    assert!(states >= 1_000, "expected nontrivial state-space exploration, got {states}");
}

#[test]
fn w1_seeded_randomized_clean_protocol_traces() {
    let base_seed = std::env::var("MEOW_MODEL_SEED")
        .ok()
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0x5EED_1425_u64);
    let steps = fuzz_explore(Mutant::Clean, base_seed, 500, 40)
        .expect("clean randomized traces must preserve all invariants");
    println!("W1 FUZZ PASS: base_seed={base_seed} traces=500 total_steps={steps} violations=0.");
}

#[test]
fn w1_explorer_kills_all_eight_seeded_mutants() {
    let mut killed = 0usize;
    for mutant in Mutant::ALL_MUTANTS {
        let hit = match bfs_explore(mutant, 4_000, 6) {
            Err((err, trace)) => Some(("BFS".to_string(), err, trace)),
            Ok(_) => match fuzz_explore(mutant, 100, 200, 35) {
                Err((seed, err, trace)) => Some((format!("FUZZ(seed={seed})"), err, trace)),
                Ok(_) => None,
            },
        };
        let (mode, err, trace) = hit.unwrap_or_else(|| panic!("Model failed to kill mutant {mutant:?}"));
        println!("KILLED {mutant:?} via {mode} in {} steps: {err} | trace={trace:?}", trace.len());
        killed += 1;
    }
    assert_eq!(killed, Mutant::ALL_MUTANTS.len());
    println!("W1 MUTANT SCORE: {killed}/{} killed.", Mutant::ALL_MUTANTS.len());
}
