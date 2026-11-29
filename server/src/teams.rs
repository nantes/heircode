use serde::{Deserialize, Serialize};

pub const MAX_ROSTER_SIZE: usize = 20;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TeamRecord {
    pub id: i32,
    pub match_id: String,
    pub player_id: String,
    pub is_bot: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TeamEntityRecord {
    pub id: i32,
    pub team_id: i32,
    pub entity_id: String,
    pub slot: i32,
    pub is_active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RosterRecord {
    pub id: i32,
    pub player_id: String,
    pub entity_id: String,
    pub slot: i32,
    pub is_active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TeamSynergyRecord {
    pub id: i32,
    pub team_id: i32,
    pub synergy_type: String,
    pub bonus_value: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RosterSummary {
    pub count: i32,
    pub max_size: i32,
    pub units: Vec<RosterRecord>,
}

impl RosterSummary {
    pub fn is_full(&self) -> bool {
        self.count >= self.max_size
    }

    pub fn available_slots(&self) -> i32 {
        self.max_size - self.count
    }
}

pub struct TeamManager {
    pub pool: Option<sqlx::PgPool>,
}

impl TeamManager {
    pub fn new(pool: Option<sqlx::PgPool>) -> Self {
        Self { pool }
    }

    pub async fn create_team(&self, match_id: &str, player_id: &str, is_bot: bool) -> Option<i32> {
        let pool = self.pool.as_ref()?;

        let row = sqlx::query_scalar::<_, i64>(
            "INSERT INTO teams (match_id, player_id, is_bot) VALUES ($1, $2, $3) RETURNING id",
        )
        .bind(match_id)
        .bind(player_id)
        .bind(is_bot)
        .fetch_one(pool)
        .await
        .ok()?;

        Some(row as i32)
    }

    pub async fn add_entity_to_team(
        &self,
        team_id: i32,
        entity_id: &str,
        slot: i32,
        is_active: bool,
    ) -> bool {
        let pool = match &self.pool {
            Some(p) => p,
            None => return false,
        };

        sqlx::query(
            "INSERT INTO team_entities (team_id, entity_id, slot, is_active) VALUES ($1, $2, $3, $4)"
        )
        .bind(team_id)
        .bind(entity_id)
        .bind(slot)
        .bind(is_active)
        .execute(pool)
        .await
        .is_ok()
    }

    pub async fn get_teams_for_match(&self, match_id: &str) -> Vec<TeamRecord> {
        let pool = match &self.pool {
            Some(p) => p,
            None => return vec![],
        };

        let rows = sqlx::query_as::<_, (i32, String, String, bool)>(
            "SELECT id, match_id, player_id, is_bot FROM teams WHERE match_id = $1",
        )
        .bind(match_id)
        .fetch_all(pool)
        .await
        .unwrap_or_default();

        rows.into_iter()
            .map(|(id, match_id, player_id, is_bot)| TeamRecord {
                id,
                match_id,
                player_id,
                is_bot,
            })
            .collect()
    }

    pub async fn get_entities_for_team(&self, team_id: i32) -> Vec<TeamEntityRecord> {
        let pool = match &self.pool {
            Some(p) => p,
            None => return vec![],
        };

        let rows = sqlx::query_as::<_, (i32, i32, String, i32, bool)>(
            "SELECT id, team_id, entity_id, slot, is_active FROM team_entities WHERE team_id = $1",
        )
        .bind(team_id)
        .fetch_all(pool)
        .await
        .unwrap_or_default();

        rows.into_iter()
            .map(
                |(id, team_id, entity_id, slot, is_active)| TeamEntityRecord {
                    id,
                    team_id,
                    entity_id,
                    slot,
                    is_active,
                },
            )
            .collect()
    }

    pub async fn update_active_entity(&self, team_id: i32, entity_id: &str) -> bool {
        let pool = match &self.pool {
            Some(p) => p,
            None => return false,
        };

        sqlx::query("UPDATE team_entities SET is_active = FALSE WHERE team_id = $1")
            .bind(team_id)
            .execute(pool)
            .await
            .is_ok()
            && sqlx::query(
                "UPDATE team_entities SET is_active = TRUE WHERE team_id = $1 AND entity_id = $2",
            )
            .bind(team_id)
            .bind(entity_id)
            .execute(pool)
            .await
            .is_ok()
    }

    pub async fn add_to_roster(&self, player_id: &str, entity_id: &str, slot: i32) -> bool {
        let pool = match &self.pool {
            Some(p) => p,
            None => return false,
        };

        sqlx::query(
            "INSERT INTO rosters (player_id, entity_id, slot) VALUES ($1, $2, $3)
             ON CONFLICT (player_id, entity_id) DO UPDATE SET slot = $3",
        )
        .bind(player_id)
        .bind(entity_id)
        .bind(slot)
        .execute(pool)
        .await
        .is_ok()
    }

    pub async fn get_player_roster(&self, player_id: &str) -> Vec<RosterRecord> {
        let pool = match &self.pool {
            Some(p) => p,
            None => return vec![],
        };

        let rows = sqlx::query_as::<_, (i32, String, String, i32, bool)>(
            "SELECT id, player_id, entity_id, slot, is_active FROM rosters WHERE player_id = $1 ORDER BY slot"
        )
        .bind(player_id)
        .fetch_all(pool)
        .await
        .unwrap_or_default();

        rows.into_iter()
            .map(|(id, player_id, entity_id, slot, is_active)| RosterRecord {
                id,
                player_id,
                entity_id,
                slot,
                is_active,
            })
            .collect()
    }

    pub async fn get_roster_count(&self, player_id: &str) -> i32 {
        let pool = match &self.pool {
            Some(p) => p,
            None => return 0,
        };

        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM rosters WHERE player_id = $1")
            .bind(player_id)
            .fetch_one(pool)
            .await
            .unwrap_or(0) as i32
    }

    pub async fn remove_from_roster(&self, player_id: &str, entity_id: &str) -> bool {
        let pool = match &self.pool {
            Some(p) => p,
            None => return false,
        };

        sqlx::query("DELETE FROM rosters WHERE player_id = $1 AND entity_id = $2")
            .bind(player_id)
            .bind(entity_id)
            .execute(pool)
            .await
            .is_ok()
    }

    pub async fn can_add_to_roster(&self, player_id: &str) -> bool {
        let count = self.get_roster_count(player_id).await;
        count < MAX_ROSTER_SIZE as i32
    }

    pub async fn add_to_roster_with_check(
        &self,
        player_id: &str,
        entity_id: &str,
        slot: i32,
    ) -> Result<bool, &'static str> {
        if !self.can_add_to_roster(player_id).await {
            return Err("Roster is full (max 20 units)");
        }
        if self.add_to_roster(player_id, entity_id, slot).await {
            Ok(true)
        } else {
            Err("Failed to add to roster")
        }
    }

    pub async fn retire_unit(&self, player_id: &str, entity_id: &str) -> bool {
        self.remove_from_roster(player_id, entity_id).await
    }

    pub async fn get_roster_summary(&self, player_id: &str) -> RosterSummary {
        let roster = self.get_player_roster(player_id).await;
        RosterSummary {
            count: roster.len() as i32,
            max_size: MAX_ROSTER_SIZE as i32,
            units: roster,
        }
    }

    pub async fn update_unit_slot(&self, player_id: &str, entity_id: &str, new_slot: i32) -> bool {
        let pool = match &self.pool {
            Some(p) => p,
            None => return false,
        };

        sqlx::query("UPDATE rosters SET slot = $1 WHERE player_id = $2 AND entity_id = $3")
            .bind(new_slot)
            .bind(player_id)
            .bind(entity_id)
            .execute(pool)
            .await
            .is_ok()
    }

    pub async fn set_active_unit(&self, player_id: &str, entity_id: &str) -> bool {
        let pool = match &self.pool {
            Some(p) => p,
            None => return false,
        };

        sqlx::query("UPDATE rosters SET is_active = FALSE WHERE player_id = $1")
            .bind(player_id)
            .execute(pool)
            .await
            .is_ok()
            && sqlx::query(
                "UPDATE rosters SET is_active = TRUE WHERE player_id = $1 AND entity_id = $2",
            )
            .bind(player_id)
            .bind(entity_id)
            .execute(pool)
            .await
            .is_ok()
    }

    pub async fn save_team_synergy(
        &self,
        team_id: i32,
        synergy_type: &str,
        bonus_value: i32,
    ) -> bool {
        let pool = match &self.pool {
            Some(p) => p,
            None => return false,
        };

        sqlx::query(
            "INSERT INTO team_synergies (team_id, synergy_type, bonus_value) VALUES ($1, $2, $3)",
        )
        .bind(team_id)
        .bind(synergy_type)
        .bind(bonus_value)
        .execute(pool)
        .await
        .is_ok()
    }
}

impl Default for TeamManager {
    fn default() -> Self {
        Self::new(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_team_record_creation() {
        let record = TeamRecord {
            id: 1,
            match_id: "match_123".to_string(),
            player_id: "player_1".to_string(),
            is_bot: false,
        };
        assert_eq!(record.match_id, "match_123");
        assert!(!record.is_bot);
    }

    #[test]
    fn test_roster_record_creation() {
        let record = RosterRecord {
            id: 1,
            player_id: "player_1".to_string(),
            entity_id: "entity_abc".to_string(),
            slot: 0,
            is_active: true,
        };
        assert_eq!(record.slot, 0);
        assert!(record.is_active);
    }

    #[test]
    fn test_team_entity_record_creation() {
        let record = TeamEntityRecord {
            id: 1,
            team_id: 1,
            entity_id: "filo_001".to_string(),
            slot: 0,
            is_active: true,
        };
        assert_eq!(record.team_id, 1);
        assert!(record.is_active);
    }

    #[test]
    fn test_synergy_record_creation() {
        let record = TeamSynergyRecord {
            id: 1,
            team_id: 1,
            synergy_type: "damage_bonus".to_string(),
            bonus_value: 15,
        };
        assert_eq!(record.synergy_type, "damage_bonus");
        assert_eq!(record.bonus_value, 15);
    }

    #[test]
    fn test_team_manager_default() {
        let manager = TeamManager::default();
        assert!(manager.pool.is_none());
    }

    #[test]
    fn test_team_record_with_bot() {
        let record = TeamRecord {
            id: 2,
            match_id: "match_456".to_string(),
            player_id: "bot_tier3".to_string(),
            is_bot: true,
        };
        assert!(record.is_bot);
    }

    #[test]
    fn test_roster_multiple_slots() {
        let records = vec![
            RosterRecord {
                id: 1,
                player_id: "player_1".to_string(),
                entity_id: "entity_a".to_string(),
                slot: 0,
                is_active: true,
            },
            RosterRecord {
                id: 2,
                player_id: "player_1".to_string(),
                entity_id: "entity_b".to_string(),
                slot: 1,
                is_active: false,
            },
            RosterRecord {
                id: 3,
                player_id: "player_1".to_string(),
                entity_id: "entity_c".to_string(),
                slot: 2,
                is_active: false,
            },
        ];
        assert_eq!(records.len(), 3);
        assert!(records[0].is_active);
        assert!(!records[1].is_active);
    }

    #[test]
    fn test_synergy_bonus_types() {
        let synergies = vec![
            TeamSynergyRecord {
                id: 1,
                team_id: 1,
                synergy_type: "damage_bonus".to_string(),
                bonus_value: 15,
            },
            TeamSynergyRecord {
                id: 2,
                team_id: 1,
                synergy_type: "defense_bonus".to_string(),
                bonus_value: 20,
            },
            TeamSynergyRecord {
                id: 3,
                team_id: 1,
                synergy_type: "speed_bonus".to_string(),
                bonus_value: 5,
            },
        ];
        assert_eq!(synergies.len(), 3);
        let total: i32 = synergies.iter().map(|s| s.bonus_value).sum();
        assert_eq!(total, 40);
    }

    #[test]
    fn test_max_roster_size_constant() {
        assert_eq!(MAX_ROSTER_SIZE, 20);
    }

    #[test]
    fn test_roster_summary_is_full() {
        let summary = RosterSummary {
            count: 20,
            max_size: 20,
            units: vec![],
        };
        assert!(summary.is_full());
        assert_eq!(summary.available_slots(), 0);
    }

    #[test]
    fn test_roster_summary_has_slots() {
        let summary = RosterSummary {
            count: 15,
            max_size: 20,
            units: vec![],
        };
        assert!(!summary.is_full());
        assert_eq!(summary.available_slots(), 5);
    }

    #[test]
    fn test_roster_summary_empty() {
        let summary = RosterSummary {
            count: 0,
            max_size: 20,
            units: vec![],
        };
        assert!(!summary.is_full());
        assert_eq!(summary.available_slots(), 20);
    }

    #[test]
    fn test_roster_record_with_details() {
        let record = RosterRecord {
            id: 1,
            player_id: "player_test".to_string(),
            entity_id: "filo_001".to_string(),
            slot: 5,
            is_active: false,
        };
        assert_eq!(record.slot, 5);
        assert!(!record.is_active);
        assert_eq!(record.player_id, "player_test");
    }
}

