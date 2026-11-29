//! W5: Pure state machine for ranked PvP disconnect freeze-then-surrender policy.
//!
//! Designed for integration into `lab_checkpoints` / PvP match loop (see
//! `docs/DISCONNECT-SURRENDER-DESIGN.md`). Numerical defaults are provisional
//! configuration values, not owner-fixed constants.

use crate::messages::SurrenderOutcome;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Provisional, configurable parameters for PvP disconnect handling.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DisconnectConfig {
    /// Maximum freeze window per single disconnect event (ms).
    pub per_disconnect_window_ms: u64,
    /// Total cumulative freeze budget per player per match (ms).
    pub total_freeze_budget_ms: u64,
    /// Maximum number of freeze grants per player per match before immediate forfeit.
    pub max_freezes_per_match: u32,
    /// Escalating abandon cooldown durations in seconds (clamped at last entry).
    pub cooldown_ladder_secs: Vec<u64>,
    /// True if this match is consequence-free local practice (no freeze penalty / forfeit).
    pub free_practice: bool,
}

impl Default for DisconnectConfig {
    fn default() -> Self {
        Self {
            per_disconnect_window_ms: 45_000,
            total_freeze_budget_ms: 90_000,
            max_freezes_per_match: 3,
            cooldown_ladder_secs: vec![60, 300, 900, 3_600],
            free_practice: false,
        }
    }
}

/// Per-player snapshot of alive/dead unit IDs at the moment of forfeit,
/// matching the game's permadeath rule (`0 HP = permanent death`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UnitRosterSnapshot {
    pub survivors: Vec<String>,
    pub casualties: Vec<String>,
}

/// Per-player anti-abuse freeze budget within a single match.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PlayerFreezeBudget {
    pub remaining_budget_ms: u64,
    pub freezes_used: u32,
}

impl PlayerFreezeBudget {
    pub fn new(total_budget_ms: u64) -> Self {
        Self {
            remaining_budget_ms: total_budget_ms,
            freezes_used: 0,
        }
    }

