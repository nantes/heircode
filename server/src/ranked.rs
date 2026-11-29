use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Tier {
    S,
    A,
    B,
    C,
    D,
    F,
}

impl Tier {
    pub fn from_lp(lp: u32) -> Self {
        match lp {
            0..=199 => Tier::F,
            200..=399 => Tier::D,
            400..=799 => Tier::C,
            800..=1399 => Tier::B,
            1400..=2199 => Tier::A,
            _ => Tier::S,
        }
    }

    pub fn lp_for_next_tier(&self) -> u32 {
        match self {
            Tier::F => 200,
            Tier::D => 400,
            Tier::C => 800,
            Tier::B => 1400,
            Tier::A => 2200,
            Tier::S => u32::MAX,
        }
    }

    pub fn division(&self, lp: u32) -> u8 {
        if matches!(self, Tier::S) {
            let position = lp.saturating_sub(2200);
            let s_division_size = 1000;
            return ((position / s_division_size) as u8 + 1).min(3);
        }

        let tier_start = match self {
            Tier::F => 0,
            Tier::D => 200,
            Tier::C => 400,
            Tier::B => 800,
            Tier::A => 1400,
            Tier::S => unreachable!(),
        };
        let tier_range = self.lp_for_next_tier() - tier_start;
        let position = lp.saturating_sub(tier_start);
        let division_size = tier_range / 3;
        if division_size == 0 {
            return 1;
        }
        (position / division_size + 1).min(3) as u8
    }

    pub fn decay_per_week(&self) -> i32 {
        match self {
            Tier::F => 0,
            Tier::D | Tier::C => -3,
            Tier::B | Tier::A => -5,
            Tier::S => 0,
        }
    }

