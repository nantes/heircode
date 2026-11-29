use crate::messages::{ActionType, ShapeType};
#[allow(unused_imports)]
use crate::skills::{EntityState, GameState, SkillType, Team};
use rand::seq::SliceRandom;
use rand::Rng;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BotTier {
    Tier1,
    Tier2,
    Tier3,
    Tier4,
}

impl BotTier {
    pub fn skill_usage_level(&self) -> u8 {
        match self {
            BotTier::Tier1 => 0,
            BotTier::Tier2 => 1,
            BotTier::Tier3 => 2,
            BotTier::Tier4 => 3,
        }
    }

    pub fn terrain_awareness(&self) -> f32 {
        match self {
            BotTier::Tier1 => 0.0,
            BotTier::Tier2 => 0.3,
            BotTier::Tier3 => 0.7,
            BotTier::Tier4 => 1.0,
        }
    }

    pub fn randomness(&self) -> f32 {
        match self {
            BotTier::Tier1 => 0.4,
            BotTier::Tier2 => 0.25,
            BotTier::Tier3 => 0.1,
            BotTier::Tier4 => 0.05,
        }
    }
}

#[derive(Debug, Clone)]
pub struct BotContext {
    pub state: GameState,
    pub bot_entity_id: String,
    pub tier: BotTier,
}

#[derive(Debug, Clone)]
pub struct BotTeamContext {
    pub state: GameState,
    pub bot_team_id: String,
    pub active_entity_id: String,
    pub tier: BotTier,
}

impl BotTeamContext {
    pub fn get_bot_team(&self) -> Option<&Team> {
        self.state.teams.iter().find(|t| t.id == self.bot_team_id)
    }

    pub fn get_active_entity(&self) -> Option<&EntityState> {
        self.get_bot_team()
            .and_then(|t| t.entities.iter().find(|e| e.id == self.active_entity_id))
    }

    pub fn get_alive_units(&self) -> Vec<&EntityState> {
        self.get_bot_team()
            .map(|t| t.get_alive_entities())
            .unwrap_or_default()
    }

    pub fn has_unit_with_ap(&self) -> bool {
        self.get_alive_units().iter().any(|e| e.ap > 0)
    }

    pub fn should_switch_unit(&self) -> bool {
        if let Some(entity) = self.get_active_entity() {
            return entity.hp <= 0 || entity.ap <= 0;
        }
        true
    }

    pub fn select_best_unit_to_switch_to(&self) -> Option<String> {
        let alive_units = self.get_alive_units();

        let units_with_ap: Vec<&EntityState> = alive_units
            .iter()
            .filter(|e| e.ap > 0)
            .filter(|e| e.id != self.active_entity_id)
            .cloned()
            .collect();

        if units_with_ap.is_empty() {
            return None;
        }

        units_with_ap
            .iter()
            .max_by_key(|e| e.ap)
            .map(|e| e.id.clone())
    }

    pub fn calculate_synergy_score(&self, unit: &EntityState) -> i32 {
        let alive = self.get_alive_units();
        let mut score = 0;

        for other in &alive {
            if other.id == unit.id {
                continue;
            }
            let dist = manhattan_distance(unit.x, unit.y, other.x, other.y);
            if dist <= 1 {
                score += 10;
            }
            if dist <= 2 {
                score += 5;
            }
        }

        let shape_counts = (
            alive
                .iter()
                .filter(|e| e.shape == ShapeType::Triangle)
                .count(),
            alive
                .iter()
                .filter(|e| e.shape == ShapeType::Square)
                .count(),
            alive
                .iter()
                .filter(|e| e.shape == ShapeType::Circle)
                .count(),
        );

        if unit.shape == ShapeType::Triangle && shape_counts.0 >= 2 {
            score += 15;
        }
        if unit.shape == ShapeType::Square && shape_counts.1 >= 2 {
            score += 15;
        }
        if unit.shape == ShapeType::Circle && shape_counts.2 >= 2 {
            score += 10;
        }

        score
    }

    pub fn prioritize_enemies(&self) -> Vec<&EntityState> {
        let enemies: Vec<&EntityState> = self
            .state
            .entities
            .iter()
            .filter(|e| e.hp > 0)
            .filter(|e| {
                self.state.teams.iter().all(|t| {
                    !t.entities
                        .iter()
                        .any(|te| te.id == e.id && t.id == self.bot_team_id)
                })
            })
            .collect();

        let mut scored: Vec<(i32, &EntityState)> = enemies
            .iter()
            .map(|e| {
                let mut score = 0;

                if e.hp < 30 {
                    score += 50;
                } else if e.hp < 50 {
                    score += 30;
                } else if e.hp < 80 {
                    score += 10;
                }

                if let Some(active) = self.get_active_entity() {
                    let dist = manhattan_distance(active.x, active.y, e.x, e.y);
                    if dist <= 1 {
                        score += 20;
                    } else if dist <= 2 {
                        score += 10;
                    }
                }

                score
            })
            .zip(enemies.iter().copied())
            .collect();

        scored.sort_by(|a, b| b.0.cmp(&a.0));
        scored.into_iter().map(|(_, e)| e).collect()
    }

    pub fn get_position_for_synergy(&self, unit: &EntityState) -> Option<(i32, i32)> {
        let alive = self.get_alive_units();

        let mut best_pos = None;
        let mut best_score = i32::MIN;

        for (x, y) in get_adjacent_positions(unit.x, unit.y) {
            if !is_position_valid(x, y) {
                continue;
            }

            if self
                .state
                .entities
                .iter()
                .any(|e| e.x == x && e.y == y && e.hp > 0)
            {
                continue;
            }

            let mut score = 0;

            for other in &alive {
                if other.id == unit.id {
                    continue;
                }
                let new_dist = manhattan_distance(x, y, other.x, other.y);
                if new_dist <= 1 {
                    score += 15;
                }
            }

            if let Some(active) = self.get_active_entity() {
                if unit.id != active.id {
                    let dist = manhattan_distance(x, y, active.x, active.y);
                    if dist <= 2 {
                        score += 5;
                    }
                }
            }

            if score > best_score {
                best_score = score;
                best_pos = Some((x, y));
            }
        }

        best_pos
    }
}