    pub fn grant_window_ms(&self, cfg: &DisconnectConfig) -> Option<u64> {
        if self.freezes_used >= cfg.max_freezes_per_match || self.remaining_budget_ms == 0 {
            return None;
        }
        let w = cfg.per_disconnect_window_ms.min(self.remaining_budget_ms);
        if w == 0 { None } else { Some(w) }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FrozenEntry {
    pub player_id: String,
    pub started_at_ms: u64,
    pub deadline_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum DisconnectOutcome {
    Forfeit {
        loser_id: String,
        winner_id: String,
        surrender: SurrenderOutcome,
        abandon_recorded: bool,
    },
    MutualForfeit {
        surrendered: Vec<SurrenderOutcome>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum DisconnectState {
    Active,
    FrozenSingle(FrozenEntry),
    FrozenBoth {
        first: FrozenEntry,
        second: FrozenEntry,
    },
    Resolved(DisconnectOutcome),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisconnectEventResult {
    /// Turns proceed normally.
    Active,
    /// Match turns & damage are frozen waiting for reconnect until `deadline_ms`.
    FrozenUntil { deadline_ms: u64 },
    /// Match is terminally settled via surrender / forfeit.
    Resolved,
    /// Ignored because event was duplicate or already terminal / practice.
    NoOp,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DisconnectFsm {
    pub config: DisconnectConfig,
    pub players: Vec<String>,
    pub budgets: BTreeMap<String, PlayerFreezeBudget>,
    pub state: DisconnectState,
}

impl DisconnectFsm {
    pub fn new(player_a: impl Into<String>, player_b: impl Into<String>, config: DisconnectConfig) -> Self {
        let a = player_a.into();
        let b = player_b.into();
        let mut budgets = BTreeMap::new();
        budgets.insert(a.clone(), PlayerFreezeBudget::new(config.total_freeze_budget_ms));
        budgets.insert(b.clone(), PlayerFreezeBudget::new(config.total_freeze_budget_ms));
        Self {
            config,
            players: vec![a, b],
            budgets,
            state: DisconnectState::Active,
        }
    }

    pub fn is_frozen(&self) -> bool {
        matches!(
            self.state,
            DisconnectState::FrozenSingle(_) | DisconnectState::FrozenBoth { .. }
        )
    }

    pub fn is_resolved(&self) -> bool {
        matches!(self.state, DisconnectState::Resolved(_))
    }

    pub fn outcome(&self) -> Option<&DisconnectOutcome> {
        match &self.state {
            DisconnectState::Resolved(o) => Some(o),
            _ => None,
        }
    }

    fn opponent_of(&self, player_id: &str) -> Option<String> {
        self.players.iter().find(|p| p.as_str() != player_id).cloned()
    }

    fn make_surrender(&self, player_id: &str, rosters: &BTreeMap<String, UnitRosterSnapshot>) -> SurrenderOutcome {
        let snap = rosters.get(player_id);
        SurrenderOutcome {
            player_id: player_id.to_string(),
            survivors: snap.map(|s| s.survivors.clone()).unwrap_or_default(),
            casualties: snap.map(|s| s.casualties.clone()).unwrap_or_default(),
            reward_penalty_pending_balance: !self.config.free_practice,
            roster_persisted: !self.config.free_practice,
        }
    }

    fn forfeit_player(&mut self, loser_id: &str, rosters: &BTreeMap<String, UnitRosterSnapshot>) -> DisconnectEventResult {
        let Some(winner_id) = self.opponent_of(loser_id) else {
            return DisconnectEventResult::NoOp;
        };
        let surrender = self.make_surrender(loser_id, rosters);
        self.state = DisconnectState::Resolved(DisconnectOutcome::Forfeit {
            loser_id: loser_id.to_string(),
            winner_id,
            surrender,
            abandon_recorded: !self.config.free_practice,
        });
        DisconnectEventResult::Resolved
    }

    /// Process a server-detected disconnect for `player_id` at server timestamp `now_ms`.
    pub fn on_disconnect(
        &mut self,
        player_id: &str,
        now_ms: u64,
        rosters: &BTreeMap<String, UnitRosterSnapshot>,
    ) -> DisconnectEventResult {
        if self.config.free_practice || self.is_resolved() || !self.budgets.contains_key(player_id) {
            return DisconnectEventResult::NoOp;
        }

        // First flush any pending deadline that already expired at `now_ms`.
        let _ = self.on_tick(now_ms, rosters);
        if self.is_resolved() {
            return DisconnectEventResult::Resolved;
        }

        // Duplicate disconnect while already frozen for this player is idempotent.
        match &self.state {
            DisconnectState::FrozenSingle(e) if e.player_id == player_id => {
                return DisconnectEventResult::FrozenUntil { deadline_ms: e.deadline_ms };
            }
            DisconnectState::FrozenBoth { first, second }
                if first.player_id == player_id || second.player_id == player_id =>
            {
                let d = if first.player_id == player_id { first.deadline_ms } else { second.deadline_ms };
                return DisconnectEventResult::FrozenUntil { deadline_ms: d };
            }
            _ => {}
        }

        let grant = self.budgets.get(player_id).and_then(|b| b.grant_window_ms(&self.config));
        let Some(window_ms) = grant else {
            return self.forfeit_player(player_id, rosters);
        };

        if let Some(budget) = self.budgets.get_mut(player_id) {
            budget.freezes_used = budget.freezes_used.saturating_add(1);
        }
        let entry = FrozenEntry {
            player_id: player_id.to_string(),
            started_at_ms: now_ms,
            deadline_ms: now_ms.saturating_add(window_ms),
        };
        let deadline_ms = entry.deadline_ms;

        let cur = std::mem::replace(&mut self.state, DisconnectState::Active);
        self.state = match cur {
            DisconnectState::Active => DisconnectState::FrozenSingle(entry),
            DisconnectState::FrozenSingle(other) => {
                DisconnectState::FrozenBoth { first: other, second: entry }
            }
            other => other,
        };
        DisconnectEventResult::FrozenUntil { deadline_ms }
    }

    /// Process a player reconnect at authoritative server timestamp `now_ms`.
    /// Strict boundary rule: reconnect succeeds ONLY when `now_ms < deadline_ms`.
    pub fn on_reconnect(
        &mut self,
        player_id: &str,
        now_ms: u64,
        rosters: &BTreeMap<String, UnitRosterSnapshot>,
    ) -> DisconnectEventResult {
        if self.is_resolved() {
            return DisconnectEventResult::NoOp;
        }

        // Advance clock first: at `now_ms >= deadline_ms`, expiry wins deterministically.
        let _ = self.on_tick(now_ms, rosters);
        if self.is_resolved() {
            return DisconnectEventResult::Resolved;
        }

        let deduct = |budgets: &mut BTreeMap<String, PlayerFreezeBudget>, entry: &FrozenEntry| {
            let used = now_ms.saturating_sub(entry.started_at_ms);
            if let Some(b) = budgets.get_mut(&entry.player_id) {
                b.remaining_budget_ms = b.remaining_budget_ms.saturating_sub(used);
            }
        };

        let cur = std::mem::replace(&mut self.state, DisconnectState::Active);
        match cur {
            DisconnectState::FrozenSingle(e) if e.player_id == player_id => {
                deduct(&mut self.budgets, &e);
                self.state = DisconnectState::Active;
                DisconnectEventResult::Active
            }
            DisconnectState::FrozenBoth { first, second } => {
                if first.player_id == player_id {
                    deduct(&mut self.budgets, &first);
                    let dl = second.deadline_ms;
                    self.state = DisconnectState::FrozenSingle(second);
                    DisconnectEventResult::FrozenUntil { deadline_ms: dl }
                } else if second.player_id == player_id {
                    deduct(&mut self.budgets, &second);
                    let dl = first.deadline_ms;
                    self.state = DisconnectState::FrozenSingle(first);
                    DisconnectEventResult::FrozenUntil { deadline_ms: dl }
                } else {
                    self.state = DisconnectState::FrozenBoth { first, second };
                    DisconnectEventResult::NoOp
                }
            }
            other => {
                self.state = other;
                DisconnectEventResult::NoOp
            }
        }
    }

    /// Advance authoritative server clock to `now_ms`, resolving expired freeze(s).
    pub fn on_tick(
        &mut self,
        now_ms: u64,
        rosters: &BTreeMap<String, UnitRosterSnapshot>,
    ) -> DisconnectEventResult {
        if self.is_resolved() {
            return DisconnectEventResult::NoOp;
        }

        match self.state.clone() {
            DisconnectState::Active => DisconnectEventResult::Active,
            DisconnectState::FrozenSingle(e) => {
                if now_ms >= e.deadline_ms {
                    if let Some(b) = self.budgets.get_mut(&e.player_id) {
                        b.remaining_budget_ms = 0;
                    }
                    self.forfeit_player(&e.player_id, rosters)
                } else {
                    DisconnectEventResult::FrozenUntil { deadline_ms: e.deadline_ms }
                }
            }
            DisconnectState::FrozenBoth { first, second } => {
                let f_exp = now_ms >= first.deadline_ms;
                let s_exp = now_ms >= second.deadline_ms;
                match (f_exp, s_exp) {
                    (false, false) => DisconnectEventResult::FrozenUntil {
                        deadline_ms: first.deadline_ms.min(second.deadline_ms),
                    },
                    (true, true) if first.deadline_ms == second.deadline_ms => {
                        let s1 = self.make_surrender(&first.player_id, rosters);
                        let s2 = self.make_surrender(&second.player_id, rosters);
                        self.state = DisconnectState::Resolved(DisconnectOutcome::MutualForfeit {
                            surrendered: vec![s1, s2],
                        });
                        DisconnectEventResult::Resolved
                    }
                    (true, _) if first.deadline_ms <= second.deadline_ms => {
                        self.forfeit_player(&first.player_id, rosters)
                    }
                    (_, true) => self.forfeit_player(&second.player_id, rosters),
                    _ => unreachable!(),
                }
            }
            DisconnectState::Resolved(_) => DisconnectEventResult::NoOp,
        }
    }
}

/// Escalating abandon cooldown in seconds (0 when `prior_abandons == 0`).
pub fn abandon_cooldown_secs(prior_abandons: u32, cfg: &DisconnectConfig) -> u64 {
    if prior_abandons == 0 || cfg.cooldown_ladder_secs.is_empty() {
        return 0;
    }
    let idx = (prior_abandons.saturating_sub(1) as usize).min(cfg.cooldown_ladder_secs.len() - 1);
    cfg.cooldown_ladder_secs[idx]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_rosters() -> BTreeMap<String, UnitRosterSnapshot> {
        BTreeMap::from([
            (
                "p1".to_string(),
                UnitRosterSnapshot {
                    survivors: vec!["u1".into(), "u2".into()],
                    casualties: vec!["u3".into()],
                },
            ),
            (
                "p2".to_string(),
                UnitRosterSnapshot {
                    survivors: vec!["v1".into()],
                    casualties: vec!["v2".into(), "v3".into()],
                },
            ),
        ])
    }

    #[test]
    fn disconnect_freezes_and_reconnect_resumes_deducting_budget() {
        let mut fsm = DisconnectFsm::new("p1", "p2", DisconnectConfig::default());
        let rosters = sample_rosters();

        let r1 = fsm.on_disconnect("p1", 1_000, &rosters);
        assert_eq!(r1, DisconnectEventResult::FrozenUntil { deadline_ms: 46_000 });
        assert!(fsm.is_frozen());

        let r2 = fsm.on_reconnect("p1", 21_000, &rosters);
        assert_eq!(r2, DisconnectEventResult::Active);
        assert!(!fsm.is_frozen());
        let b1 = &fsm.budgets["p1"];
        assert_eq!(b1.remaining_budget_ms, 70_000);
        assert_eq!(b1.freezes_used, 1);
    }

    #[test]
    fn timeout_forfeits_preserving_survivors_and_permadeath_casualties() {
        let mut fsm = DisconnectFsm::new("p1", "p2", DisconnectConfig::default());
        let rosters = sample_rosters();

        fsm.on_disconnect("p1", 10_000, &rosters);
        let tick = fsm.on_tick(55_000, &rosters);
        assert_eq!(tick, DisconnectEventResult::Resolved);
        match fsm.outcome().expect("resolved") {
            DisconnectOutcome::Forfeit {
                loser_id,
                winner_id,
                surrender,
                abandon_recorded,
            } => {
                assert_eq!(loser_id, "p1");
                assert_eq!(winner_id, "p2");
                assert!(abandon_recorded);
                assert_eq!(surrender.survivors, vec!["u1", "u2"]);
                assert_eq!(surrender.casualties, vec!["u3"]);
                assert!(surrender.reward_penalty_pending_balance);
                assert!(surrender.roster_persisted);
            }
            other => panic!("unexpected outcome: {other:?}"),
        }
    }

    #[test]
    fn reconnect_at_exact_deadline_loses_to_timeout_while_1ms_before_succeeds() {
        let rosters = sample_rosters();

        let mut fsm_exact = DisconnectFsm::new("p1", "p2", DisconnectConfig::default());
        fsm_exact.on_disconnect("p1", 1_000, &rosters);
        assert_eq!(fsm_exact.on_reconnect("p1", 46_000, &rosters), DisconnectEventResult::Resolved);
        assert!(fsm_exact.is_resolved());

        let mut fsm_before = DisconnectFsm::new("p1", "p2", DisconnectConfig::default());
        fsm_before.on_disconnect("p1", 1_000, &rosters);
        assert_eq!(fsm_before.on_reconnect("p1", 45_999, &rosters), DisconnectEventResult::Active);
        assert!(!fsm_before.is_resolved());
    }

    #[test]
    fn duplicate_timeout_and_late_reconnect_are_idempotent() {
        let mut fsm = DisconnectFsm::new("p1", "p2", DisconnectConfig::default());
        let rosters = sample_rosters();

        fsm.on_disconnect("p1", 5_000, &rosters);
        assert_eq!(fsm.on_tick(60_000, &rosters), DisconnectEventResult::Resolved);
        assert_eq!(fsm.on_tick(90_000, &rosters), DisconnectEventResult::NoOp);
        assert_eq!(fsm.on_reconnect("p1", 95_000, &rosters), DisconnectEventResult::NoOp);
        assert_eq!(fsm.on_disconnect("p2", 96_000, &rosters), DisconnectEventResult::NoOp);
    }

    #[test]
    fn freeze_count_and_budget_caps_prevent_infinite_stall() {
        let cfg = DisconnectConfig {
            per_disconnect_window_ms: 40_000,
            total_freeze_budget_ms: 60_000,
            max_freezes_per_match: 2,
            ..DisconnectConfig::default()
        };
        let mut fsm = DisconnectFsm::new("p1", "p2", cfg);
        let rosters = sample_rosters();

        // Freeze 1: uses 35s -> 25s remaining, 1 freeze used
        assert_eq!(fsm.on_disconnect("p1", 0, &rosters), DisconnectEventResult::FrozenUntil { deadline_ms: 40_000 });
        assert_eq!(fsm.on_reconnect("p1", 35_000, &rosters), DisconnectEventResult::Active);

        // Freeze 2: capped to remaining 25s budget -> deadline 36k + 25k = 61k
        assert_eq!(fsm.on_disconnect("p1", 36_000, &rosters), DisconnectEventResult::FrozenUntil { deadline_ms: 61_000 });
        assert_eq!(fsm.on_reconnect("p1", 40_000, &rosters), DisconnectEventResult::Active);

        // Freeze 3: max_freezes_per_match == 2 exhausted -> immediate forfeit
        assert_eq!(fsm.on_disconnect("p1", 50_000, &rosters), DisconnectEventResult::Resolved);
        assert!(fsm.is_resolved());
    }

    #[test]
    fn dual_disconnect_resolves_earliest_deadline_or_mutual_forfeit_on_exact_tie() {
        let rosters = sample_rosters();

        // Staggered dual disconnect: earliest deadline (p1 @ 46_000) forfeits first
        let mut fsm = DisconnectFsm::new("p1", "p2", DisconnectConfig::default());
        fsm.on_disconnect("p1", 1_000, &rosters);
        fsm.on_disconnect("p2", 2_000, &rosters);
        assert_eq!(fsm.on_tick(46_500, &rosters), DisconnectEventResult::Resolved);
        match fsm.outcome().unwrap() {
            DisconnectOutcome::Forfeit { loser_id, .. } => assert_eq!(loser_id, "p1"),
            other => panic!("expected single forfeit for earliest expiry, got {other:?}"),
        }

        // Exact same deadline: MutualForfeit preserving both players' survivors
        let mut tie_fsm = DisconnectFsm::new("p1", "p2", DisconnectConfig::default());
        tie_fsm.on_disconnect("p1", 5_000, &rosters);
        tie_fsm.on_disconnect("p2", 5_000, &rosters);
        assert_eq!(tie_fsm.on_tick(50_000, &rosters), DisconnectEventResult::Resolved);
        match tie_fsm.outcome().unwrap() {
            DisconnectOutcome::MutualForfeit { surrendered } => {
                assert_eq!(surrendered.len(), 2);
                assert_eq!(surrendered[0].survivors, vec!["u1", "u2"]);
                assert_eq!(surrendered[1].survivors, vec!["v1"]);
            }
            other => panic!("expected MutualForfeit on tie, got {other:?}"),
        }
    }

    #[test]
    fn json_checkpoint_roundtrip_preserves_freeze_state_and_budgets() {
        let mut fsm = DisconnectFsm::new("p1", "p2", DisconnectConfig::default());
        let rosters = sample_rosters();
        fsm.on_disconnect("p1", 10_000, &rosters);
        fsm.on_reconnect("p1", 25_000, &rosters);
        fsm.on_disconnect("p2", 30_000, &rosters);

        let serialized = serde_json::to_string(&fsm).unwrap();
        let mut restored: DisconnectFsm = serde_json::from_str(&serialized).unwrap();
        assert_eq!(restored.budgets["p1"].remaining_budget_ms, 75_000);
        assert_eq!(restored.budgets["p1"].freezes_used, 1);
        assert!(restored.is_frozen());
        assert_eq!(restored.on_tick(75_000, &rosters), DisconnectEventResult::Resolved);
    }

    #[test]
    fn escalating_abandon_cooldown_ladder_saturates_at_max_tier() {
        let cfg = DisconnectConfig::default();
        assert_eq!(abandon_cooldown_secs(0, &cfg), 0);
        assert_eq!(abandon_cooldown_secs(1, &cfg), 60);
        assert_eq!(abandon_cooldown_secs(2, &cfg), 300);
        assert_eq!(abandon_cooldown_secs(3, &cfg), 900);
        assert_eq!(abandon_cooldown_secs(4, &cfg), 3_600);
        assert_eq!(abandon_cooldown_secs(99, &cfg), 3_600);
    }
}