    pub fn has_decay(&self) -> bool {
        self.decay_per_week() != 0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Performance {
    HigherRated,
    SimilarRated,
    LowerRated,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MatchResult {
    Win,
    Loss,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct SeasonInfo {
    pub season_id: u32,
    pub start_timestamp: u64,
    pub end_timestamp: u64,
    pub active: bool,
}

impl SeasonInfo {
    pub fn new(season_id: u32, duration_days: u32) -> Self {
        let now = current_timestamp();
        Self {
            season_id,
            start_timestamp: now,
            end_timestamp: now + (duration_days as u64 * 24 * 60 * 60),
            active: true,
        }
    }

    pub fn days_remaining(&self) -> u32 {
        let now = current_timestamp();
        if now >= self.end_timestamp {
            return 0;
        }
        ((self.end_timestamp - now) / (24 * 60 * 60)) as u32
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RankedPlayer {
    pub player_id: String,
    pub lp: u32,
    pub tier: Tier,
    pub division: u8,
    pub wins: u32,
    pub losses: u32,
    pub win_streak: i32,
    pub last_match_time: u64,
    pub season_id: u32,
    pub games_played_this_season: u32,
}

impl RankedPlayer {
    pub fn new(player_id: String, season_id: u32) -> Self {
        let tier = Tier::from_lp(0);
        Self {
            player_id,
            lp: 0,
            tier,
            division: 1,
            wins: 0,
            losses: 0,
            win_streak: 0,
            last_match_time: current_timestamp(),
            season_id,
            games_played_this_season: 0,
        }
    }

    pub fn update_after_match(&mut self, result: MatchResult, opponent_tier: Tier) {
        let performance = self.calculate_performance(opponent_tier);
        let lp_change = calculate_lp_change(result, performance);

        self.lp = (self.lp as i32 + lp_change).max(0) as u32;

        match result {
            MatchResult::Win => {
                self.wins += 1;
                self.win_streak += 1;
            }
            MatchResult::Loss => {
                self.losses += 1;
                self.win_streak = self.win_streak.min(0) - 1;
            }
        }

        self.tier = Tier::from_lp(self.lp);
        self.division = self.tier.division(self.lp);
        self.last_match_time = current_timestamp();
        self.games_played_this_season += 1;
    }

    pub fn calculate_performance(&self, opponent_tier: Tier) -> Performance {
        let tier_order = |t: Tier| match t {
            Tier::S => 6,
            Tier::A => 5,
            Tier::B => 4,
            Tier::C => 3,
            Tier::D => 2,
            Tier::F => 1,
        };

        let self_tier_val = tier_order(self.tier);
        let opponent_tier_val = tier_order(opponent_tier);

        if self_tier_val < opponent_tier_val {
            Performance::HigherRated
        } else if self_tier_val > opponent_tier_val + 1 {
            Performance::LowerRated
        } else {
            Performance::SimilarRated
        }
    }

    pub fn apply_decay(&mut self) -> i32 {
        if !self.tier.has_decay() {
            return 0;
        }

        let weeks_inactive = self.weeks_since_last_match();
        if weeks_inactive == 0 {
            return 0;
        }

        let decay = self.tier.decay_per_week() * weeks_inactive as i32;
        self.lp = (self.lp as i32 + decay).max(0) as u32;
        self.tier = Tier::from_lp(self.lp);
        self.division = self.tier.division(self.lp);
        decay
    }

    pub fn weeks_since_last_match(&self) -> u32 {
        let now = current_timestamp();
        let seconds_since = now.saturating_sub(self.last_match_time);
        (seconds_since / (7 * 24 * 60 * 60)) as u32
    }

    pub fn win_rate(&self) -> f64 {
        let total = self.wins + self.losses;
        if total == 0 {
            return 0.5;
        }
        self.wins as f64 / total as f64
    }

    pub fn formatted_rank(&self) -> String {
        let div_str = match self.division {
            1 => "I",
            2 => "II",
            3 => "III",
            _ => "I",
        };
        let tier_char = match self.tier {
            Tier::S => "S",
            Tier::A => "A",
            Tier::B => "B",
            Tier::C => "C",
            Tier::D => "D",
            Tier::F => "F",
        };
        format!("{}{}", tier_char, div_str)
    }
}

pub fn calculate_lp_change(result: MatchResult, performance: Performance) -> i32 {
    match (result, performance) {
        (MatchResult::Win, Performance::HigherRated) => 35,
        (MatchResult::Win, Performance::SimilarRated) => 25,
        (MatchResult::Win, Performance::LowerRated) => 15,
        (MatchResult::Loss, Performance::HigherRated) => -5,
        (MatchResult::Loss, Performance::SimilarRated) => -15,
        (MatchResult::Loss, Performance::LowerRated) => -25,
    }
}

pub struct RankedManager {
    pub players: std::collections::HashMap<String, RankedPlayer>,
    pub current_season: SeasonInfo,
}

impl RankedManager {
    pub fn new() -> Self {
        Self {
            players: std::collections::HashMap::new(),
            current_season: SeasonInfo::new(1, 30),
        }
    }

    pub fn get_or_create_player(&mut self, player_id: String) -> &mut RankedPlayer {
        if !self.players.contains_key(&player_id) {
            let player = RankedPlayer::new(player_id.clone(), self.current_season.season_id);
            self.players.insert(player_id.clone(), player);
        }
        self.players.get_mut(&player_id).unwrap()
    }

    pub fn record_match(
        &mut self,
        player_id: &str,
        result: MatchResult,
        opponent_tier: Tier,
    ) -> i32 {
        let player = self.get_or_create_player(player_id.to_string());
        let lp_before = player.lp;
        player.update_after_match(result, opponent_tier);
        player.lp as i32 - lp_before as i32
    }

    pub fn get_leaderboard(&self, limit: usize) -> Vec<&RankedPlayer> {
        let mut players: Vec<_> = self.players.values().collect();
        players.sort_by(|a, b| b.lp.cmp(&a.lp));
        players.truncate(limit);
        players
    }

    pub fn get_tier_leaderboard(&self, tier: Tier, limit: usize) -> Vec<&RankedPlayer> {
        let mut players: Vec<_> = self.players.values().filter(|p| p.tier == tier).collect();
        players.sort_by(|a, b| b.lp.cmp(&a.lp));
        players.truncate(limit);
        players
    }

    pub fn apply_decay_to_all(&mut self) -> u32 {
        let mut affected = 0u32;
        for player in self.players.values_mut() {
            if player.weeks_since_last_match() > 0 {
                player.apply_decay();
                affected += 1;
            }
        }
        affected
    }

    pub fn new_season(&mut self) -> u32 {
        let new_season_id = self.current_season.season_id + 1;
        self.current_season = SeasonInfo::new(new_season_id, 30);

        for player in self.players.values_mut() {
            player.season_id = new_season_id;
            player.games_played_this_season = 0;
        }

        new_season_id
    }
}

impl Default for RankedManager {
    fn default() -> Self {
        Self::new()
    }
}

fn current_timestamp() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_tier_from_lp() {
        assert_eq!(Tier::from_lp(0), Tier::F);
        assert_eq!(Tier::from_lp(199), Tier::F);
        assert_eq!(Tier::from_lp(200), Tier::D);
        assert_eq!(Tier::from_lp(400), Tier::C);
        assert_eq!(Tier::from_lp(800), Tier::B);
        assert_eq!(Tier::from_lp(1400), Tier::A);
        assert_eq!(Tier::from_lp(2200), Tier::S);
    }

    #[test]
    fn test_division() {
        assert_eq!(Tier::F.division(0), 1);
        assert_eq!(Tier::F.division(65), 1);
        assert_eq!(Tier::F.division(66), 2);
        assert_eq!(Tier::F.division(131), 2);
        assert_eq!(Tier::F.division(132), 3);
        assert_eq!(Tier::F.division(199), 3);

        assert_eq!(Tier::S.division(2200), 1);
        assert_eq!(Tier::S.division(2999), 1);
        assert_eq!(Tier::S.division(3200), 2);
    }

    #[test]
    fn test_calculate_lp_change() {
        assert_eq!(
            calculate_lp_change(MatchResult::Win, Performance::HigherRated),
            35
        );
        assert_eq!(
            calculate_lp_change(MatchResult::Win, Performance::SimilarRated),
            25
        );
        assert_eq!(
            calculate_lp_change(MatchResult::Win, Performance::LowerRated),
            15
        );
        assert_eq!(
            calculate_lp_change(MatchResult::Loss, Performance::HigherRated),
            -5
        );
        assert_eq!(
            calculate_lp_change(MatchResult::Loss, Performance::SimilarRated),
            -15
        );
        assert_eq!(
            calculate_lp_change(MatchResult::Loss, Performance::LowerRated),
            -25
        );
    }

    #[test]
    fn test_ranked_player_creation() {
        let player = RankedPlayer::new("test".to_string(), 1);
        assert_eq!(player.lp, 0);
        assert_eq!(player.tier, Tier::F);
        assert_eq!(player.division, 1);
        assert_eq!(player.wins, 0);
        assert_eq!(player.losses, 0);
        assert_eq!(player.win_streak, 0);
    }

    #[test]
    fn test_win_increases_lp() {
        let mut player = RankedPlayer::new("test".to_string(), 1);
        player.update_after_match(MatchResult::Win, Tier::F);
        assert_eq!(player.lp, 25);
        assert_eq!(player.wins, 1);
        assert_eq!(player.win_streak, 1);
    }

    #[test]
    fn test_loss_decreases_lp() {
        let mut player = RankedPlayer::new("test".to_string(), 1);
        player.update_after_match(MatchResult::Loss, Tier::F);
        assert_eq!(player.lp, 0);
        assert_eq!(player.losses, 1);
        assert_eq!(player.win_streak, -1);
    }

    #[test]
    fn test_win_vs_higher_rated() {
        let mut player = RankedPlayer::new("test".to_string(), 1);
        player.lp = 500;
        player.tier = Tier::C;
        player.update_after_match(MatchResult::Win, Tier::A);
        assert_eq!(player.lp, 535);
    }

    #[test]
    fn test_loss_vs_lower_rated() {
        let mut player = RankedPlayer::new("test".to_string(), 1);
        player.lp = 500;
        player.tier = Tier::C;
        player.update_after_match(MatchResult::Loss, Tier::F);
        assert_eq!(player.lp, 475);
    }

    #[test]
    fn test_tier_promotion() {
        let mut player = RankedPlayer::new("test".to_string(), 1);
        player.lp = 190;
        player.update_after_match(MatchResult::Win, Tier::F);
        assert_eq!(player.tier, Tier::D);
    }

    #[test]
    fn test_lp_cannot_go_below_zero() {
        let mut player = RankedPlayer::new("test".to_string(), 1);
        for _ in 0..20 {
            player.update_after_match(MatchResult::Loss, Tier::S);
        }
        assert_eq!(player.lp, 0);
    }

    #[test]
    fn test_win_rate_calculation() {
        let mut player = RankedPlayer::new("test".to_string(), 1);
        assert_eq!(player.win_rate(), 0.5);

        player.wins = 3;
        player.losses = 1;
        assert_eq!(player.win_rate(), 0.75);
    }

    #[test]
    fn test_formatted_rank() {
        let mut player = RankedPlayer::new("test".to_string(), 1);
        assert_eq!(player.formatted_rank(), "FI");

        player.lp = 250;
        player.tier = Tier::D;
        player.division = 2;
        assert_eq!(player.formatted_rank(), "DII");
    }

    #[test]
    fn test_season_info() {
        let season = SeasonInfo::new(1, 30);
        assert_eq!(season.season_id, 1);
        assert!(season.active);
        assert!(season.days_remaining() <= 30);
    }

    #[test]
    fn test_ranked_manager() {
        let mut manager = RankedManager::new();
        let lp_change = manager.record_match("player1", MatchResult::Win, Tier::F);
        assert_eq!(lp_change, 25);
        assert_eq!(manager.players.get("player1").unwrap().wins, 1);
    }

    #[test]
    fn test_leaderboard() {
        let mut manager = RankedManager::new();
        manager.record_match("p1", MatchResult::Win, Tier::F);
        manager.record_match("p2", MatchResult::Win, Tier::F);
        manager.record_match("p2", MatchResult::Win, Tier::F);

        let leaderboard = manager.get_leaderboard(10);
        assert_eq!(leaderboard.len(), 2);
        assert_eq!(leaderboard[0].player_id, "p2");
        assert_eq!(leaderboard[1].player_id, "p1");
    }

    #[test]
    fn test_tier_leaderboard() {
        let mut manager = RankedManager::new();
        manager.record_match("p1", MatchResult::Win, Tier::F);
        manager.record_match("p2", MatchResult::Win, Tier::F);

        let p2 = manager.get_or_create_player("p2".to_string());
        p2.lp = 250;
        p2.tier = Tier::D;
        p2.division = 2;

        let f_leaders = manager.get_tier_leaderboard(Tier::F, 10);
        let d_leaders = manager.get_tier_leaderboard(Tier::D, 10);
        assert_eq!(f_leaders.len(), 1);
        assert_eq!(d_leaders.len(), 1);
    }

    #[test]
    fn test_performance_calculation() {
        let player = RankedPlayer::new("test".to_string(), 1);
        assert_eq!(
            player.calculate_performance(Tier::F),
            Performance::SimilarRated
        );
        assert_eq!(
            player.calculate_performance(Tier::S),
            Performance::HigherRated
        );
        assert_eq!(
            player.calculate_performance(Tier::D),
            Performance::HigherRated
        );
    }

    #[test]
    fn test_decay_tiers() {
        assert_eq!(Tier::F.decay_per_week(), 0);
        assert_eq!(Tier::D.decay_per_week(), -3);
        assert_eq!(Tier::C.decay_per_week(), -3);
        assert_eq!(Tier::B.decay_per_week(), -5);
        assert_eq!(Tier::A.decay_per_week(), -5);
        assert_eq!(Tier::S.decay_per_week(), 0);
    }
}