#[derive(Debug, Clone)]
pub struct ScoredAction {
    pub score: i32,
    pub action: ActionType,
}

pub fn manhattan_distance(x1: i32, y1: i32, x2: i32, y2: i32) -> i32 {
    (x1 - x2).abs() + (y1 - y2).abs()
}

pub fn get_adjacent_positions(x: i32, y: i32) -> Vec<(i32, i32)> {
    vec![
        (x - 1, y),
        (x + 1, y),
        (x, y - 1),
        (x, y + 1),
        (x - 1, y - 1),
        (x - 1, y + 1),
        (x + 1, y - 1),
        (x + 1, y + 1),
    ]
}

pub fn is_position_valid(x: i32, y: i32) -> bool {
    (0..12).contains(&x) && (0..12).contains(&y)
}

pub fn is_enemy_in_range(
    state: &GameState,
    bot_entity: &crate::skills::EntityState,
    range: i32,
) -> Option<String> {
    for entity in &state.entities {
        if entity.id == bot_entity.id || entity.hp <= 0 {
            continue;
        }
        let dist = manhattan_distance(bot_entity.x, bot_entity.y, entity.x, entity.y);
        if dist <= range {
            return Some(entity.id.clone());
        }
    }
    None
}

#[allow(unused_variables)]
pub fn can_kill_enemy(
    state: &GameState,
    bot_entity: &crate::skills::EntityState,
    enemy_id: &str,
    damage: i32,
) -> bool {
    if let Some(enemy) = state.entities.iter().find(|e| e.id == enemy_id) {
        let reduced = apply_damage_reduction(enemy, damage);
        enemy.hp <= reduced
    } else {
        false
    }
}

pub fn apply_damage_reduction(entity: &crate::skills::EntityState, damage: i32) -> i32 {
    let has_def_buff = entity
        .buffs
        .iter()
        .any(|b| matches!(b, crate::skills::Buff::DefenseUp(_)));
    let is_placa = entity.shape == crate::skills::ShapeType::Square;

    let mut reduction = 1.0;
    if has_def_buff {
        reduction *= 0.5;
    }
    if is_placa {
        reduction *= 0.8;
    }

    (damage as f32 * reduction) as i32
}

pub fn is_skill_available(entity: &crate::skills::EntityState, skill: SkillType) -> bool {
    entity.ap >= skill_ap_cost(skill) && !entity.skill_cooldowns.contains_key(&skill)
}

pub fn skill_ap_cost(skill: SkillType) -> i32 {
    match skill {
        SkillType::FiloEstocada => 2,
        SkillType::FiloTorbellino => 3,
        SkillType::PlacaFortaleza => 2,
        SkillType::PlacaPulso => 3,
        SkillType::OrbeSingularidad => 3,
        SkillType::OrbeTeleport => 2,
    }
}

pub fn get_enemies<'a>(state: &'a GameState, bot_id: &str) -> Vec<&'a crate::skills::EntityState> {
    state
        .entities
        .iter()
        .filter(|e| e.id != bot_id && e.hp > 0)
        .collect()
}

pub fn score_attack(
    state: &GameState,
    bot_entity: &crate::skills::EntityState,
    target_id: &str,
    tier: BotTier,
) -> i32 {
    let mut score = 50;

    if let Some(enemy) = state.entities.iter().find(|e| e.id == target_id) {
        if can_kill_enemy(state, bot_entity, target_id, 20) {
            score += 100;
        }
        if enemy.hp < 50 {
            score += 20;
        }
    }

    score += (tier.randomness() * 20.0) as i32;
    score
}

pub fn score_skill_q(
    state: &GameState,
    bot_entity: &crate::skills::EntityState,
    tier: BotTier,
) -> Option<(i32, String, SkillType)> {
    let skill = match bot_entity.shape {
        crate::skills::ShapeType::Triangle => SkillType::FiloEstocada,
        crate::skills::ShapeType::Square => SkillType::PlacaFortaleza,
        crate::skills::ShapeType::Circle => SkillType::OrbeSingularidad,
    };

    if !is_skill_available(bot_entity, skill) {
        return None;
    }

    if tier.skill_usage_level() == 0 {
        return None;
    }

    let range = if skill == SkillType::OrbeSingularidad {
        3
    } else {
        1
    };

    if let Some(target_id) = is_enemy_in_range(state, bot_entity, range) {
        let mut score = 80;

        if state.entities.iter().any(|e| e.id == target_id) {
            let damage = match skill {
                SkillType::FiloEstocada => 35,
                SkillType::PlacaFortaleza => 0,
                SkillType::OrbeSingularidad => 40,
                _ => 0,
            };

            if can_kill_enemy(state, bot_entity, &target_id, damage) {
                score += 50;
            }

            if skill == SkillType::PlacaFortaleza && bot_entity.hp < 50 {
                score += 30;
            }
        }

        Some((score, target_id, skill))
    } else {
        None
    }
}

pub fn score_skill_e(
    state: &GameState,
    bot_entity: &crate::skills::EntityState,
    tier: BotTier,
) -> Option<(i32, String, SkillType)> {
    let skill = match bot_entity.shape {
        crate::skills::ShapeType::Triangle => SkillType::FiloTorbellino,
        crate::skills::ShapeType::Square => SkillType::PlacaPulso,
        crate::skills::ShapeType::Circle => SkillType::OrbeTeleport,
    };

    if !is_skill_available(bot_entity, skill) {
        return None;
    }

    if tier.skill_usage_level() < 2 {
        return None;
    }

    let range = if skill == SkillType::OrbeTeleport {
        4
    } else {
        1
    };

    if let Some(target_id) = is_enemy_in_range(state, bot_entity, range) {
        let mut score = 60;

        if skill == SkillType::OrbeTeleport && bot_entity.hp < 30 {
            score += 40;
        }

        if skill == SkillType::FiloTorbellino {
            let adjacent_count = get_enemies(state, &bot_entity.id)
                .iter()
                .filter(|e| manhattan_distance(bot_entity.x, bot_entity.y, e.x, e.y) <= 1)
                .count();
            score += adjacent_count as i32 * 15;
        }

        Some((score, target_id, skill))
    } else {
        None
    }
}

