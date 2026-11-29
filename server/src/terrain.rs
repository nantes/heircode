use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_terrain_types_defined() {
        let terrain = TerrainType::Floor;
        assert!(matches!(terrain, TerrainType::Floor));
    }

    #[test]
    fn test_wall_hp() {
        let mut wall = Wall::new(50);
        wall.take_damage(30);
        assert_eq!(wall.hp, 20);
        assert!(!wall.is_destroyed());
    }

    #[test]
    fn test_wall_destroyed_at_zero() {
        let mut wall = Wall::new(50);
        wall.take_damage(50);
        assert_eq!(wall.hp, 0);
        assert!(wall.is_destroyed());
    }

    #[test]
    fn test_pit_causes_death() {
        let mut entity = EntityState {
            id: "test".to_string(),
            x: 0,
            y: 0,
            hp: 100,
            ap: 4,
            shape: ShapeType::Triangle,
            buffs: Vec::new(),
            skill_cooldowns: HashMap::new(),
            status_effects: Vec::new(),
        };
        apply_terrain_effect(&mut entity, &TerrainType::Pit);
        assert_eq!(entity.hp, 0);
    }

    #[test]
    fn test_water_damage() {
        let mut entity = EntityState {
            id: "test".to_string(),
            x: 0,
            y: 0,
            hp: 100,
            ap: 4,
            shape: ShapeType::Triangle,
            buffs: Vec::new(),
            skill_cooldowns: HashMap::new(),
            status_effects: Vec::new(),
        };
        apply_terrain_effect(&mut entity, &TerrainType::Water);
        assert_eq!(entity.hp, 95); // 5 damage from water
    }

    #[test]
    fn test_fire_damage() {
        let mut entity = EntityState {
            id: "test".to_string(),
            x: 0,
            y: 0,
            hp: 100,
            ap: 4,
            shape: ShapeType::Triangle,
            buffs: Vec::new(),
            skill_cooldowns: HashMap::new(),
            status_effects: Vec::new(),
        };
        apply_terrain_effect(&mut entity, &TerrainType::Fire);
        assert_eq!(entity.hp, 90); // 10 damage from fire
    }

    #[test]
    fn test_portal_activation() {
        let turn = 5;
        let portal = Portal::new(2, 2, 9, 9);
        assert!(portal.is_active(turn));
        assert!(!portal.is_active(4));
    }

    #[test]
    fn test_portal_teleport() {
        let portal_a = Portal::new(2, 2, 9, 9);
        let portal_b = Portal::new(9, 9, 2, 2);
        let mut pos = (2, 2);

        pos = portal_a.teleport_to_linked(pos.0, pos.1, &portal_b);
        assert_eq!(pos, (9, 9));
    }

    #[test]
    fn test_fire_spread_chance() {
        let spread_chance = 0.1;
        let mut rng_state = 0.05f32;
        let will_spread = rng_state < spread_chance;
        assert!(will_spread);

        rng_state = 0.5f32;
        let will_spread2 = rng_state < spread_chance;
        assert!(!will_spread2);
    }

    #[test]
    fn test_fire_extinguished() {
        let fire = Fire::new(30);
        let remaining = fire.extinguish(40);
        assert_eq!(remaining, 0);
    }

    #[test]
    fn test_burning_status_effect() {
        let mut entity = EntityState {
            id: "test".to_string(),
            x: 0,
            y: 0,
            hp: 100,
            ap: 4,
            shape: ShapeType::Triangle,
            buffs: Vec::new(),
            skill_cooldowns: HashMap::new(),
            status_effects: Vec::new(),
        };
        add_status_effect(&mut entity, StatusEffect::Burning(3));
        assert_eq!(entity.status_effects.len(), 1);
    }

    #[test]
    fn test_status_tick() {
        let mut entity = EntityState {
            id: "test".to_string(),
            x: 0,
            y: 0,
            hp: 100,
            ap: 4,
            shape: ShapeType::Triangle,
            buffs: Vec::new(),
            skill_cooldowns: HashMap::new(),
            status_effects: vec![StatusEffect::Burning(3)],
        };
        let damage = tick_status_effects(&mut entity);
        assert_eq!(damage, 10);
        assert_eq!(entity.status_effects[0], StatusEffect::Burning(2));
    }

    #[test]
    fn test_status_expires() {
        let mut entity = EntityState {
            id: "test".to_string(),
            x: 0,
            y: 0,
            hp: 100,
            ap: 4,
            shape: ShapeType::Triangle,
            buffs: Vec::new(),
            skill_cooldowns: HashMap::new(),
            status_effects: vec![StatusEffect::Burning(1)],
        };
        tick_status_effects(&mut entity);
        assert!(entity.status_effects.is_empty());
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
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
    pub status_effects: Vec<StatusEffect>,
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
    DefenseUp(i32),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum StatusEffect {
    Burning(i32), // turns remaining
    Shocked(i32),
    Rooted(i32),
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum TerrainType {
    Floor,
    Wall,
    Pit,
    Water,
    Fire,
    Portal(i32, i32), // Linked portal position (x, y)
}

pub struct Wall {
    hp: i32,
    max_hp: i32,
}

impl Wall {
    pub fn new(max_hp: i32) -> Self {
        Self { hp: max_hp, max_hp }
    }

    pub fn take_damage(&mut self, amount: i32) {
        self.hp = (self.hp - amount).max(0);
    }

    pub fn is_destroyed(&self) -> bool {
        self.hp <= 0
    }

    pub fn repair(&mut self, amount: i32) {
        self.hp = (self.hp + amount).min(self.max_hp);
    }
}

#[allow(dead_code)]
pub struct Fire {
    hp: i32,
    max_hp: i32,
    damage_per_turn: i32,
}

impl Fire {
    pub fn new(hp: i32) -> Self {
        Self {
            hp,
            max_hp: hp,
            damage_per_turn: 10,
        }
    }

    pub fn damage(&self) -> i32 {
        self.damage_per_turn
    }

    pub fn extinguish(&self, water_amount: i32) -> i32 {
        (self.hp - water_amount).max(0)
    }

    pub fn spread_chance(&self) -> f32 {
        0.1 // 10% chance
    }
}

#[allow(dead_code)]
pub struct Portal {
    x: i32,
    y: i32,
    linked_x: i32,
    linked_y: i32,
    activation_turn: i32,
}

impl Portal {
    pub fn new(x: i32, y: i32, linked_x: i32, linked_y: i32) -> Self {
        Self {
            x,
            y,
            linked_x,
            linked_y,
            activation_turn: 5,
        }
    }

    pub fn is_active(&self, current_turn: i32) -> bool {
        current_turn >= self.activation_turn
    }

    pub fn teleport_to_linked(&self, x: i32, y: i32, linked: &Portal) -> (i32, i32) {
        if x == self.x && y == self.y {
            (linked.x, linked.y)
        } else {
            (x, y)
        }
    }

    pub fn position(&self) -> (i32, i32) {
        (self.x, self.y)
    }
}

pub fn apply_terrain_effect(entity: &mut EntityState, terrain: &TerrainType) {
    match terrain {
        TerrainType::Pit => {
            entity.hp = 0;
        }
        TerrainType::Water => {
            entity.hp -= 5; // 5 damage per turn
            if !entity.status_effects.contains(&StatusEffect::Shocked(2)) {
                entity.status_effects.push(StatusEffect::Shocked(2));
            }
        }
        TerrainType::Fire => {
            entity.hp -= 10; // 10 damage per turn
            if !entity.status_effects.contains(&StatusEffect::Burning(3)) {
                entity.status_effects.push(StatusEffect::Burning(3));
            }
        }
        TerrainType::Wall | TerrainType::Floor | TerrainType::Portal(_, _) => {
            // No direct effect
        }
    }
}

pub fn add_status_effect(entity: &mut EntityState, effect: StatusEffect) {
    if !entity.status_effects.contains(&effect) {
        entity.status_effects.push(effect);
    }
}

pub fn tick_status_effects(entity: &mut EntityState) -> i32 {
    let mut total_damage = 0;
    let mut new_effects = Vec::new();

    for effect in entity.status_effects.iter() {
        match effect {
            StatusEffect::Burning(turns) => {
                total_damage += 10;
                if *turns > 1 {
                    new_effects.push(StatusEffect::Burning(turns - 1));
                }
            }
            StatusEffect::Shocked(turns) => {
                total_damage += 5;
                if *turns > 1 {
                    new_effects.push(StatusEffect::Shocked(turns - 1));
                }
            }
            StatusEffect::Rooted(turns) => {
                if *turns > 1 {
                    new_effects.push(StatusEffect::Rooted(turns - 1));
                }
            }
        }
    }

    entity.hp -= total_damage;
    entity.status_effects = new_effects;
    total_damage
}

pub fn can_move_to(terrain: &TerrainType) -> bool {
    match terrain {
        TerrainType::Floor | TerrainType::Portal(_, _) => true,
        TerrainType::Wall | TerrainType::Pit | TerrainType::Water | TerrainType::Fire => false,
    }
}

pub fn movement_cost(terrain: &TerrainType) -> i32 {
    match terrain {
        TerrainType::Floor | TerrainType::Portal(_, _) => 1,
        TerrainType::Water | TerrainType::Fire => 2,
        TerrainType::Wall | TerrainType::Pit => i32::MAX,
    }
}

pub struct GameMap {
    width: i32,
    height: i32,
    tiles: Vec<Vec<TerrainType>>,
    walls: HashMap<(i32, i32), Wall>,
    fires: HashMap<(i32, i32), Fire>,
    portals: Vec<Portal>,
}

impl GameMap {
    pub fn new(width: i32, height: i32) -> Self {
        let tiles = vec![vec![TerrainType::Floor; height as usize]; width as usize];
        Self {
            width,
            height,
            tiles,
            walls: HashMap::new(),
            fires: HashMap::new(),
            portals: Vec::new(),
        }
    }

    pub fn set_tile(&mut self, x: i32, y: i32, terrain: TerrainType) {
        if self.is_valid_pos(x, y) {
            self.tiles[x as usize][y as usize] = terrain;
        }
    }

    pub fn get_tile(&self, x: i32, y: i32) -> Option<&TerrainType> {
        if self.is_valid_pos(x, y) {
            Some(&self.tiles[x as usize][y as usize])
        } else {
            None
        }
    }

    pub fn add_wall(&mut self, x: i32, y: i32, hp: i32) {
        self.walls.insert((x, y), Wall::new(hp));
        self.set_tile(x, y, TerrainType::Wall);
    }

    pub fn damage_wall(&mut self, x: i32, y: i32, damage: i32) -> bool {
        if let Some(wall) = self.walls.get_mut(&(x, y)) {
            wall.take_damage(damage);
            if wall.is_destroyed() {
                self.walls.remove(&(x, y));
                self.set_tile(x, y, TerrainType::Floor);
                return true;
            }
        }
        false
    }

    pub fn add_fire(&mut self, x: i32, y: i32) {
        self.fires.insert((x, y), Fire::new(30));
        self.set_tile(x, y, TerrainType::Fire);
    }

    pub fn extinguish_fire(&mut self, x: i32, y: i32, water: i32) -> bool {
        if let Some(fire) = self.fires.get_mut(&(x, y)) {
            let remaining = fire.extinguish(water);
            if remaining == 0 {
                self.fires.remove(&(x, y));
                self.set_tile(x, y, TerrainType::Floor);
                return true;
            }
        }
        false
    }

    pub fn add_portal(&mut self, x: i32, y: i32, linked_x: i32, linked_y: i32) {
        let portal = Portal::new(x, y, linked_x, linked_y);
        self.portals.push(portal);
        self.set_tile(x, y, TerrainType::Portal(linked_x, linked_y));
    }

    pub fn is_valid_pos(&self, x: i32, y: i32) -> bool {
        x >= 0 && x < self.width && y >= 0 && y < self.height
    }

    pub fn apply_terrain_damage(&self, entity: &mut EntityState) {
        if let Some(terrain) = self.get_tile(entity.x, entity.y) {
            apply_terrain_effect(entity, terrain);
        }
    }

    pub fn tick_hazards(&mut self) -> Vec<(i32, i32)> {
        let mut spread_positions = Vec::new();

        // Fire spread
        let fires: Vec<(i32, i32)> = self.fires.keys().cloned().collect();
        for (x, y) in fires {
            let _fire = self.fires.get(&(x, y));
            // Check spread chance (simplified)
            if (x + y) % 10 == 0 {
                // Spread to adjacent
                let directions = [(1, 0), (-1, 0), (0, 1), (0, -1)];
                for (dx, dy) in directions {
                    let nx = x + dx;
                    let ny = y + dy;
                    if self.is_valid_pos(nx, ny) && !self.fires.contains_key(&(nx, ny)) {
                        if let Some(TerrainType::Floor) = self.get_tile(nx, ny) {
                            spread_positions.push((nx, ny));
                        }
                    }
                }
            }
        }

        for (x, y) in &spread_positions {
            self.add_fire(*x, *y);
        }

        spread_positions
    }
}

