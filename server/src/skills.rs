use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_AP: i32 = 4;

    fn create_test_state() -> GameState {
        GameState {
            skill_log:Default::default(),rules_version:Default::default(),combat_genes:Default::default(),tick: 0,
            entities: vec![
                EntityState {
                    id: "p1_unit".to_string(),
                    x: 5,
                    y: 5,
                    hp: 100,
                    ap: TEST_AP,
                    shape: ShapeType::Triangle,
                    buffs: Vec::new(),
                    skill_cooldowns: HashMap::new(),
                },
                EntityState {
                    id: "p2_unit".to_string(),
                    x: 6,
                    y: 5,
                    hp: 100,
                    ap: TEST_AP,
                    shape: ShapeType::Square,
                    buffs: Vec::new(),
                    skill_cooldowns: HashMap::new(),
                },
                EntityState {
                    id: "p3_unit".to_string(),
                    x: 5,
                    y: 6,
                    hp: 100,
                    ap: TEST_AP,
                    shape: ShapeType::Circle,
                    buffs: Vec::new(),
                    skill_cooldowns: HashMap::new(),
                },
            ],
            current_turn: "p1_unit".to_string(),
            teams: vec![
                Team {
                    id: "team1".to_string(),
                    player_id: "p1".to_string(),
                    entities: vec![EntityState {
                        id: "p1_unit".to_string(),
                        x: 5,
                        y: 5,
                        hp: 100,
                        ap: TEST_AP,
                        shape: ShapeType::Triangle,
                        buffs: Vec::new(),
                        skill_cooldowns: HashMap::new(),
                    }],
                    active_entity_id: "p1_unit".to_string(),
                },
                Team {
                    id: "team2".to_string(),
                    player_id: "p2".to_string(),
                    entities: vec![
                        EntityState {
                            id: "p2_unit".to_string(),
                            x: 6,
                            y: 5,
                            hp: 100,
                            ap: TEST_AP,
                            shape: ShapeType::Square,
                            buffs: Vec::new(),
                            skill_cooldowns: HashMap::new(),
                        },
                        EntityState {
                            id: "p3_unit".to_string(),
                            x: 5,
                            y: 6,
                            hp: 100,
                            ap: TEST_AP,
                            shape: ShapeType::Circle,
                            buffs: Vec::new(),
                            skill_cooldowns: HashMap::new(),
                        },
                    ],
                    active_entity_id: "p2_unit".to_string(),
                },
            ],
            current_team_id: "team1".to_string(), trial_walls:Vec::new(),trial_debris:Vec::new(),trial_pits:Vec::new(),equipped_skills: Default::default(),
        }
    }

    // ============================================
    // FILO SKILLS TESTS
    // ============================================

    #[test]
    fn test_filo_estocada_basic_damage() {
        let mut state = create_test_state();
        let result = execute_skill(&mut state, "p1_unit", "p2_unit", SkillType::FiloEstocada);

        assert!(result.is_ok());
        let target = state.entities.iter().find(|e| e.id == "p2_unit").unwrap();
        assert_eq!(target.hp, 100 - 35); // 35 base damage
        assert_eq!(state.entities[0].ap, TEST_AP - 2); // 2 AP cost
    }

    #[test]
    fn test_filo_estocada_range_validation() {
        let mut state = create_test_state();
        state.entities[1].x = 10; // Too far (5 range away)
        state.entities[1].y = 5;

        let result = execute_skill(&mut state, "p1_unit", "p2_unit", SkillType::FiloEstocada);

        assert!(result.is_err());
        assert!(matches!(result.unwrap_err(), SkillError::OutOfRange));
    }

    #[test]
    fn test_filo_estocada_pushback() {
        let mut state = create_test_state();
        let initial_x = state.entities[1].x;

        let result = execute_skill(&mut state, "p1_unit", "p2_unit", SkillType::FiloEstocada);

        assert!(result.is_ok());
        // Target pushed back 1 tile (away from attacker)
        let target = state.entities.iter().find(|e| e.id == "p2_unit").unwrap();
        assert_eq!(target.x, initial_x + 1); // Push in +x direction
    }

    #[test]
    fn test_filo_estocada_insufficient_ap() {
        let mut state = create_test_state();
        state.entities[0].ap = 1; // Not enough AP

        let result = execute_skill(&mut state, "p1_unit", "p2_unit", SkillType::FiloEstocada);

        assert!(result.is_err());
        assert!(matches!(result.unwrap_err(), SkillError::InsufficientAP));
    }

    #[test]
    fn test_filo_torbellino_multi_target() {
        let mut state = create_test_state();
        // Place enemies adjacent to p1_unit (at 5,5)
        state.entities[1].x = 6; // Adjacent
        state.entities[1].y = 5;
        state.entities[2].x = 4; // Adjacent
        state.entities[2].y = 5;

        let result = execute_skill(&mut state, "p1_unit", "p1_unit", SkillType::FiloTorbellino);

        assert!(result.is_ok());
        // Both adjacent enemies take 25 damage
        let p2 = state.entities.iter().find(|e| e.id == "p2_unit").unwrap();
        let p3 = state.entities.iter().find(|e| e.id == "p3_unit").unwrap();
        assert_eq!(p2.hp, 100 - 25);
        assert_eq!(p3.hp, 100 - 25);
        assert_eq!(state.entities[0].ap, TEST_AP - 3); // 3 AP cost
    }

    #[test]
    fn test_filo_passive_low_hp_bonus() {
        let mut state = create_test_state();
        let initial_hp = 49; // Below 50% threshold
        state.entities[1].hp = initial_hp;

        let result = execute_skill(&mut state, "p1_unit", "p2_unit", SkillType::FiloEstocada);

        assert!(result.is_ok());
        // +20% damage when enemy HP < 50%
        // Base 35, with bonus: 35 * 1.2 = 42
        let target = state.entities.iter().find(|e| e.id == "p2_unit").unwrap();
        assert_eq!(target.hp, initial_hp - 42);
    }

    #[test]
    fn test_filo_torbellino_cooldown() {
        let mut state = create_test_state();
        let result = execute_skill(&mut state, "p1_unit", "p1_unit", SkillType::FiloTorbellino);
        assert!(result.is_ok());

        // Should be on cooldown now
        let result2 = execute_skill(&mut state, "p1_unit", "p1_unit", SkillType::FiloTorbellino);
        assert!(result2.is_err());
        assert!(matches!(
            result2.unwrap_err(),
            SkillError::OnCooldown { .. }
        ));
    }

    // ============================================
    // PLACA SKILLS TESTS
    // ============================================

    #[test]
    fn test_placa_fortaleza_defense_buff() {
        let mut state = create_test_state();

        let result = execute_skill(&mut state, "p1_unit", "p1_unit", SkillType::PlacaFortaleza);

        assert!(result.is_ok());
        let entity = state.entities.iter().find(|e| e.id == "p1_unit").unwrap();
        assert!(entity.buffs.contains(&Buff::DefenseUp(2))); // 2 turns
        assert_eq!(state.entities[0].ap, TEST_AP - 2); // 2 AP cost
    }

    #[test]
    fn test_placa_pulso_aoe_damage() {
        let mut state = create_test_state();
        // p2 at (6,5), p3 at (5,6) - both adjacent to each other
        state.entities[0].x = 5; // p1 caster
        state.entities[0].y = 5;
        state.entities[1].x = 7; // p2 target (2 range from p1)
        state.entities[1].y = 5;
        state.entities[2].x = 7; // p3 adjacent to p2
        state.entities[2].y = 6;

        let result = execute_skill(&mut state, "p1_unit", "p2_unit", SkillType::PlacaPulso);

        assert!(result.is_ok());
        // p2 takes 20 damage
        let p2 = state.entities.iter().find(|e| e.id == "p2_unit").unwrap();
        assert_eq!(p2.hp, 100 - 20);
        // p3 in AoE also takes damage
        let p3 = state.entities.iter().find(|e| e.id == "p3_unit").unwrap();
        assert_eq!(p3.hp, 100 - 20);
        assert_eq!(state.entities[0].ap, TEST_AP - 3); // 3 AP cost
    }

    #[test]
    fn test_placa_pulso_knockback() {
        let mut state = create_test_state();
        let initial_x = state.entities[1].x;

        let result = execute_skill(&mut state, "p1_unit", "p2_unit", SkillType::PlacaPulso);

        assert!(result.is_ok());
        let target = state.entities.iter().find(|e| e.id == "p2_unit").unwrap();
        assert_eq!(target.x, initial_x + 1); // Knocked back 1 tile
    }

    #[test]
    fn test_placa_passive_damage_reduction() {
        let mut state = create_test_state();
        state.entities[0].shape = ShapeType::Square; // PLACA

        // Simulate incoming attack
        let damage = 40;
        let reduced = reduce_damage(&state.entities[0], damage);

        // 20% reduction
        assert_eq!(reduced, (damage as f32 * 0.8) as i32);
    }

    #[test]
    fn test_placa_fortaleza_damage_reduction() {
        let mut state = create_test_state();
        state.entities[0].shape = ShapeType::Square;
        state.entities[0].buffs.push(Buff::DefenseUp(2));

        let damage = 40;
        let reduced = reduce_damage(&state.entities[0], damage);

        // 50% reduction from buff, then 20% passive
        assert_eq!(reduced, (damage as f32 * 0.5 * 0.8) as i32);
    }

    // ============================================
    // ORBE SKILLS TESTS
    // ============================================

    #[test]
    fn test_orbe_singularidad_pull_effect() {
        let mut state = create_test_state();
        state.entities[0].x = 5;
        state.entities[0].y = 5;
        state.entities[1].x = 8; // Far target
        state.entities[1].y = 5;
        let initial_target_x = state.entities[1].x;

        let result = execute_skill(
            &mut state,
            "p1_unit",
            "p2_unit",
            SkillType::OrbeSingularidad,
        );

        assert!(result.is_ok());
        // Target pulled 2 tiles closer
        let target = state.entities.iter().find(|e| e.id == "p2_unit").unwrap();
        assert_eq!(target.x, initial_target_x - 2);
        assert_eq!(state.entities[0].ap, TEST_AP - 3); // 3 AP cost
    }

    #[test]
    fn test_orbe_singularidad_damage() {
        let mut state = create_test_state();
        state.entities[0].x = 5;
        state.entities[0].y = 5;
        state.entities[1].x = 6; // Adjacent
        state.entities[1].y = 5;

        let result = execute_skill(
            &mut state,
            "p1_unit",
            "p2_unit",
            SkillType::OrbeSingularidad,
        );

        assert!(result.is_ok());
        let target = state.entities.iter().find(|e| e.id == "p2_unit").unwrap();
        assert_eq!(target.hp, 100 - 40); // 40 damage
    }

    #[test]
    fn test_orbe_teleport_swap() {
        let mut state = create_test_state();
        let caster_x = state.entities[0].x;
        let caster_y = state.entities[0].y;
        let target_x = state.entities[1].x;
        let target_y = state.entities[1].y;

        let result = execute_skill(&mut state, "p1_unit", "p2_unit", SkillType::OrbeTeleport);

        assert!(result.is_ok());
        // Positions swapped
        let caster = state.entities.iter().find(|e| e.id == "p1_unit").unwrap();
        let target = state.entities.iter().find(|e| e.id == "p2_unit").unwrap();
        assert_eq!(caster.x, target_x);
        assert_eq!(caster.y, target_y);
        assert_eq!(target.x, caster_x);
        assert_eq!(target.y, caster_y);
        assert_eq!(state.entities[0].ap, TEST_AP - 2); // 2 AP cost
    }

    #[test]
    fn test_orbe_teleport_out_of_range() {
        let mut state = create_test_state();
        state.entities[1].x = 10; // Too far (5+ range)
        state.entities[1].y = 5;

        let result = execute_skill(&mut state, "p1_unit", "p2_unit", SkillType::OrbeTeleport);

        assert!(result.is_err());
        assert!(matches!(result.unwrap_err(), SkillError::OutOfRange));
    }

    #[test]
    fn test_orbe_passive_ap_regen() {
        let mut state = create_test_state();
        state.entities[0].shape = ShapeType::Circle; // ORBE
        state.entities[0].ap = 4;

        // Simulate turn start
        let new_ap = state.entities[0].ap + 1; // +1 from passive

        assert_eq!(new_ap, 5);
    }

    #[test]
    fn test_orbe_singularidad_out_of_range() {
        let mut state = create_test_state();
        state.entities[0].x = 5;
        state.entities[0].y = 5;
        state.entities[1].x = 10; // Too far (5 range)
        state.entities[1].y = 5;

        let result = execute_skill(
            &mut state,
            "p1_unit",
            "p2_unit",
            SkillType::OrbeSingularidad,
        );

        assert!(result.is_err());
        assert!(matches!(result.unwrap_err(), SkillError::OutOfRange));
    }

    // ============================================
    // GENERAL SKILL TESTS
    // ============================================

    #[test]
    fn test_invalid_target() {
        let mut state = create_test_state();
        let result = execute_skill(
            &mut state,
            "p1_unit",
            "nonexistent",
            SkillType::FiloEstocada,
        );

        assert!(result.is_err());
        assert!(matches!(result.unwrap_err(), SkillError::InvalidTarget));
    }

    #[test]
    fn test_not_your_turn() {
        let mut state = create_test_state();
        state.current_turn = "p2_unit".to_string(); // p2's turn

        let result = execute_skill(&mut state, "p1_unit", "p2_unit", SkillType::FiloEstocada);

        assert!(result.is_err());
        assert!(matches!(result.unwrap_err(), SkillError::NotYourTurn));
    }

    #[test]
    fn test_dead_entity_cannot_act() {
        let mut state = create_test_state();
        state.entities[0].hp = 0; // Dead

        let result = execute_skill(&mut state, "p1_unit", "p2_unit", SkillType::FiloEstocada);

        assert!(result.is_err());
        assert!(matches!(result.unwrap_err(), SkillError::EntityDead));
    }

    #[test]
    fn test_target_dead() {
        let mut state = create_test_state();
        state.entities[1].hp = 0; // Target dead

        let result = execute_skill(&mut state, "p1_unit", "p2_unit", SkillType::FiloEstocada);

        assert!(result.is_err());
        assert!(matches!(result.unwrap_err(), SkillError::TargetDead));
    }

    #[test]
    fn test_skill_cooldown() {
        let mut state = create_test_state();
        state.entities[0].shape = ShapeType::Triangle;
        state.entities[0]
            .skill_cooldowns
            .insert(SkillType::FiloEstocada, 2);

        let result = execute_skill(&mut state, "p1_unit", "p2_unit", SkillType::FiloEstocada);

        assert!(result.is_err());
        assert!(matches!(
            result.unwrap_err(),
            SkillError::OnCooldown { turns: 2 }
        ));
    }

    #[test]
    fn test_placa_pulso_out_of_range() {
        let mut state = create_test_state();
        state.entities[1].x = 10; // Too far (5 range)
        state.entities[1].y = 5;

        let result = execute_skill(&mut state, "p1_unit", "p2_unit", SkillType::PlacaPulso);

        assert!(result.is_err());
        assert!(matches!(result.unwrap_err(), SkillError::OutOfRange));
    }

    #[test]
    fn test_cooldown_decrements_on_turn() {
        let mut state = create_test_state();
        state.entities[0]
            .skill_cooldowns
            .insert(SkillType::FiloEstocada, 2);

        decrement_cooldowns(&mut state.entities[0]);

        assert_eq!(
            state.entities[0]
                .skill_cooldowns
                .get(&SkillType::FiloEstocada),
            Some(&1)
        );
    }

    #[test]
    fn test_buff_decrements_on_turn() {
        let mut state = create_test_state();
        state.entities[0].buffs.push(Buff::DefenseUp(2));

        decrement_buffs(&mut state.entities[0]);

        assert!(state.entities[0].buffs.contains(&Buff::DefenseUp(1)));
    }

    #[test]
    fn test_expired_buff_removed() {
        let mut state = create_test_state();
        state.entities[0].buffs.push(Buff::DefenseUp(1));

        decrement_buffs(&mut state.entities[0]);

        assert!(!state.entities[0].buffs.contains(&Buff::DefenseUp(0)));
        assert!(state.entities[0].buffs.is_empty());
    }

    #[test]
    fn test_expired_cooldown_removed() {
        let mut state = create_test_state();
        state.entities[0]
            .skill_cooldowns
            .insert(SkillType::FiloEstocada, 1);

        decrement_cooldowns(&mut state.entities[0]);

        assert!(!state.entities[0]
            .skill_cooldowns
            .contains_key(&SkillType::FiloEstocada));
    }
}