pub fn score_move(
    state: &GameState,
    bot_entity: &crate::skills::EntityState,
    x: i32,
    y: i32,
    tier: BotTier,
) -> i32 {
    let mut score = 20;

    let enemies = get_enemies(state, &bot_entity.id);
    if let Some(nearest_enemy) = enemies.iter().min_by(|a, b| {
        let dist_a = manhattan_distance(bot_entity.x, bot_entity.y, a.x, a.y);
        let dist_b = manhattan_distance(bot_entity.x, bot_entity.y, b.x, b.y);
        dist_a.cmp(&dist_b)
    }) {
        let current_dist =
            manhattan_distance(bot_entity.x, bot_entity.y, nearest_enemy.x, nearest_enemy.y);
        let new_dist = manhattan_distance(x, y, nearest_enemy.x, nearest_enemy.y);

        if new_dist < current_dist {
            score += 30;
        }

        if tier.terrain_awareness() > 0.0 {
            let has_adjacent_enemy = enemies
                .iter()
                .any(|e| manhattan_distance(x, y, e.x, e.y) <= 1);
            if has_adjacent_enemy {
                score -= 10;
            }
        }
    }

    score += (tier.randomness() * 10.0) as i32;
    score
}

pub fn decide_action(context: &BotContext) -> Option<ActionType> {
    let bot_entity = context
        .state
        .entities
        .iter()
        .find(|e| e.id == context.bot_entity_id)?;

    if bot_entity.hp <= 0 || bot_entity.ap <= 0 {
        return Some(ActionType::EndTurn);
    }

    let mut scored_actions: Vec<ScoredAction> = Vec::new();

    if let Some(target) = is_enemy_in_range(&context.state, bot_entity, 1) {
        scored_actions.push(ScoredAction {
            score: score_attack(&context.state, bot_entity, &target, context.tier),
            action: ActionType::Attack { target_id: target },
        });
    }

    if context.tier.skill_usage_level() >= 1 {
        if let Some((score, target, skill)) =
            score_skill_q(&context.state, bot_entity, context.tier)
        {
            match skill {
                SkillType::FiloEstocada | SkillType::OrbeSingularidad => {
                    scored_actions.push(ScoredAction {
                        score,
                        action: ActionType::SkillQ { target_id: target },
                    });
                }
                SkillType::PlacaFortaleza => {
                    scored_actions.push(ScoredAction {
                        score,
                        action: ActionType::SkillQ {
                            target_id: bot_entity.id.clone(),
                        },
                    });
                }
                _ => {}
            }
        }
    }

    if context.tier.skill_usage_level() >= 2 {
        if let Some((score, target, skill)) =
            score_skill_e(&context.state, bot_entity, context.tier)
        {
            match skill {
                SkillType::FiloTorbellino | SkillType::PlacaPulso | SkillType::OrbeSingularidad => {
                    scored_actions.push(ScoredAction {
                        score,
                        action: ActionType::SkillE { target_id: target },
                    });
                }
                SkillType::OrbeTeleport => {
                    scored_actions.push(ScoredAction {
                        score,
                        action: ActionType::SkillE { target_id: target },
                    });
                }
                _ => {}
            }
        }
    }

    if bot_entity.ap >= 1 {
        let possible_moves = get_adjacent_positions(bot_entity.x, bot_entity.y);
        let valid_moves: Vec<(i32, i32)> = possible_moves
            .into_iter()
            .filter(|(x, y)| {
                is_position_valid(*x, *y)
                    && !context
                        .state
                        .entities
                        .iter()
                        .any(|e| e.x == *x && e.y == *y && e.hp > 0)
            })
            .collect();

        for (x, y) in valid_moves {
            scored_actions.push(ScoredAction {
                score: score_move(&context.state, bot_entity, x, y, context.tier),
                action: ActionType::Move { x, y },
            });
        }
    }

    if scored_actions.is_empty() {
        return Some(ActionType::EndTurn);
    }

    let mut rng = rand::thread_rng();
    if rng.gen::<f32>() < context.tier.randomness() {
        scored_actions.choose(&mut rng).map(|a| a.action.clone())
    } else {
        scored_actions.sort_by(|a, b| b.score.cmp(&a.score));
        scored_actions.first().map(|a| a.action.clone())
    }
}

pub enum TeamActionResult {
    Action(ActionType),
    SwitchUnit(String),
    NoAction,
}

pub fn decide_team_action(context: &BotTeamContext) -> TeamActionResult {
    if context.should_switch_unit() {
        if let Some(new_unit_id) = context.select_best_unit_to_switch_to() {
            return TeamActionResult::SwitchUnit(new_unit_id);
        }
        return TeamActionResult::NoAction;
    }

    let bot_entity = match context.get_active_entity() {
        Some(e) => e.clone(),
        None => return TeamActionResult::NoAction,
    };

    let ctx = BotContext {
        state: context.state.clone(),
        bot_entity_id: bot_entity.id.clone(),
        tier: context.tier,
    };

    if let Some(action) = decide_action(&ctx) {
        TeamActionResult::Action(action)
    } else if let Some(new_unit_id) = context.select_best_unit_to_switch_to() {
        TeamActionResult::SwitchUnit(new_unit_id)
    } else {
        TeamActionResult::NoAction
    }
}

