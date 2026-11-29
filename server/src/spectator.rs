use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpectatorSession {
    pub session_id: String,
    pub match_id: String,
    pub delay_seconds: u32,
    pub viewer_count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReplayFrame {
    pub tick: u32,
    pub game_state: String,
    pub timestamp: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Replay {
    pub match_id: String,
    pub frames: VecDeque<ReplayFrame>,
    pub max_frames: usize,
    pub created_at: u64,
}

impl Replay {
    pub fn new(match_id: String, max_frames: usize) -> Self {
        Self {
            match_id,
            frames: VecDeque::with_capacity(max_frames),
            max_frames,
            created_at: current_timestamp(),
        }
    }

    pub fn add_frame(&mut self, tick: u32, game_state: String) {
        if self.frames.len() >= self.max_frames {
            self.frames.pop_front();
        }
        self.frames.push_back(ReplayFrame {
            tick,
            game_state,
            timestamp: current_timestamp(),
        });
    }

    pub fn get_delayed_frame(&self, tick: u32, delay_seconds: u32) -> Option<&ReplayFrame> {
        let current_time = current_timestamp();
        self.frames
            .iter()
            .rev()
            .find(|f| current_time - f.timestamp >= delay_seconds as u64 && f.tick <= tick)
    }

    pub fn get_recent_frames(&self, count: usize) -> Vec<&ReplayFrame> {
        self.frames.iter().rev().take(count).collect()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Emote {
    pub id: String,
    pub name: String,
    pub emoticon: String,
    pub unlock_level: u32,
    pub is_premium: bool,
}

pub struct EmoteManager {
    pub global_emotes: Vec<Emote>,
    pub premium_emotes: Vec<Emote>,
    pub player_unlocks: HashMap<String, HashMap<String, bool>>,
}

impl EmoteManager {
    pub fn new() -> Self {
        Self {
            global_emotes: Self::create_global_emotes(),
            premium_emotes: Self::create_premium_emotes(),
            player_unlocks: HashMap::new(),
        }
    }

    fn create_global_emotes() -> Vec<Emote> {
        vec![
            Emote {
                id: "gg".to_string(),
                name: "Good Game".to_string(),
                emoticon: "(GG)".to_string(),
                unlock_level: 1,
                is_premium: false,
            },
            Emote {
                id: "wp".to_string(),
                name: "Well Played".to_string(),
                emoticon: "(WP)".to_string(),
                unlock_level: 5,
                is_premium: false,
            },
            Emote {
                id: "ez".to_string(),
                name: "Easy".to_string(),
                emoticon: "(EZ)".to_string(),
                unlock_level: 10,
                is_premium: false,
            },
            Emote {
                id: "lol".to_string(),
                name: "Laugh".to_string(),
                emoticon: "(LOL)".to_string(),
                unlock_level: 15,
                is_premium: false,
            },
            Emote {
                id: "angry".to_string(),
                name: "Angry".to_string(),
                emoticon: "(>_<)".to_string(),
                unlock_level: 20,
                is_premium: false,
            },
            Emote {
                id: "sad".to_string(),
                name: "Sad".to_string(),
                emoticon: "('-' )".to_string(),
                unlock_level: 25,
                is_premium: false,
            },
            Emote {
                id: "hype".to_string(),
                name: "Hype".to_string(),
                emoticon: "(O_O)".to_string(),
                unlock_level: 30,
                is_premium: false,
            },
            Emote {
                id: "love".to_string(),
                name: "Love".to_string(),
                emoticon: "(<3)".to_string(),
                unlock_level: 35,
                is_premium: false,
            },
            Emote {
                id: "fire".to_string(),
                name: "Fire".to_string(),
                emoticon: "(^_^)".to_string(),
                unlock_level: 40,
                is_premium: false,
            },
            Emote {
                id: "think".to_string(),
                name: "Thinking".to_string(),
                emoticon: "(-_-)".to_string(),
                unlock_level: 45,
                is_premium: false,
            },
            Emote {
                id: "wave".to_string(),
                name: "Wave".to_string(),
                emoticon: "(^_^)/".to_string(),
                unlock_level: 50,
                is_premium: false,
            },
            Emote {
                id: "pray".to_string(),
                name: "Pray".to_string(),
                emoticon: "(*_*)".to_string(),
                unlock_level: 55,
                is_premium: false,
            },
            Emote {
                id: "cool".to_string(),
                name: "Cool".to_string(),
                emoticon: "(B-)".to_string(),
                unlock_level: 60,
                is_premium: false,
            },
            Emote {
                id: "shrug".to_string(),
                name: "Shrug".to_string(),
                emoticon: "(?_?)".to_string(),
                unlock_level: 65,
                is_premium: false,
            },
            Emote {
                id: "puke".to_string(),
                name: "Puke".to_string(),
                emoticon: "(x_x)".to_string(),
                unlock_level: 70,
                is_premium: false,
            },
            Emote {
                id: "sleep".to_string(),
                name: "Sleep".to_string(),
                emoticon: "(-.- )".to_string(),
                unlock_level: 75,
                is_premium: false,
            },
            Emote {
                id: "rich".to_string(),
                name: "Rich".to_string(),
                emoticon: "($_$)".to_string(),
                unlock_level: 80,
                is_premium: false,
            },
            Emote {
                id: "music".to_string(),
                name: "Music".to_string(),
                emoticon: "('<')".to_string(),
                unlock_level: 85,
                is_premium: false,
            },
            Emote {
                id: "cry".to_string(),
                name: "Cry".to_string(),
                emoticon: "(T_T)".to_string(),
                unlock_level: 90,
                is_premium: false,
            },
            Emote {
                id: "king".to_string(),
                name: "King".to_string(),
                emoticon: "(K)_".to_string(),
                unlock_level: 100,
                is_premium: false,
            },
        ]
    }

    fn create_premium_emotes() -> Vec<Emote> {
        vec![
            Emote {
                id: "cat".to_string(),
                name: "Cat".to_string(),
                emoticon: "(=^.^=)".to_string(),
                unlock_level: 0,
                is_premium: true,
            },
            Emote {
                id: "dog".to_string(),
                name: "Dog".to_string(),
                emoticon: "(V.V)".to_string(),
                unlock_level: 0,
                is_premium: true,
            },
            Emote {
                id: "alien".to_string(),
                name: "Alien".to_string(),
                emoticon: "(o.O)".to_string(),
                unlock_level: 0,
                is_premium: true,
            },
            Emote {
                id: "ninja".to_string(),
                name: "Ninja".to_string(),
                emoticon: "(>.<)>".to_string(),
                unlock_level: 0,
                is_premium: true,
            },
            Emote {
                id: "robot".to_string(),
                name: "Robot".to_string(),
                emoticon: "[o.o]".to_string(),
                unlock_level: 0,
                is_premium: true,
            },
        ]
    }

    pub fn get_unlocked_emotes(&self, player_id: &str, player_level: u32) -> Vec<&Emote> {
        let mut unlocked: Vec<&Emote> = Vec::new();

        for emote in &self.global_emotes {
            if emote.unlock_level <= player_level {
                unlocked.push(emote);
            }
        }

        let player_premium = self.player_unlocks.get(player_id);
        for emote in &self.premium_emotes {
            if player_premium
                .map(|p| p.get(&emote.id).copied().unwrap_or(false))
                .unwrap_or(false)
            {
                unlocked.push(emote);
            }
        }

        unlocked
    }

    pub fn unlock_premium_emote(&mut self, player_id: &str, emote_id: &str) -> bool {
        if !self.premium_emotes.iter().any(|e| e.id == emote_id) {
            return false;
        }

        self.player_unlocks
            .entry(player_id.to_string())
            .or_default()
            .insert(emote_id.to_string(), true);
        true
    }

    pub fn get_all_emotes(&self) -> Vec<&Emote> {
        let mut all: Vec<&Emote> = self.global_emotes.iter().collect();
        all.extend(self.premium_emotes.iter());
        all
    }
}

impl Default for EmoteManager {
    fn default() -> Self {
        Self::new()
    }
}

pub struct SpectatorManager {
    pub active_sessions: HashMap<String, SpectatorSession>,
    pub match_sessions: HashMap<String, Vec<String>>,
    pub replays: HashMap<String, Replay>,
    pub max_replays: usize,
}

impl SpectatorManager {
    pub fn new() -> Self {
        Self {
            active_sessions: HashMap::new(),
            match_sessions: HashMap::new(),
            replays: HashMap::new(),
            max_replays: 100,
        }
    }

    pub fn create_spectator_session(
        &mut self,
        session_id: String,
        match_id: String,
        delay_seconds: u32,
    ) -> &SpectatorSession {
        let session = SpectatorSession {
            session_id: session_id.clone(),
            match_id: match_id.clone(),
            delay_seconds,
            viewer_count: 0,
        };

        self.active_sessions.insert(session_id.clone(), session);

        self.match_sessions
            .entry(match_id.clone())
            .or_default()
            .push(session_id.clone());

        self.active_sessions.get(&session_id).unwrap()
    }

    pub fn join_spectator_session(&mut self, session_id: &str) -> bool {
        if let Some(session) = self.active_sessions.get_mut(session_id) {
            session.viewer_count += 1;
            return true;
        }
        false
    }

    pub fn leave_spectator_session(&mut self, session_id: &str) -> bool {
        if let Some(session) = self.active_sessions.get_mut(session_id) {
            session.viewer_count = session.viewer_count.saturating_sub(1);
            return true;
        }
        false
    }

    pub fn close_spectator_session(&mut self, session_id: &str) -> Option<SpectatorSession> {
        let session = self.active_sessions.remove(session_id)?;

        if let Some(viewers) = self.match_sessions.get_mut(&session.match_id) {
            viewers.retain(|s| s != session_id);
        }

        Some(session)
    }

    pub fn start_replay(&mut self, match_id: String) -> &mut Replay {
        if !self.replays.contains_key(&match_id) {
            self.replays
                .insert(match_id.clone(), Replay::new(match_id.clone(), 10000));
        }

        if self.replays.len() > self.max_replays {
            if let Some(oldest) = self.replays.keys().next().cloned() {
                self.replays.remove(&oldest);
            }
        }

        self.replays.get_mut(&match_id).unwrap()
    }

    pub fn add_replay_frame(&mut self, match_id: &str, tick: u32, game_state: String) {
        if let Some(replay) = self.replays.get_mut(match_id) {
            replay.add_frame(tick, game_state);
        }
    }

    pub fn get_replay(&self, match_id: &str) -> Option<&Replay> {
        self.replays.get(match_id)
    }

    pub fn get_match_viewers(&self, match_id: &str) -> u32 {
        self.match_sessions
            .get(match_id)
            .map(|sessions| {
                sessions
                    .iter()
                    .filter_map(|s| self.active_sessions.get(s))
                    .map(|s| s.viewer_count)
                    .sum()
            })
            .unwrap_or(0)
    }

    pub fn generate_share_link(&self, session_id: &str) -> Option<String> {
        if self.active_sessions.contains_key(session_id) {
            Some(format!("/spectate/{}", session_id))
        } else {
            None
        }
    }
}

impl Default for SpectatorManager {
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
    fn test_replay_creation() {
        let replay = Replay::new("match1".to_string(), 100);
        assert_eq!(replay.match_id, "match1");
        assert!(replay.frames.is_empty());
    }

    #[test]
    fn test_replay_add_frame() {
        let mut replay = Replay::new("match1".to_string(), 10);
        replay.add_frame(1, "{}".to_string());
        assert_eq!(replay.frames.len(), 1);
    }

    #[test]
    fn test_replay_max_frames() {
        let mut replay = Replay::new("match1".to_string(), 3);
        for i in 0..10 {
            replay.add_frame(i, format!("{{\"tick\":{}}}", i));
        }
        assert_eq!(replay.frames.len(), 3);
    }

    #[test]
    fn test_emote_manager_new() {
        let manager = EmoteManager::new();
        assert_eq!(manager.global_emotes.len(), 20);
        assert_eq!(manager.premium_emotes.len(), 5);
    }

    #[test]
    fn test_get_unlocked_emotes() {
        let manager = EmoteManager::new();
        let emotes = manager.get_unlocked_emotes("player1", 5);
        assert!(emotes.len() >= 2);
        assert!(emotes.iter().all(|e| e.unlock_level <= 5 || e.is_premium));
    }

    #[test]
    fn test_unlock_premium_emote() {
        let mut manager = EmoteManager::new();
        let result = manager.unlock_premium_emote("player1", "cat");
        assert!(result);
        assert!(manager
            .player_unlocks
            .get("player1")
            .unwrap()
            .get("cat")
            .unwrap());
    }

    #[test]
    fn test_unlock_invalid_emote() {
        let mut manager = EmoteManager::new();
        let result = manager.unlock_premium_emote("player1", "invalid");
        assert!(!result);
    }

    #[test]
    fn test_spectator_manager_creation() {
        let manager = SpectatorManager::new();
        assert!(manager.active_sessions.is_empty());
    }

    #[test]
    fn test_create_spectator_session() {
        let mut manager = SpectatorManager::new();
        manager.create_spectator_session("s1".to_string(), "m1".to_string(), 10);
        assert!(manager.active_sessions.contains_key("s1"));
        assert!(manager.match_sessions.contains_key("m1"));
    }

    #[test]
    fn test_join_spectator_session() {
        let mut manager = SpectatorManager::new();
        manager.create_spectator_session("s1".to_string(), "m1".to_string(), 10);
        manager.join_spectator_session("s1");
        assert_eq!(manager.active_sessions.get("s1").unwrap().viewer_count, 1);
    }

    #[test]
    fn test_close_spectator_session() {
        let mut manager = SpectatorManager::new();
        manager.create_spectator_session("s1".to_string(), "m1".to_string(), 10);
        manager.close_spectator_session("s1");
        assert!(!manager.active_sessions.contains_key("s1"));
    }

    #[test]
    fn test_generate_share_link() {
        let mut manager = SpectatorManager::new();
        manager.create_spectator_session("s1".to_string(), "m1".to_string(), 10);
        let link = manager.generate_share_link("s1");
        assert_eq!(link, Some("/spectate/s1".to_string()));
    }

    #[test]
    fn test_replay_get_recent_frames() {
        let mut replay = Replay::new("match1".to_string(), 100);
        for i in 0..20 {
            replay.add_frame(i, format!("{{\"tick\":{}}}", i));
        }
        let recent = replay.get_recent_frames(5);
        assert_eq!(recent.len(), 5);
    }
}