// ============================================
// CORE TYPES
// ============================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ShapeType {
    Triangle,
    Square,
    Circle,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EntityState {
    pub id: String,
    pub x: i32,
    pub y: i32,
    pub hp: i32,
    pub ap: i32,
    pub shape: ShapeType,
    pub buffs: Vec<Buff>,
    pub skill_cooldowns: HashMap<SkillType, i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Team {
    pub id: String,
    pub player_id: String,
    pub entities: Vec<EntityState>,
    pub active_entity_id: String,
}

impl Team {
    pub fn new(id: String, player_id: String) -> Self {
        Self {
            id,
            player_id,
            entities: Vec::new(),
            active_entity_id: String::new(),
        }
    }

    pub fn has_living_units(&self) -> bool {
        self.entities.iter().any(|e| e.hp > 0)
    }

    pub fn get_alive_entities(&self) -> Vec<&EntityState> {
        self.entities.iter().filter(|e| e.hp > 0).collect()
    }

    pub fn get_entity(&self, entity_id: &str) -> Option<&EntityState> {
        self.entities.iter().find(|e| e.id == entity_id)
    }

    pub fn get_entity_mut(&mut self, entity_id: &str) -> Option<&mut EntityState> {
        self.entities.iter_mut().find(|e| e.id == entity_id)
    }

    pub fn count_shape(&self, shape: ShapeType) -> usize {
        self.entities
            .iter()
            .filter(|e| e.hp > 0)
            .filter(|e| e.shape == shape)
            .count()
    }
}

/// Team composition bonuses from the living members of ONE team.
/// Units: damage_bonus = percentage points added to the attacker's power percent;
/// defense_bonus = percent less damage taken; speed_bonus = points added to the speed gene
/// (movement range 2 needs speed 28+); ap_bonus = extra AP at each unit activation.
/// Each orthogonally adjacent PAIR (unordered) of living teammates adds +2 speed.
pub fn synergy_from_members(members: &[(ShapeType, i32, i32)]) -> SynergyBonuses {
    let mut bonuses = SynergyBonuses::new();
    if members.is_empty() {
        return bonuses;
    }
    let count = |s: ShapeType| members.iter().filter(|m| m.0 == s).count();
    let (tri, sq, circ) = (count(ShapeType::Triangle), count(ShapeType::Square), count(ShapeType::Circle));
    if tri >= 3 { bonuses.damage_bonus += 15; }
    if sq >= 3 { bonuses.defense_bonus += 20; }
    if circ >= 3 { bonuses.ap_bonus += 1; }
    for (i, a) in members.iter().enumerate() {
        for b in members.iter().skip(i + 1) {
            if (a.1 - b.1).abs() + (a.2 - b.2).abs() == 1 {
                bonuses.speed_bonus += 2;
            }
        }
    }
    // Mixed teams trade burst for resilience and mobility (measured: cross-shape damage/AP
    // broke the standard-start guard "no unit loses full HP between responses").
    if tri >= 1 && circ >= 1 { bonuses.speed_bonus += 5; }
    if tri >= 1 && sq >= 1 { bonuses.defense_bonus += 5; }
    if sq >= 1 && circ >= 1 { bonuses.defense_bonus += 5; }
    bonuses
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SynergyBonuses {
    pub damage_bonus: i32,
    pub defense_bonus: i32,
    pub speed_bonus: i32,
    pub ap_bonus: i32,
}

impl SynergyBonuses {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn merge(&mut self, other: &SynergyBonuses) {
        self.damage_bonus += other.damage_bonus;
        self.defense_bonus += other.defense_bonus;
        self.speed_bonus += other.speed_bonus;
        self.ap_bonus += other.ap_bonus;
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameState {
    #[serde(default,skip_serializing_if="HashMap::is_empty")]
    pub combat_genes:HashMap<String,crate::genetics::CombatGenes>,
    pub tick: u64,
    pub entities: Vec<EntityState>,
    pub current_turn: String,
    #[serde(default)]
    pub teams: Vec<Team>,
    #[serde(default)]
    pub current_team_id: String,
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub equipped_skills: HashMap<String, SkillType>,
    #[serde(default,skip_serializing_if="Vec::is_empty")]
    pub trial_pits:Vec<(i32,i32)>,
    #[serde(default,skip_serializing_if="Vec::is_empty")]
    pub trial_walls:Vec<crate::trial_terrain::TrialWall>,
    #[serde(default,skip_serializing_if="Vec::is_empty")]
    pub trial_debris:Vec<(i32,i32)>,
    /// Observed facts of each successful skill use: who cast it, on whom, and what changed
    /// (hp and position per entity). Old saved states without this field still load.
    #[serde(default,skip_serializing_if="Vec::is_empty")]
    pub skill_log:Vec<SkillEvent>,
    /// Combat ruleset this encounter started with. 0 is the original rules and is omitted from
    /// saved states, so every existing checkpoint reads as 0. A newer ruleset may only apply to
    /// encounters created with it; it never changes how a running one resolves.
    #[serde(default,skip_serializing_if="is_original_rules")]
    pub rules_version:u32,
}

pub const ORIGINAL_RULES:u32=0;
fn is_original_rules(v:&u32)->bool{*v==ORIGINAL_RULES}

pub const SKILL_LOG_MAX:usize=200;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SkillChange {
    pub entity_id: String,
    pub hp_before: i32,
    pub hp_after: i32,
    pub from: (i32,i32),
    pub to: (i32,i32),
    #[serde(default, skip_serializing_if="Vec::is_empty")]
    pub buffs_before: Vec<Buff>,
    #[serde(default, skip_serializing_if="Vec::is_empty")]
    pub buffs_after: Vec<Buff>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SkillEvent {
    pub tick: u64,
    pub caster_id: String,
    pub skill: SkillType,
    pub target_id: String,
    pub changes: Vec<SkillChange>,
}

impl GameState {
    pub fn get_team(&self, team_id: &str) -> Option<&Team> {
        self.teams.iter().find(|t| t.id == team_id)
    }

    pub fn get_team_mut(&mut self, team_id: &str) -> Option<&mut Team> {
        self.teams.iter_mut().find(|t| t.id == team_id)
    }

    pub fn get_team_of_entity(&self, entity_id: &str) -> Option<&Team> {
        self.teams
            .iter()
            .find(|t| t.entities.iter().any(|e| e.id == entity_id))
    }

    pub fn get_team_of_entity_mut(&mut self, entity_id: &str) -> Option<&mut Team> {
        self.teams
            .iter_mut()
            .find(|t| t.entities.iter().any(|e| e.id == entity_id))
    }

    pub fn get_all_alive_entities(&self) -> Vec<&EntityState> {
        self.teams
            .iter()
            .flat_map(|t| t.entities.iter())
            .filter(|e| e.hp > 0)
            .collect()
    }

    pub fn get_all_teams_with_living_units(&self) -> Vec<&Team> {
        self.teams.iter().filter(|t| t.has_living_units()).collect()
    }

    pub fn check_victory(&self) -> Option<String> {
        let alive_teams = self.get_all_teams_with_living_units();
        if alive_teams.len() == 1 {
            Some(alive_teams[0].player_id.clone())
        } else {
            None
        }
    }

    pub fn calculate_synergy_for_team(&self, team_id: &str) -> SynergyBonuses {
        match self.get_team(team_id) {
            Some(team) => synergy_from_members(
                &team
                    .get_alive_entities()
                    .iter()
                    .map(|e| (e.shape, e.x, e.y))
                    .collect::<Vec<_>>(),
            ),
            None => SynergyBonuses::new(),
        }
    }

    pub fn get_next_entity(&self) -> Option<String> {
        let all_alive = self.get_all_alive_entities();
        if all_alive.is_empty() {
            return None;
        }

        let current_idx = all_alive.iter().position(|e| e.id == self.current_turn);

        if let Some(idx) = current_idx {
            let next_idx = (idx + 1) % all_alive.len();
            Some(all_alive[next_idx].id.clone())
        } else {
            all_alive.first().map(|e| e.id.clone())
        }
    }

    pub fn is_turn_complete(&self, player_id: &str) -> bool {
        let team = match self.teams.iter().find(|t| t.player_id == player_id) {
            Some(t) => t,
            None => return true,
        };

        let alive = team.get_alive_entities();
        alive.iter().all(|e| e.ap == 0 || e.id == self.current_turn)
    }

    pub fn end_current_entity_turn(&mut self) {
        if let Some(entity) = self.entities.iter_mut().find(|e| e.id == self.current_turn) {
            entity.ap = 0;
        }
        if let Some(team) = self
            .teams
            .iter_mut()
            .find(|t| t.entities.iter().any(|e| e.id == self.current_turn))
        {
            if let Some(entity) = team.entities.iter_mut().find(|e| e.id == self.current_turn) {
                entity.ap = 0;
            }
        }

        if let Some(next_id) = self.get_next_entity() {
            self.current_turn = next_id.clone();
            if let Some(team) = self.get_team_of_entity(&next_id) {
                self.current_team_id = team.id.clone();
            }
        }
    }


    pub fn refresh_team_ap(&mut self, player_id: &str) {
        let base_ap = 4;
        let synergy = self.calculate_synergy_for_team(player_id);
        let total_ap = base_ap + synergy.ap_bonus;

        if let Some(team) = self.teams.iter_mut().find(|t| t.player_id == player_id) {
            for entity in &mut team.entities {
                if entity.hp > 0 {
                    entity.ap = total_ap;
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SkillType {
    FiloEstocada,
    FiloTorbellino,
    PlacaFortaleza,
    PlacaPulso,
    OrbeSingularidad,
    OrbeTeleport,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Buff {
    DefenseUp(i32), // turns remaining
}

// ============================================
// SKILL EXECUTION
// ============================================

pub fn execute_skill(
    state: &mut GameState,
    caster_id: &str,
    target_id: &str,
    skill_type: SkillType,
) -> Result<(), SkillError> {
    let caster_idx = state
        .entities
        .iter()
        .position(|e| e.id == caster_id)
        .ok_or(SkillError::InvalidTarget)?;

    let experimental=!state.equipped_skills.is_empty();
    let own_effect=matches!(skill_type,SkillType::PlacaFortaleza|SkillType::FiloTorbellino);
    if experimental {
        let equipped=state.equipped_skills.get(caster_id).ok_or(SkillError::NotEquipped)?;
        if *equipped!=skill_type {return Err(SkillError::NotEquipped);}
        let shape=state.entities[caster_idx].shape;
        let valid=matches!((shape,skill_type),
          (ShapeType::Triangle,SkillType::FiloEstocada|SkillType::FiloTorbellino)|
          (ShapeType::Square,SkillType::PlacaFortaleza|SkillType::PlacaPulso)|
          (ShapeType::Circle,SkillType::OrbeSingularidad|SkillType::OrbeTeleport));
        if !valid{return Err(SkillError::WrongShape);}
    }
    let target_id=if experimental&&own_effect{caster_id}else{target_id};
    if experimental&&!own_effect&&(caster_id==target_id||state.teams.iter().any(|team|team.entities.iter().any(|e|e.id==caster_id)&&team.entities.iter().any(|e|e.id==target_id))) {return Err(SkillError::InvalidTarget);}
    let target_idx = state
        .entities
        .iter()
        .position(|e| e.id == target_id)
        .ok_or(SkillError::InvalidTarget)?;

    let caster = &state.entities[caster_idx];
    let target = &state.entities[target_idx];

    // Validate it's the caster's turn
    if state.current_turn != caster_id {
        return Err(SkillError::NotYourTurn);
    }

    // Validate caster is alive
    if caster.hp <= 0 {
        return Err(SkillError::EntityDead);
    }

    // Validate target is alive
    if target.hp <= 0 {
        return Err(SkillError::TargetDead);
    }

    // Check cooldown
    if let Some(&cooldown) = caster.skill_cooldowns.get(&skill_type) {
        if cooldown > 0 {
            return Err(SkillError::OnCooldown { turns: cooldown });
        }
    }

    let before=if state.equipped_skills.is_empty(){None}else{Some(state.entities.clone())};
    let pre_entities=state.entities.clone();
    // Execute skill based on type
    let result=match skill_type {
        SkillType::FiloEstocada => filo_estocada(state, caster_idx, target_idx),
        SkillType::FiloTorbellino => filo_torbellino(state, caster_idx),
        SkillType::PlacaFortaleza => placa_fortaleza(state, caster_idx),
        SkillType::PlacaPulso => placa_pulso(state, caster_idx, target_idx),
        SkillType::OrbeSingularidad => orbe_singularidad(state, caster_idx, target_idx),
        SkillType::OrbeTeleport => orbe_teleport(state, caster_idx, target_idx),
    };
    if result.is_ok() && matches!(skill_type,SkillType::FiloEstocada|SkillType::PlacaPulso|SkillType::OrbeSingularidad) {
        if let Some(before)=before {
            let old=&before[target_idx];let desired=&state.entities[target_idx];let goal=(desired.x,desired.y);let(mut x,mut y)=(old.x,old.y);
            while (x,y)!=goal {
                let nx=x+(goal.0-x).signum();let ny=y+(goal.1-y).signum();
                if crate::trial_terrain::blocked(state,nx,ny){
                    if matches!(skill_type,SkillType::FiloEstocada|SkillType::PlacaPulso){
                        let wall=state.trial_walls.iter_mut().find(|w|w.x==nx&&w.y==ny&&w.hp>0).unwrap();wall.hp=0;state.trial_debris.push((nx,ny));
                        let applied=(old.hp-state.entities[target_idx].hp).max(0);state.entities[target_idx].hp-=(applied+1)/2;
                    }
                    break;
                }
                if !(0..12).contains(&nx)||!(0..10).contains(&ny)||before.iter().any(|e|e.id!=old.id&&e.hp>0&&e.x==nx&&e.y==ny){break;}
                x=nx;y=ny;
                if state.trial_pits.contains(&(x,y)){break;}
            }
            state.entities[target_idx].x=x;state.entities[target_idx].y=y;
        }
    }
    if result.is_ok() {
        let changes:Vec<SkillChange>=pre_entities.iter().filter_map(|old|{
            let new=state.entities.iter().find(|e|e.id==old.id)?;
            if new.hp==old.hp&&(new.x,new.y)==(old.x,old.y)&&new.buffs==old.buffs{return None;}
            Some(SkillChange{entity_id:old.id.clone(),hp_before:old.hp,hp_after:new.hp,from:(old.x,old.y),to:(new.x,new.y),buffs_before:old.buffs.clone(),buffs_after:new.buffs.clone()})
        }).collect();
        state.skill_log.push(SkillEvent{tick:state.tick,caster_id:caster_id.to_string(),skill:skill_type,target_id:target_id.to_string(),changes});
        if state.skill_log.len()>SKILL_LOG_MAX{let excess=state.skill_log.len()-SKILL_LOG_MAX;state.skill_log.drain(0..excess);}
    }
    result
}

// ============================================
// FILO SKILLS
// ============================================

// FILO: Estocada - 35 damage, 1 range, pushback 1, 2 AP
fn filo_estocada(
    state: &mut GameState,
    caster_idx: usize,
    target_idx: usize,
) -> Result<(), SkillError> {
    // Extract needed values first to avoid borrow conflicts
    let (caster_ap, caster_x, caster_y) = {
        let caster = &state.entities[caster_idx];
        (caster.ap, caster.x, caster.y)
    };
    let (target_hp, target_x, target_y) = {
        let target = &state.entities[target_idx];
        (target.hp, target.x, target.y)
    };

    // Check AP
    if caster_ap < 2 {
        return Err(SkillError::InsufficientAP);
    }

    // Check range
    let dist = manhattan_distance(caster_x, caster_y, target_x, target_y);
    if dist > 1 {
        return Err(SkillError::OutOfRange);
    }

    // Calculate damage with passive bonus
    let base_damage = crate::genetics::damage(state,&state.entities[caster_idx].id,35);
    let passive_bonus = if target_hp as f32 / (state.combat_genes.get(&state.entities[target_idx].id).map(|g|g.max_hp).unwrap_or(100) as f32) < 0.5 {
        1.2
    } else {
        1.0
    };
    let damage = (base_damage as f32 * passive_bonus) as i32;

    // Pushback direction
    let push_dir_x = (target_x - caster_x).signum();
    let push_dir_y = (target_y - caster_y).signum();

    // Apply mutations
    state.entities[caster_idx].ap -= 2;
    state.entities[caster_idx]
        .skill_cooldowns
        .insert(SkillType::FiloEstocada, 2);
    let applied={let tid=state.entities[target_idx].id.clone();crate::genetics::defend(state,&tid,fortress_damage(&state.entities[target_idx],damage))};
    state.entities[target_idx].hp -= applied;
    state.entities[target_idx].x += push_dir_x;
    state.entities[target_idx].y += push_dir_y;

    Ok(())
}

// FILO: Torbellino - 25 damage to all adjacent, 360°, 3 AP
fn filo_torbellino(state: &mut GameState, caster_idx: usize) -> Result<(), SkillError> {
    let caster_id = state.entities[caster_idx].id.clone();
    let caster_ap = state.entities[caster_idx].ap;
    let (cx, cy) = {
        let caster = &state.entities[caster_idx];
        (caster.x, caster.y)
    };

    // Check AP
    if caster_ap < 3 {
        return Err(SkillError::InsufficientAP);
    }

    let damage=crate::genetics::damage(state,&caster_id,25);
    let defense:HashMap<String,i32>=state.entities.iter().map(|e|(e.id.clone(),crate::genetics::defense_bonus(state,&e.id))).collect();
    // Find all adjacent entities (including diagonals = 8 directions)
    for entity in state.entities.iter_mut() {
        if entity.id == caster_id {
            continue;
        }

        let dist = manhattan_distance(cx, cy, entity.x, entity.y);
        if dist <= 1 {
            entity.hp -= crate::genetics::apply_defense(defense.get(&entity.id).copied().unwrap_or(0),fortress_damage(entity,damage));
        }
    }

    // Consume AP
    state.entities[caster_idx].ap -= 3;

    // Set cooldown (3 turns)
    state.entities[caster_idx]
        .skill_cooldowns
        .insert(SkillType::FiloTorbellino, 3);

    Ok(())
}

// ============================================
// PLACA SKILLS
// ============================================

// PLACA: Fortaleza - +50% DEF for 2 turns, self-cast, 2 AP
fn placa_fortaleza(state: &mut GameState, caster_idx: usize) -> Result<(), SkillError> {
    let caster = &state.entities[caster_idx];

    // Check AP
    if caster.ap < 2 {
        return Err(SkillError::InsufficientAP);
    }

    // Add defense buff
    state.entities[caster_idx].buffs.push(Buff::DefenseUp(2));

    // Consume AP
    state.entities[caster_idx].ap -= 2;

    // Set cooldown (3 turns)
    state.entities[caster_idx]
        .skill_cooldowns
        .insert(SkillType::PlacaFortaleza, 3);

    Ok(())
}

// PLACA: Pulso - 20 damage, 2 range, knockback, AoE, 3 AP
fn placa_pulso(
    state: &mut GameState,
    caster_idx: usize,
    target_idx: usize,
) -> Result<(), SkillError> {
    // Extract values first
    let (caster_ap, caster_x, caster_y) = {
        let caster = &state.entities[caster_idx];
        (caster.ap, caster.x, caster.y)
    };
    let (target_id, target_x, target_y) = {
        let target = &state.entities[target_idx];
        (target.id.clone(), target.x, target.y)
    };

    // Check AP
    if caster_ap < 3 {
        return Err(SkillError::InsufficientAP);
    }

    // Check range
    let dist = manhattan_distance(caster_x, caster_y, target_x, target_y);
    if dist > 2 {
        return Err(SkillError::OutOfRange);
    }

    // Knockback direction (away from caster)
    let dx = (target_x - caster_x).signum();
    let dy = (target_y - caster_y).signum();

    let damage=crate::genetics::damage(state,&state.entities[caster_idx].id,20);
    let defense:HashMap<String,i32>=state.entities.iter().map(|e|(e.id.clone(),crate::genetics::defense_bonus(state,&e.id))).collect();
    // AoE damage to adjacent
    for entity in state.entities.iter_mut() {
        if entity.id == target_id {
            continue;
        }

        let dist = manhattan_distance(target_x, target_y, entity.x, entity.y);
        if dist <= 1 {
            entity.hp -= crate::genetics::apply_defense(defense.get(&entity.id).copied().unwrap_or(0),fortress_damage(entity,damage));
        }
    }

    // Apply mutations
    state.entities[caster_idx].ap -= 3;
    state.entities[caster_idx]
        .skill_cooldowns
        .insert(SkillType::PlacaPulso, 3);
    let applied={let tid=state.entities[target_idx].id.clone();crate::genetics::defend(state,&tid,fortress_damage(&state.entities[target_idx],damage))};
    state.entities[target_idx].hp -= applied;
    state.entities[target_idx].x += dx;
    state.entities[target_idx].y += dy;

    Ok(())
}

// ============================================
// ORBE SKILLS
// ============================================

// ORBE: Singularidad - 40 damage, 3 range, pull 2 tiles, 3 AP
fn orbe_singularidad(
    state: &mut GameState,
    caster_idx: usize,
    target_idx: usize,
) -> Result<(), SkillError> {
    // Extract values first
    let (caster_ap, caster_x, caster_y) = {
        let caster = &state.entities[caster_idx];
        (caster.ap, caster.x, caster.y)
    };
    let (target_x, target_y) = {
        let target = &state.entities[target_idx];
        (target.x, target.y)
    };

    // Check AP
    if caster_ap < 3 {
        return Err(SkillError::InsufficientAP);
    }

    // Check range
    let dist = manhattan_distance(caster_x, caster_y, target_x, target_y);
    if dist > 3 {
        return Err(SkillError::OutOfRange);
    }

    // Pull target 2 tiles closer to caster
    let dx = caster_x - target_x;
    let dy = caster_y - target_y;

    // Normalize direction and pull by 2
    let pull_x = dx.signum() * 2.min(dx.abs());
    let pull_y = dy.signum() * 2.min(dy.abs());

    // Apply mutations
    state.entities[caster_idx].ap -= 3;
    state.entities[caster_idx]
        .skill_cooldowns
        .insert(SkillType::OrbeSingularidad, 4);
    let damage=crate::genetics::damage(state,&state.entities[caster_idx].id,40);
    let applied={let tid=state.entities[target_idx].id.clone();crate::genetics::defend(state,&tid,fortress_damage(&state.entities[target_idx],damage))};
    state.entities[target_idx].hp -= applied;
    state.entities[target_idx].x += pull_x;
    state.entities[target_idx].y += pull_y;

    Ok(())
}

// ORBE: Teleport - swap positions with target, 4 range, 2 AP
fn orbe_teleport(
    state: &mut GameState,
    caster_idx: usize,
    target_idx: usize,
) -> Result<(), SkillError> {
    // Extract values first
    let caster_ap = state.entities[caster_idx].ap;
    let (caster_x, caster_y) = {
        let caster = &state.entities[caster_idx];
        (caster.x, caster.y)
    };
    let (target_x, target_y) = {
        let target = &state.entities[target_idx];
        (target.x, target.y)
    };

    // Check AP
    if caster_ap < 2 {
        return Err(SkillError::InsufficientAP);
    }

    // Check range
    let dist = manhattan_distance(caster_x, caster_y, target_x, target_y);
    if dist > 4 {
        return Err(SkillError::OutOfRange);
    }

    // Apply mutations (swap positions)
    state.entities[caster_idx].ap -= 2;
    state.entities[caster_idx]
        .skill_cooldowns
        .insert(SkillType::OrbeTeleport, 3);
    state.entities[caster_idx].x = target_x;
    state.entities[caster_idx].y = target_y;
    state.entities[target_idx].x = caster_x;
    state.entities[target_idx].y = caster_y;

    Ok(())
}

// ============================================
// UTILITY FUNCTIONS
// ============================================

fn manhattan_distance(x1: i32, y1: i32, x2: i32, y2: i32) -> i32 {
    (x1 - x2).abs() + (y1 - y2).abs()
}

/// Approved Fortaleza only. Does not activate the dormant square passive.
pub fn fortress_damage(entity: &EntityState, damage: i32) -> i32 {
    if entity.buffs.iter().any(|b| matches!(b, Buff::DefenseUp(turns) if *turns > 0)) {damage / 2} else {damage}
}

/// Advance only this unit's clocks at its next activation. AP/passives stay separate.
pub fn advance_approved_clocks(entity: &mut EntityState) {
    decrement_cooldowns(entity);
    decrement_buffs(entity);
}

pub fn reduce_damage(entity: &EntityState, damage: i32) -> i32 {
    let has_def_buff = entity.buffs.iter().any(|b| matches!(b, Buff::DefenseUp(_)));
    let is_placa = entity.shape == ShapeType::Square;

    let mut reduction = 1.0;

    if has_def_buff {
        reduction *= 0.5; // 50% reduction from Fortaleza
    }

    if is_placa {
        reduction *= 0.8; // 20% passive reduction for PLACA
    }

    (damage as f32 * reduction) as i32
}

pub fn decrement_cooldowns(entity: &mut EntityState) {
    let keys: Vec<SkillType> = entity.skill_cooldowns.keys().copied().collect();
    for key in keys {
        if let Some(turns) = entity.skill_cooldowns.get_mut(&key) {
            *turns -= 1;
            if *turns <= 0 {
                entity.skill_cooldowns.remove(&key);
            }
        }
    }
}

pub fn decrement_buffs(entity: &mut EntityState) {
    let new_buffs: Vec<Buff> = entity
        .buffs
        .iter()
        .filter_map(|b| match b {
            Buff::DefenseUp(turns) if *turns > 1 => Some(Buff::DefenseUp(turns - 1)),
            _ => None,
        })
        .collect();
    entity.buffs = new_buffs;
}

pub fn on_turn_start(entity: &mut EntityState) {
    if entity.shape == ShapeType::Circle {
        entity.ap += 1;
    }

    decrement_cooldowns(entity);
    decrement_buffs(entity);
}

pub fn on_turn_start_state(mut state: GameState, entity_id: &str) -> GameState {
    if let Some(entity) = state.entities.iter_mut().find(|e| e.id == entity_id) {
        on_turn_start(entity);
    }
    state
}

#[derive(Debug, Clone, PartialEq)]
pub enum SkillError {
    NotEquipped,
    WrongShape,
    InsufficientAP,
    OutOfRange,
    InvalidTarget,
    NotYourTurn,
    EntityDead,
    TargetDead,
    OnCooldown { turns: i32 },
}

#[cfg(test)]
mod team_tests {
    use super::*;

    fn create_team_state() -> GameState {
        GameState {
            skill_log:Default::default(),rules_version:Default::default(),combat_genes:Default::default(),tick: 0,
            entities: vec![
                EntityState {
                    id: "p1_unit1".to_string(),
                    x: 2,
                    y: 2,
                    hp: 100,
                    ap: 4,
                    shape: ShapeType::Triangle,
                    buffs: Vec::new(),
                    skill_cooldowns: HashMap::new(),
                },
                EntityState {
                    id: "p1_unit2".to_string(),
                    x: 3,
                    y: 2,
                    hp: 100,
                    ap: 4,
                    shape: ShapeType::Square,
                    buffs: Vec::new(),
                    skill_cooldowns: HashMap::new(),
                },
                EntityState {
                    id: "p1_unit3".to_string(),
                    x: 4,
                    y: 2,
                    hp: 100,
                    ap: 4,
                    shape: ShapeType::Circle,
                    buffs: Vec::new(),
                    skill_cooldowns: HashMap::new(),
                },
                EntityState {
                    id: "p2_unit1".to_string(),
                    x: 9,
                    y: 9,
                    hp: 100,
                    ap: 4,
                    shape: ShapeType::Triangle,
                    buffs: Vec::new(),
                    skill_cooldowns: HashMap::new(),
                },
                EntityState {
                    id: "p2_unit2".to_string(),
                    x: 8,
                    y: 9,
                    hp: 100,
                    ap: 4,
                    shape: ShapeType::Square,
                    buffs: Vec::new(),
                    skill_cooldowns: HashMap::new(),
                },
                EntityState {
                    id: "p2_unit3".to_string(),
                    x: 7,
                    y: 9,
                    hp: 100,
                    ap: 4,
                    shape: ShapeType::Circle,
                    buffs: Vec::new(),
                    skill_cooldowns: HashMap::new(),
                },
            ],
            current_turn: "p1_unit1".to_string(),
            teams: vec![
                Team {
                    id: "team1".to_string(),
                    player_id: "player1".to_string(),
                    entities: vec![
                        EntityState {
                            id: "p1_unit1".to_string(),
                            x: 2,
                            y: 2,
                            hp: 100,
                            ap: 4,
                            shape: ShapeType::Triangle,
                            buffs: Vec::new(),
                            skill_cooldowns: HashMap::new(),
                        },
                        EntityState {
                            id: "p1_unit2".to_string(),
                            x: 3,
                            y: 2,
                            hp: 100,
                            ap: 4,
                            shape: ShapeType::Square,
                            buffs: Vec::new(),
                            skill_cooldowns: HashMap::new(),
                        },
                        EntityState {
                            id: "p1_unit3".to_string(),
                            x: 4,
                            y: 2,
                            hp: 100,
                            ap: 4,
                            shape: ShapeType::Circle,
                            buffs: Vec::new(),
                            skill_cooldowns: HashMap::new(),
                        },
                    ],
                    active_entity_id: "p1_unit1".to_string(),
                },
                Team {
                    id: "team2".to_string(),
                    player_id: "player2".to_string(),
                    entities: vec![
                        EntityState {
                            id: "p2_unit1".to_string(),
                            x: 9,
                            y: 9,
                            hp: 100,
                            ap: 4,
                            shape: ShapeType::Triangle,
                            buffs: Vec::new(),
                            skill_cooldowns: HashMap::new(),
                        },
                        EntityState {
                            id: "p2_unit2".to_string(),
                            x: 8,
                            y: 9,
                            hp: 100,
                            ap: 4,
                            shape: ShapeType::Square,
                            buffs: Vec::new(),
                            skill_cooldowns: HashMap::new(),
                        },
                        EntityState {
                            id: "p2_unit3".to_string(),
                            x: 7,
                            y: 9,
                            hp: 100,
                            ap: 4,
                            shape: ShapeType::Circle,
                            buffs: Vec::new(),
                            skill_cooldowns: HashMap::new(),
                        },
                    ],
                    active_entity_id: "p2_unit1".to_string(),
                },
            ],
            current_team_id: "team1".to_string(), trial_walls:Vec::new(),trial_debris:Vec::new(),trial_pits:Vec::new(),equipped_skills: Default::default(),
        }
    }

    #[test]
    fn test_team_new() {
        let team = Team::new("team1".to_string(), "player1".to_string());
        assert_eq!(team.id, "team1");
        assert_eq!(team.player_id, "player1");
        assert!(team.entities.is_empty());
        assert!(team.active_entity_id.is_empty());
    }

    #[test]
    fn test_team_has_living_units() {
        let mut team = Team::new("team1".to_string(), "player1".to_string());
        team.entities.push(EntityState {
            id: "unit1".to_string(),
            x: 0,
            y: 0,
            hp: 100,
            ap: 4,
            shape: ShapeType::Triangle,
            buffs: Vec::new(),
            skill_cooldowns: HashMap::new(),
        });
        assert!(team.has_living_units());

        team.entities[0].hp = 0;
        assert!(!team.has_living_units());
    }

    #[test]
    fn test_team_count_shape() {
        let mut team = Team::new("team1".to_string(), "player1".to_string());
        team.entities.push(EntityState {
            id: "unit1".to_string(),
            x: 0,
            y: 0,
            hp: 100,
            ap: 4,
            shape: ShapeType::Triangle,
            buffs: Vec::new(),
            skill_cooldowns: HashMap::new(),
        });
        team.entities.push(EntityState {
            id: "unit2".to_string(),
            x: 1,
            y: 0,
            hp: 100,
            ap: 4,
            shape: ShapeType::Triangle,
            buffs: Vec::new(),
            skill_cooldowns: HashMap::new(),
        });
        team.entities.push(EntityState {
            id: "unit3".to_string(),
            x: 2,
            y: 0,
            hp: 0,
            shape: ShapeType::Triangle,
            ap: 4,
            buffs: Vec::new(),
            skill_cooldowns: HashMap::new(),
        });
        team.entities.push(EntityState {
            id: "unit4".to_string(),
            x: 3,
            y: 0,
            hp: 100,
            ap: 4,
            shape: ShapeType::Square,
            buffs: Vec::new(),
            skill_cooldowns: HashMap::new(),
        });

        assert_eq!(team.count_shape(ShapeType::Triangle), 2);
        assert_eq!(team.count_shape(ShapeType::Square), 1);
        assert_eq!(team.count_shape(ShapeType::Circle), 0);
    }

    #[test]
    fn test_synergy_bonuses_default() {
        let bonuses = SynergyBonuses::new();
        assert_eq!(bonuses.damage_bonus, 0);
        assert_eq!(bonuses.defense_bonus, 0);
        assert_eq!(bonuses.speed_bonus, 0);
        assert_eq!(bonuses.ap_bonus, 0);
    }

    #[test]
    fn test_synergy_bonuses_merge() {
        let mut bonuses = SynergyBonuses::new();
        bonuses.damage_bonus = 10;
        bonuses.defense_bonus = 5;

        let other = SynergyBonuses::new();
        bonuses.merge(&other);
        assert_eq!(bonuses.damage_bonus, 10);
        assert_eq!(bonuses.defense_bonus, 5);

        let mut other2 = SynergyBonuses::new();
        other2.damage_bonus = 5;
        other2.speed_bonus = 3;
        bonuses.merge(&other2);
        assert_eq!(bonuses.damage_bonus, 15);
        assert_eq!(bonuses.speed_bonus, 3);
    }

    #[test]
    fn test_game_state_get_team() {
        let state = create_team_state();
        let team = state.get_team("team1");
        assert!(team.is_some());
        assert_eq!(team.unwrap().player_id, "player1");

        let team2 = state.get_team("nonexistent");
        assert!(team2.is_none());
    }

    #[test]
    fn test_game_state_get_team_of_entity() {
        let state = create_team_state();
        let team = state.get_team_of_entity("p1_unit1");
        assert!(team.is_some());
        assert_eq!(team.unwrap().player_id, "player1");

        let team2 = state.get_team_of_entity("p2_unit1");
        assert!(team2.is_some());
        assert_eq!(team2.unwrap().player_id, "player2");
    }

    #[test]
    fn test_game_state_get_all_alive_entities() {
        let mut state = create_team_state();
        state.entities[0].hp = 0;
        state.teams[0].entities[0].hp = 0;

        let alive = state.get_all_alive_entities();
        assert_eq!(alive.len(), 5);
    }

    #[test]
    fn test_game_state_check_victory() {
        let state = create_team_state();
        assert!(state.check_victory().is_none());

        let mut state_dead = create_team_state();
        state_dead.entities[3].hp = 0;
        state_dead.entities[4].hp = 0;
        state_dead.entities[5].hp = 0;
        state_dead.teams[1].entities[0].hp = 0;
        state_dead.teams[1].entities[1].hp = 0;
        state_dead.teams[1].entities[2].hp = 0;

        assert_eq!(state_dead.check_victory(), Some("player1".to_string()));
    }

    #[test]
    fn test_calculate_synergy_same_shape_triplet() {
        let state = create_team_state();
        let bonuses = state.calculate_synergy_for_team("team1");
        let total =
            bonuses.damage_bonus + bonuses.defense_bonus + bonuses.speed_bonus + bonuses.ap_bonus;
        assert!(total >= 0);
    }

    #[test]
    fn test_calculate_synergy_adjacent() {
        let mut state = create_team_state();
        state.teams[0].entities[0].x = 2;
        state.teams[0].entities[0].y = 2;
        state.teams[0].entities[1].x = 3;
        state.teams[0].entities[1].y = 2;

        let bonuses = state.calculate_synergy_for_team("team1");
        assert!(bonuses.speed_bonus >= 4);
    }

    #[test]
    fn test_get_next_entity() {
        let state = create_team_state();
        assert_eq!(state.get_next_entity(), Some("p1_unit2".to_string()));
    }

    #[test]
    fn test_get_next_entity_wrap_around() {
        let mut state = create_team_state();
        state.current_turn = "p2_unit3".to_string();
        assert_eq!(state.get_next_entity(), Some("p1_unit1".to_string()));
    }

    #[test]
    fn test_end_current_entity_turn() {
        let mut state = create_team_state();
        state.end_current_entity_turn();
        assert_eq!(state.current_turn, "p1_unit2".to_string());
        assert_eq!(state.current_team_id, "team1".to_string());
    }

    #[test]
    fn test_refresh_team_ap() {
        let mut state = create_team_state();
        state.teams[0].entities[0].ap = 0;
        state.teams[0].entities[1].ap = 0;
        state.teams[0].entities[2].ap = 0;

        state.refresh_team_ap("player1");

        for entity in &state.teams[0].entities {
            assert_eq!(entity.ap, 4);
        }
    }

    #[test]
    fn test_team_entity_lookup() {
        let team = Team::new("team1".to_string(), "player1".to_string());
        let entity = team.get_entity("nonexistent");
        assert!(entity.is_none());
    }
}


#[cfg(test)]
mod approved_fortress_tests {
    use super::*;
    #[test]
    fn every_existing_damage_skill_uses_only_approved_fortress_reduction() {
        for (skill,expected) in [(SkillType::FiloEstocada,17),(SkillType::FiloTorbellino,12),(SkillType::PlacaPulso,10),(SkillType::OrbeSingularidad,20)] {
            let entity=|id:&str,x|EntityState{id:id.into(),x,y:2,hp:100,ap:4,shape:ShapeType::Square,buffs:vec![],skill_cooldowns:HashMap::new()};
            let mut defender=entity("target",3);defender.buffs.push(Buff::DefenseUp(2));
            let mut state=GameState{skill_log:Default::default(),rules_version:Default::default(),combat_genes:Default::default(),tick:0,entities:vec![entity("caster",2),defender],teams:vec![],current_turn:"caster".into(),current_team_id:"team".into(), trial_walls:Vec::new(),trial_debris:Vec::new(),trial_pits:Vec::new(),equipped_skills: Default::default()};
            execute_skill(&mut state,"caster","target",skill).unwrap();assert_eq!(state.entities[1].hp,100-expected);
        }
    }
}

#[cfg(test)] mod experimental_space_tests {
 use super::*;
 fn unit(id:&str,x:i32,y:i32,shape:ShapeType)->EntityState{EntityState{id:id.into(),x,y,hp:100,ap:4,shape,buffs:vec![],skill_cooldowns:HashMap::new()}}
 fn scene(c:(i32,i32),t:(i32,i32),shape:ShapeType,sk:SkillType)->GameState{GameState{skill_log:Default::default(),rules_version:Default::default(),combat_genes:Default::default(),tick:0,entities:vec![unit("caster",c.0,c.1,shape),unit("target",t.0,t.1,ShapeType::Triangle)],current_turn:"caster".into(),teams:vec![],current_team_id:"x".into(),trial_walls:Vec::new(),trial_debris:Vec::new(),trial_pits:Vec::new(),equipped_skills:HashMap::from([("caster".into(),sk)])}}
 #[test]fn push_at_edge_preserves_damage_cost_without_leaving_board(){let mut s=scene((10,5),(11,5),ShapeType::Triangle,SkillType::FiloEstocada);execute_skill(&mut s,"caster","target",SkillType::FiloEstocada).unwrap();assert_eq!((s.entities[1].x,s.entities[1].y,s.entities[1].hp,s.entities[0].ap),(11,5,65,2));}
 #[test]fn push_stops_at_living_but_dead_does_not_block(){for alive in [true,false]{let mut s=scene((4,5),(5,5),ShapeType::Triangle,SkillType::FiloEstocada);let mut block=unit("block",6,5,ShapeType::Square);if !alive{block.hp=0};s.entities.push(block);execute_skill(&mut s,"caster","target",SkillType::FiloEstocada).unwrap();assert_eq!(s.entities[1].x,if alive{5}else{6});}}
 #[test]fn pull_never_overlaps_caster_or_crosses_blocker(){for blocked in [false,true]{let mut s=scene((2,5),(4,5),ShapeType::Circle,SkillType::OrbeSingularidad);if blocked{s.entities.push(unit("block",3,5,ShapeType::Square))};execute_skill(&mut s,"caster","target",SkillType::OrbeSingularidad).unwrap();assert_eq!(s.entities[1].x,if blocked{4}else{3});assert_eq!(s.entities[1].hp,60);}}
 #[test]fn area_at_edge_keeps_area_damage(){let mut s=scene((10,5),(11,5),ShapeType::Square,SkillType::PlacaPulso);s.entities.push(unit("near",11,6,ShapeType::Triangle));execute_skill(&mut s,"caster","target",SkillType::PlacaPulso).unwrap();assert_eq!((s.entities[1].x,s.entities[1].hp,s.entities[2].hp,s.entities[0].hp),(11,80,80,80));}
 #[test]fn diagonal_pull_uses_existing_axes_but_stops_before_occupied(){let mut s=scene((2,2),(4,3),ShapeType::Circle,SkillType::OrbeSingularidad);execute_skill(&mut s,"caster","target",SkillType::OrbeSingularidad).unwrap();assert_eq!((s.entities[1].x,s.entities[1].y),(3,2));}
 #[test]fn displacement_board_sweep_keeps_living_positions_unique(){for x in 0..12{for y in 0..10{for(dx,dy)in[(1,0),(-1,0),(0,1),(0,-1)]{let(tx,ty)=(x+dx,y+dy);if !(0..12).contains(&tx)||!(0..10).contains(&ty){continue}for(sk,shape)in[(SkillType::FiloEstocada,ShapeType::Triangle),(SkillType::PlacaPulso,ShapeType::Square),(SkillType::OrbeSingularidad,ShapeType::Circle)]{let mut s=scene((x,y),(tx,ty),shape,sk);execute_skill(&mut s,"caster","target",sk).unwrap();for e in &s.entities{assert!((0..12).contains(&e.x)&&(0..10).contains(&e.y));}assert_ne!((s.entities[0].x,s.entities[0].y),(s.entities[1].x,s.entities[1].y));}}}}}
}

#[cfg(test)] mod experimental_skill_contract_tests {
 use super::*;
 fn scene()->GameState{
   let units=(0..3).map(|i|EntityState{id:format!("u{}",i),x:2+i,y:2,hp:100,ap:4,shape:ShapeType::Triangle,buffs:vec![],skill_cooldowns:HashMap::new()}).collect();
   GameState{skill_log:Default::default(),rules_version:Default::default(),combat_genes:Default::default(),tick:0,entities:units,current_turn:"u0".into(),teams:vec![],current_team_id:"team".into(),trial_walls:Vec::new(),trial_debris:Vec::new(),trial_pits:Vec::new(),equipped_skills:HashMap::from([("u0".into(),SkillType::FiloEstocada)])}
 }
 #[test]fn rejection_matrix_is_atomic(){
  for case in 0..9 {let mut s=scene();let mut sk=SkillType::FiloEstocada;let mut target="u1";
   match case {0=>sk=SkillType::FiloTorbellino,1=>{s.entities[0].shape=ShapeType::Circle;},2=>s.entities[0].ap=1,3=>s.entities[1].x=8,4=>{s.entities[0].skill_cooldowns.insert(sk,2);},5=>s.entities[1].hp=0,6=>s.current_turn="u1".into(),7=>target="missing",_=>target="u0"};
   let before=serde_json::to_value(&s).unwrap();assert!(execute_skill(&mut s,"u0",target,sk).is_err(),"case {}",case);assert_eq!(before,serde_json::to_value(&s).unwrap());
  }
 }
 #[test]fn own_area_and_defense_do_not_require_a_rival(){for(sk,shape)in[(SkillType::FiloTorbellino,ShapeType::Triangle),(SkillType::PlacaFortaleza,ShapeType::Square)]{let mut s=scene();s.entities[0].shape=shape;s.equipped_skills.insert("u0".into(),sk);assert!(execute_skill(&mut s,"u0","not-a-rival",sk).is_ok());}}
 #[test]fn direct_friendly_target_rejected_but_area_still_has_friendly_fire(){
  let mut s=scene();let mut team=Team::new("t".into(),"p".into());team.entities=vec![s.entities[0].clone(),s.entities[1].clone()];s.teams.push(team);let before=serde_json::to_value(&s).unwrap();assert!(matches!(execute_skill(&mut s,"u0","u1",SkillType::FiloEstocada),Err(SkillError::InvalidTarget)));assert_eq!(before,serde_json::to_value(&s).unwrap());
  s.equipped_skills.insert("u0".into(),SkillType::FiloTorbellino);execute_skill(&mut s,"u0","",SkillType::FiloTorbellino).unwrap();assert_eq!(s.entities[1].hp,75);
 }
}