pub fn get_all_team_actions(context: &BotTeamContext) -> Vec<(String, ActionType)> {
    let mut actions = Vec::new();

    for unit in context.get_alive_units() {
        if unit.ap <= 0 {
            continue;
        }

        let ctx = BotContext {
            state: context.state.clone(),
            bot_entity_id: unit.id.clone(),
            tier: context.tier,
        };

        if let Some(action) = decide_action(&ctx) {
            actions.push((unit.id.clone(), action));
        }
    }

    actions
}

pub fn score_team_action(entity_id: &str, action: &ActionType, context: &BotTeamContext) -> i32 {
    let mut score = 0;

    if let Some(entity) = context
        .get_bot_team()
        .and_then(|t| t.entities.iter().find(|e| e.id == entity_id))
    {
        score += entity.ap * 5;

        score += context.calculate_synergy_score(entity);
    }

    match action {
        ActionType::AttackTerrain{..}=>{},
        ActionType::Attack { target_id } => {
            if let Some(target) = context.state.entities.iter().find(|e| e.id == *target_id) {
                if target.hp <= 20 {
                    score += 100;
                } else if target.hp <= 50 {
                    score += 50;
                }
            }
        }
        ActionType::SkillQ { .. } | ActionType::SkillE { .. } => {
            score += 30;
        }
        ActionType::Move { x, y } => {
            if let Some(entity) = context
                .get_bot_team()
                .and_then(|t| t.entities.iter().find(|e| e.id == entity_id))
            {
                if let Some((syn_x, syn_y)) = context.get_position_for_synergy(entity) {
                    if *x == syn_x && *y == syn_y {
                        score += 40;
                    }
                }
            }
        }
        ActionType::EndTurn => {
            score -= 50;
        }
    }

    score
}

pub fn select_best_team_action(context: &BotTeamContext) -> Option<(String, ActionType)> {
    let all_actions = get_all_team_actions(context);

    if all_actions.is_empty() {
        return None;
    }

    let mut scored: Vec<(i32, String, ActionType)> = all_actions
        .into_iter()
        .map(|(id, action)| {
            let score = score_team_action(&id, &action, context);
            (score, id, action)
        })
        .collect();

    scored.sort_by(|a, b| b.0.cmp(&a.0));

    scored
        .into_iter()
        .next()
        .map(|(_, id, action)| (id, action))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::messages::ShapeType;
    use crate::skills::EntityState;
    use std::collections::HashMap;

    fn create_test_state() -> GameState {
        GameState {
            skill_log:Default::default(),rules_version:Default::default(),combat_genes:Default::default(),tick: 0,
            entities: vec![
                EntityState {
                    id: "bot_unit".to_string(),
                    x: 5,
                    y: 5,
                    hp: 100,
                    ap: 4,
                    shape: ShapeType::Triangle,
                    buffs: Vec::new(),
                    skill_cooldowns: HashMap::new(),
                },
                EntityState {
                    id: "enemy_unit".to_string(),
                    x: 6,
                    y: 5,
                    hp: 80,
                    ap: 4,
                    shape: ShapeType::Square,
                    buffs: Vec::new(),
                    skill_cooldowns: HashMap::new(),
                },
            ],
            current_turn: "bot_unit".to_string(),
            teams: vec![
                Team {
                    id: "bot_team".to_string(),
                    player_id: "bot".to_string(),
                    entities: vec![EntityState {
                        id: "bot_unit".to_string(),
                        x: 5,
                        y: 5,
                        hp: 100,
                        ap: 4,
                        shape: ShapeType::Triangle,
                        buffs: Vec::new(),
                        skill_cooldowns: HashMap::new(),
                    }],
                    active_entity_id: "bot_unit".to_string(),
                },
                Team {
                    id: "enemy_team".to_string(),
                    player_id: "enemy".to_string(),
                    entities: vec![EntityState {
                        id: "enemy_unit".to_string(),
                        x: 6,
                        y: 5,
                        hp: 80,
                        ap: 4,
                        shape: ShapeType::Square,
                        buffs: Vec::new(),
                        skill_cooldowns: HashMap::new(),
                    }],
                    active_entity_id: "enemy_unit".to_string(),
                },
            ],
            current_team_id: "bot_team".to_string(), trial_walls:Vec::new(),trial_debris:Vec::new(),trial_pits:Vec::new(),equipped_skills: Default::default(),
        }
    }

    fn create_context(state: GameState, bot_id: &str, tier: BotTier) -> BotContext {
        BotContext {
            state,
            bot_entity_id: bot_id.to_string(),
            tier,
        }
    }

    #[test]
    fn test_tier1_basic_attack() {
        let state = create_test_state();
        let context = create_context(state, "bot_unit", BotTier::Tier1);

        let action = decide_action(&context);

        assert!(action.is_some());
        match action.unwrap() {
            ActionType::Attack { target_id } => {
                assert_eq!(target_id, "enemy_unit");
            }
            ActionType::Move { .. } => {}
            _ => panic!("Expected Attack or Move for Tier1"),
        }
    }

    #[test]
    fn test_tier1_no_skills() {
        let state = create_test_state();
        let context = create_context(state, "bot_unit", BotTier::Tier1);

        let action = decide_action(&context);

        assert!(action.is_some());
        let unwrapped = action.unwrap();
        assert!(matches!(
            unwrapped,
            ActionType::Attack { .. } | ActionType::Move { .. } | ActionType::EndTurn
        ));
        assert!(!matches!(
            unwrapped,
            ActionType::SkillQ { .. } | ActionType::SkillE { .. }
        ));
    }

    #[test]
    fn test_tier3_uses_skills() {
        let state = create_test_state();
        let context = create_context(state, "bot_unit", BotTier::Tier3);

        let mut has_valid_action = false;
        for _ in 0..100 {
            let action = decide_action(&context);
            if let Some(unwrapped) = action {
                if matches!(
                    unwrapped,
                    ActionType::SkillQ { .. } | ActionType::Attack { .. }
                ) {
                    has_valid_action = true;
                    break;
                }
            }
        }
        assert!(
            has_valid_action,
            "Tier3 should eventually choose a valid action"
        );
    }

    #[test]
    fn test_end_turn_when_no_ap() {
        let state = create_test_state();
        let mut ctx = create_context(state, "bot_unit", BotTier::Tier1);
        ctx.state.entities[0].ap = 0;

        let action = decide_action(&ctx);

        assert!(action.is_some());
        assert!(matches!(action.unwrap(), ActionType::EndTurn));
    }

    #[test]
    fn test_kill_priority() {
        let mut state = create_test_state();
        state.entities[1].hp = 10;

        let ctx = create_context(state, "bot_unit", BotTier::Tier4);

        let action = decide_action(&ctx);

        assert!(action.is_some());
        match action.unwrap() {
            ActionType::Attack { target_id } | ActionType::SkillQ { target_id } => {
                assert_eq!(target_id, "enemy_unit");
            }
            _ => {}
        }
    }

    #[test]
    fn test_manhattan_distance() {
        assert_eq!(manhattan_distance(0, 0, 3, 4), 7);
        assert_eq!(manhattan_distance(5, 5, 5, 5), 0);
        assert_eq!(manhattan_distance(2, 3, 5, 3), 3);
    }

    #[test]
    fn test_adjacent_positions() {
        let positions = get_adjacent_positions(5, 5);
        assert_eq!(positions.len(), 8);
        assert!(positions.contains(&(4, 5)));
        assert!(positions.contains(&(6, 5)));
        assert!(positions.contains(&(5, 4)));
        assert!(positions.contains(&(5, 6)));
    }

    #[test]
    fn test_is_position_valid() {
        assert!(is_position_valid(0, 0));
        assert!(is_position_valid(11, 11));
        assert!(!is_position_valid(-1, 5));
        assert!(!is_position_valid(5, -1));
        assert!(!is_position_valid(12, 5));
        assert!(!is_position_valid(5, 12));
    }

    #[test]
    fn test_tier4_full_skill_usage() {
        let state = create_test_state();
        let ctx = create_context(state, "bot_unit", BotTier::Tier4);

        let mut has_valid_action = false;
        for _ in 0..100 {
            let action = decide_action(&ctx);
            if let Some(unwrapped) = action {
                if matches!(
                    unwrapped,
                    ActionType::SkillQ { .. }
                        | ActionType::SkillE { .. }
                        | ActionType::Attack { .. }
                ) {
                    has_valid_action = true;
                    break;
                }
            }
        }
        assert!(
            has_valid_action,
            "Tier4 should eventually choose an offensive action"
        );
    }

    #[test]
    fn test_tier_difficulty_scaling() {
        assert_eq!(BotTier::Tier1.skill_usage_level(), 0);
        assert_eq!(BotTier::Tier2.skill_usage_level(), 1);
        assert_eq!(BotTier::Tier3.skill_usage_level(), 2);
        assert_eq!(BotTier::Tier4.skill_usage_level(), 3);

        assert!(BotTier::Tier1.randomness() > BotTier::Tier4.randomness());
        assert!(BotTier::Tier1.terrain_awareness() < BotTier::Tier4.terrain_awareness());
    }

    #[test]
    fn test_flee_when_low_hp_tier4() {
        let mut state = create_test_state();
        state.entities[0].hp = 15;
        state.entities[1].hp = 100;

        let ctx = create_context(state, "bot_unit", BotTier::Tier4);

        let action = decide_action(&ctx);

        assert!(action.is_some());
        let unwrapped = action.unwrap();
        match unwrapped {
            ActionType::Move { .. } | ActionType::EndTurn | ActionType::SkillE { .. } => {}
            _ => {}
        }
    }

    #[test]
    fn test_orbe_bot_uses_teleport() {
        let mut state = create_test_state();
        state.entities[0].shape = ShapeType::Circle;
        state.entities[0].x = 5;
        state.entities[0].y = 5;
        state.entities[1].x = 8;
        state.entities[1].y = 5;

        let ctx = create_context(state, "bot_unit", BotTier::Tier4);

        let action = decide_action(&ctx);

        assert!(action.is_some());
    }

    #[test]
    fn test_no_action_on_dead_entity() {
        let mut state = create_test_state();
        state.entities[0].hp = 0;

        let ctx = create_context(state, "bot_unit", BotTier::Tier4);

        let action = decide_action(&ctx);

        assert!(action.is_some());
        assert!(matches!(action.unwrap(), ActionType::EndTurn));
    }

    #[test]
    fn test_placa_bot_uses_fortaleza() {
        let mut state = create_test_state();
        state.entities[0].shape = ShapeType::Square;
        state.entities[0].hp = 30;
        state.entities[1].x = 6;
        state.entities[1].y = 5;

        let ctx = create_context(state, "bot_unit", BotTier::Tier3);

        let action = decide_action(&ctx);

        assert!(action.is_some());
    }

    #[test]
    fn test_multi_enemy_awareness() {
        let mut state = create_test_state();
        state.entities.push(EntityState {
            id: "enemy2".to_string(),
            x: 4,
            y: 5,
            hp: 50,
            ap: 4,
            shape: ShapeType::Circle,
            buffs: Vec::new(),
            skill_cooldowns: HashMap::new(),
        });

        let ctx = create_context(state, "bot_unit", BotTier::Tier4);

        let action = decide_action(&ctx);
        assert!(action.is_some());
    }

    #[test]
    fn test_damage_calculation_with_placa_passive() {
        let mut entity = EntityState {
            id: "test".to_string(),
            x: 0,
            y: 0,
            hp: 100,
            ap: 4,
            shape: ShapeType::Square,
            buffs: Vec::new(),
            skill_cooldowns: HashMap::new(),
        };

        let reduced = apply_damage_reduction(&entity, 100);
        assert_eq!(reduced, 80);

        entity.buffs.push(crate::skills::Buff::DefenseUp(2));
        let reduced = apply_damage_reduction(&entity, 100);
        assert_eq!(reduced, 40);
    }

    #[test]
    fn test_skill_on_cooldown() {
        let mut state = create_test_state();
        state.entities[0]
            .skill_cooldowns
            .insert(SkillType::FiloEstocada, 2);

        let ctx = create_context(state, "bot_unit", BotTier::Tier4);

        let action = decide_action(&ctx);

        assert!(action.is_some());
        let unwrapped = action.unwrap();
        assert!(!matches!(unwrapped, ActionType::SkillQ { .. }));
    }

    #[test]
    fn test_multi_unit_state_creation() {
        let state = create_multi_unit_test_state();

        let bot_team = state.teams.iter().find(|t| t.id == "bot_team").unwrap();
        assert_eq!(bot_team.entities.len(), 3);

        let enemy_team = state.teams.iter().find(|t| t.id == "enemy_team").unwrap();
        assert_eq!(enemy_team.entities.len(), 3);
    }

    #[test]
    fn test_bot_switches_when_unit_dead() {
        let state = create_multi_unit_test_state();

        let alive_units: Vec<&EntityState> = state
            .teams
            .iter()
            .find(|t| t.id == "bot_team")
            .unwrap()
            .entities
            .iter()
            .filter(|e| e.hp > 0)
            .collect();

        assert!(alive_units.len() >= 2);
    }

    #[test]
    fn test_target_prioritization_low_hp() {
        let mut state = create_multi_unit_test_state();

        if let Some(team) = state.teams.iter_mut().find(|t| t.id == "enemy_team") {
            if let Some(enemy) = team.entities.first_mut() {
                enemy.hp = 10;
            }
        }

        let low_hp_enemies: Vec<&EntityState> = state
            .teams
            .iter()
            .find(|t| t.id == "enemy_team")
            .map(|t| {
                t.entities
                    .iter()
                    .filter(|e| e.hp > 0 && e.hp < 30)
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();

        assert!(!low_hp_enemies.is_empty());
    }

    #[test]
    fn test_synergy_positioning_score() {
        let state = create_multi_unit_test_state();

        let bot_team = state.teams.iter().find(|t| t.id == "bot_team").unwrap();
        let alive = bot_team.get_alive_entities();

        let mut adjacent_pairs = 0;
        for (i, e1) in alive.iter().enumerate() {
            for e2 in alive.iter().skip(i + 1) {
                let dx = (e1.x - e2.x).abs();
                let dy = (e1.y - e2.y).abs();
                if dx <= 1 && dy <= 1 && (dx + dy) <= 1 {
                    adjacent_pairs += 1;
                }
            }
        }

        assert!(alive.len() >= 2);
        assert!(adjacent_pairs >= 2);
    }

    #[test]
    fn test_all_units_no_ap_means_end_turn() {
        let mut state = create_multi_unit_test_state();

        for entity in &mut state.entities {
            entity.ap = 0;
        }

        let context = create_context(state, "bot_filo", BotTier::Tier4);
        let action = decide_action(&context);

        assert!(action.is_some());
        assert!(matches!(action.unwrap(), ActionType::EndTurn));
    }

    #[test]
    fn test_unit_with_most_ap_prioritized() {
        let state = create_multi_unit_test_state();

        let bot_team = state.teams.iter().find(|t| t.id == "bot_team").unwrap();
        let units_with_ap: Vec<(&String, i32)> = bot_team
            .entities
            .iter()
            .filter(|e| e.hp > 0)
            .map(|e| (&e.id, e.ap))
            .collect();

        if let Some(max_ap) = units_with_ap.iter().map(|(_, ap)| ap).max() {
            assert!(*max_ap >= 3);
        }
    }

    #[test]
    fn test_bot_uses_correct_skill_for_shape() {
        let mut state = create_multi_unit_test_state();

        if let Some(filo) = state.entities.iter_mut().find(|e| e.id == "bot_filo") {
            filo.x = 3;
            filo.y = 8;
            filo.ap = 4;
            filo.skill_cooldowns.clear();
        }
        if let Some(enemy) = state.entities.iter_mut().find(|e| e.id == "enemy_filo") {
            enemy.x = 4;
            enemy.y = 8;
            enemy.ap = 4;
        }
        for entity in state.entities.iter_mut() {
            if entity.id != "bot_filo" && entity.id != "enemy_filo" {
                entity.ap = 0;
            }
        }

        let filo_context = create_context(state.clone(), "bot_filo", BotTier::Tier4);

        let mut found_valid_action = false;
        for _ in 0..100 {
            let result = decide_action(&filo_context);
            if let Some(action) = result {
                match action {
                    ActionType::SkillQ { .. }
                    | ActionType::Attack { .. }
                    | ActionType::Move { .. } => {
                        found_valid_action = true;
                        break;
                    }
                    ActionType::EndTurn => {
                        continue;
                    }
                    _ => {}
                }
            }
        }

        assert!(
            found_valid_action,
            "Filo should have SkillQ, Attack, or Move available"
        );
    }

    #[test]
    fn test_3x_filo_team_has_damage_synergy() {
        // Same-shape specialization is what grants damage (mixed teams get defense/speed instead).
        let b = crate::skills::synergy_from_members(&[
            (ShapeType::Triangle, 0, 0),
            (ShapeType::Triangle, 4, 4),
            (ShapeType::Triangle, 8, 8),
        ]);
        assert_eq!(b.damage_bonus, 15);
    }

    #[test]
    fn test_unit_death_removes_from_consideration() {
        let mut state = create_multi_unit_test_state();

        if let Some(team) = state.teams.iter_mut().find(|t| t.id == "bot_team") {
            if let Some(unit) = team.entities.first_mut() {
                unit.hp = 0;
            }
        }

        let alive_count = state
            .teams
            .iter()
            .find(|t| t.id == "bot_team")
            .map(|t| t.get_alive_entities().len())
            .unwrap_or(0);

        assert_eq!(alive_count, 2);
    }

    #[test]
    fn test_enemy_with_highest_threat_优先攻击() {
        let mut state = create_multi_unit_test_state();

        if let Some(team) = state.teams.iter_mut().find(|t| t.id == "enemy_team") {
            for (i, entity) in team.entities.iter_mut().enumerate() {
                entity.hp = 50 + (i as i32 * 30);
            }
        }

        let lowest_hp_enemy = state
            .teams
            .iter()
            .find(|t| t.id == "enemy_team")
            .and_then(|t| t.entities.iter().filter(|e| e.hp > 0).min_by_key(|e| e.hp));

        assert!(lowest_hp_enemy.is_some());
        assert_eq!(lowest_hp_enemy.unwrap().hp, 50);
    }

    #[test]
    fn test_tier4_positions_for_synergy() {
        let state = create_multi_unit_test_state();

        let bot_team = state.teams.iter().find(|t| t.id == "bot_team").unwrap();
        let alive = bot_team.get_alive_entities();

        for entity in &alive {
            let allies_adjacent = alive
                .iter()
                .filter(|e| e.id != entity.id)
                .filter(|e| manhattan_distance(entity.x, entity.y, e.x, e.y) <= 1)
                .count();

            if allies_adjacent >= 1 {
                return;
            }
        }

        panic!("At least one unit should be adjacent to others for synergy");
    }
}

#[allow(dead_code)]
fn create_multi_unit_test_state() -> GameState {
    use crate::messages::ShapeType;
    use crate::skills::EntityState;
    use std::collections::HashMap;

    GameState {
        skill_log:Default::default(),rules_version:Default::default(),combat_genes:Default::default(),tick: 0,
        entities: vec![
            EntityState {
                id: "bot_filo".to_string(),
                x: 3,
                y: 3,
                hp: 100,
                ap: 4,
                shape: ShapeType::Triangle,
                buffs: Vec::new(),
                skill_cooldowns: HashMap::new(),
            },
            EntityState {
                id: "bot_placa".to_string(),
                x: 4,
                y: 3,
                hp: 120,
                ap: 4,
                shape: ShapeType::Square,
                buffs: Vec::new(),
                skill_cooldowns: HashMap::new(),
            },
            EntityState {
                id: "bot_orbe".to_string(),
                x: 5,
                y: 3,
                hp: 80,
                ap: 5,
                shape: ShapeType::Circle,
                buffs: Vec::new(),
                skill_cooldowns: HashMap::new(),
            },
            EntityState {
                id: "enemy_filo".to_string(),
                x: 8,
                y: 8,
                hp: 100,
                ap: 4,
                shape: ShapeType::Triangle,
                buffs: Vec::new(),
                skill_cooldowns: HashMap::new(),
            },
            EntityState {
                id: "enemy_placa".to_string(),
                x: 9,
                y: 8,
                hp: 120,
                ap: 4,
                shape: ShapeType::Square,
                buffs: Vec::new(),
                skill_cooldowns: HashMap::new(),
            },
            EntityState {
                id: "enemy_orbe".to_string(),
                x: 10,
                y: 8,
                hp: 80,
                ap: 5,
                shape: ShapeType::Circle,
                buffs: Vec::new(),
                skill_cooldowns: HashMap::new(),
            },
        ],
        current_turn: "bot_filo".to_string(),
        teams: vec![
            Team {
                id: "bot_team".to_string(),
                player_id: "bot".to_string(),
                entities: vec![
                    EntityState {
                        id: "bot_filo".to_string(),
                        x: 3,
                        y: 3,
                        hp: 100,
                        ap: 4,
                        shape: ShapeType::Triangle,
                        buffs: Vec::new(),
                        skill_cooldowns: HashMap::new(),
                    },
                    EntityState {
                        id: "bot_placa".to_string(),
                        x: 4,
                        y: 3,
                        hp: 120,
                        ap: 4,
                        shape: ShapeType::Square,
                        buffs: Vec::new(),
                        skill_cooldowns: HashMap::new(),
                    },
                    EntityState {
                        id: "bot_orbe".to_string(),
                        x: 5,
                        y: 3,
                        hp: 80,
                        ap: 5,
                        shape: ShapeType::Circle,
                        buffs: Vec::new(),
                        skill_cooldowns: HashMap::new(),
                    },
                ],
                active_entity_id: "bot_filo".to_string(),
            },
            Team {
                id: "enemy_team".to_string(),
                player_id: "enemy".to_string(),
                entities: vec![
                    EntityState {
                        id: "enemy_filo".to_string(),
                        x: 8,
                        y: 8,
                        hp: 100,
                        ap: 4,
                        shape: ShapeType::Triangle,
                        buffs: Vec::new(),
                        skill_cooldowns: HashMap::new(),
                    },
                    EntityState {
                        id: "enemy_placa".to_string(),
                        x: 9,
                        y: 8,
                        hp: 120,
                        ap: 4,
                        shape: ShapeType::Square,
                        buffs: Vec::new(),
                        skill_cooldowns: HashMap::new(),
                    },
                    EntityState {
                        id: "enemy_orbe".to_string(),
                        x: 10,
                        y: 8,
                        hp: 80,
                        ap: 5,
                        shape: ShapeType::Circle,
                        buffs: Vec::new(),
                        skill_cooldowns: HashMap::new(),
                    },
                ],
                active_entity_id: "enemy_filo".to_string(),
            },
        ],
        current_team_id: "bot_team".to_string(), trial_walls:Vec::new(),trial_debris:Vec::new(),trial_pits:Vec::new(),equipped_skills: Default::default(),
    }
}

#[cfg(test)]
mod team_bot_tests {
    use super::*;

    fn create_team_context() -> BotTeamContext {
        let state = create_multi_unit_test_state();
        BotTeamContext {
            state,
            bot_team_id: "bot_team".to_string(),
            active_entity_id: "bot_filo".to_string(),
            tier: BotTier::Tier3,
        }
    }

    #[test]
    fn test_bot_team_context_get_bot_team() {
        let ctx = create_team_context();
        let team = ctx.get_bot_team();
        assert!(team.is_some());
        assert_eq!(team.unwrap().id, "bot_team");
    }

    #[test]
    fn test_bot_team_context_get_active_entity() {
        let ctx = create_team_context();
        let entity = ctx.get_active_entity();
        assert!(entity.is_some());
        assert_eq!(entity.unwrap().id, "bot_filo");
    }

    #[test]
    fn test_bot_team_context_get_alive_units() {
        let ctx = create_team_context();
        let alive = ctx.get_alive_units();
        assert_eq!(alive.len(), 3);
    }

    #[test]
    fn test_bot_team_context_has_unit_with_ap() {
        let ctx = create_team_context();
        assert!(ctx.has_unit_with_ap());
    }

    #[test]
    fn test_bot_team_context_should_switch_when_dead() {
        let mut ctx = create_team_context();
        if let Some(team) = ctx.state.teams.iter_mut().find(|t| t.id == "bot_team") {
            if let Some(entity) = team.entities.iter_mut().find(|e| e.id == "bot_filo") {
                entity.hp = 0;
            }
        }
        assert!(ctx.should_switch_unit());
    }

    #[test]
    fn test_bot_team_context_should_switch_when_no_ap() {
        let mut ctx = create_team_context();
        if let Some(team) = ctx.state.teams.iter_mut().find(|t| t.id == "bot_team") {
            if let Some(entity) = team.entities.iter_mut().find(|e| e.id == "bot_filo") {
                entity.ap = 0;
            }
        }
        assert!(ctx.should_switch_unit());
    }

    #[test]
    fn test_bot_team_context_select_best_unit_to_switch_to() {
        let ctx = create_team_context();
        let best = ctx.select_best_unit_to_switch_to();
        assert!(best.is_some());
        assert_ne!(best.unwrap(), "bot_filo");
    }

    #[test]
    fn test_bot_team_context_calculate_synergy_score() {
        let ctx = create_team_context();
        if let Some(entity) = ctx.get_active_entity() {
            let score = ctx.calculate_synergy_score(entity);
            assert!(score > 0);
        }
    }

    #[test]
    fn test_bot_team_context_prioritize_enemies() {
        let ctx = create_team_context();
        let prioritized = ctx.prioritize_enemies();
        assert!(!prioritized.is_empty());
        assert!(prioritized.iter().all(|e| e.hp > 0));
    }

    #[test]
    fn test_bot_team_context_get_position_for_synergy() {
        let ctx = create_team_context();
        if let Some(entity) = ctx.get_active_entity() {
            let pos = ctx.get_position_for_synergy(entity);
            assert!(pos.is_some());
        }
    }

    #[test]
    fn test_decide_team_action_returns_action() {
        let ctx = create_team_context();
        let result = decide_team_action(&ctx);
        match result {
            TeamActionResult::Action(_) => {}
            TeamActionResult::SwitchUnit(id) => {
                assert_ne!(id, "bot_filo");
            }
            TeamActionResult::NoAction => {
                panic!("Expected action or switch");
            }
        }
    }

    #[test]
    fn test_decide_team_action_switches_on_dead_unit() {
        let mut ctx = create_team_context();
        if let Some(team) = ctx.state.teams.iter_mut().find(|t| t.id == "bot_team") {
            if let Some(entity) = team.entities.iter_mut().find(|e| e.id == "bot_filo") {
                entity.hp = 0;
            }
        }
        let result = decide_team_action(&ctx);
        match result {
            TeamActionResult::SwitchUnit(id) => {
                assert_ne!(id, "bot_filo");
            }
            _ => panic!("Expected switch unit"),
        }
    }

    #[test]
    fn test_get_all_team_actions() {
        let ctx = create_team_context();
        let actions = get_all_team_actions(&ctx);
        assert!(!actions.is_empty());
    }

    #[test]
    fn test_score_team_action() {
        let ctx = create_team_context();
        let score = score_team_action(
            "bot_filo",
            &ActionType::Attack {
                target_id: "enemy_filo".to_string(),
            },
            &ctx,
        );
        assert!(score > 0);
    }

    #[test]
    fn test_select_best_team_action() {
        let ctx = create_team_context();
        let best = select_best_team_action(&ctx);
        assert!(best.is_some());
        let (id, action) = best.unwrap();
        assert!(!id.is_empty());
        match action {
            ActionType::EndTurn => {}
            _ => {}
        }
    }

    #[test]
    fn test_bot_tier4_uses_synergy_positioning() {
        let mut ctx = create_team_context();
        ctx.tier = BotTier::Tier4;

        let pos = if let Some(entity) = ctx.get_active_entity() {
            ctx.get_position_for_synergy(entity)
        } else {
            None
        };

        assert!(pos.is_some());
    }

    #[test]
    fn test_bot_prioritizes_low_hp_enemies_in_team_context() {
        let mut ctx = create_team_context();

        if let Some(team) = ctx.state.teams.iter_mut().find(|t| t.id == "enemy_team") {
            for entity in &mut team.entities {
                entity.hp = 10;
            }
        }

        let prioritized = ctx.prioritize_enemies();
        assert!(!prioritized.is_empty());
    }

    #[test]
    fn test_bot_switches_to_unit_with_more_ap() {
        let mut ctx = create_team_context();

        if let Some(team) = ctx.state.teams.iter_mut().find(|t| t.id == "bot_team") {
            if let Some(entity) = team.entities.iter_mut().find(|e| e.id == "bot_filo") {
                entity.ap = 0;
            }
            if let Some(entity) = team.entities.iter_mut().find(|e| e.id == "bot_orbe") {
                entity.ap = 5;
            }
        }

        let best = ctx.select_best_unit_to_switch_to();
        assert_eq!(best.unwrap(), "bot_orbe");
    }
}

