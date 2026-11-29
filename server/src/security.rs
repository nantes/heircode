use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

const MAX_MESSAGE_SIZE: usize = 64 * 1024;
const MAX_CONNECTIONS_PER_IP: usize = 10;
const MAX_QUEUE_SIZE: usize = 100;
const HEARTBEAT_INTERVAL_SECS: u64 = 30;
const RATE_LIMIT_WINDOW_SECS: u64 = 60;
const MAX_MESSAGES_PER_MINUTE: usize = 120;

#[allow(dead_code)]
const GRID_SIZE: i32 = 12;
#[allow(dead_code)]
const MAX_AP: i32 = 4;
const MAX_MOVE_DISTANCE: i32 = 3;
#[allow(dead_code)]
const MAX_HP: i32 = 100;
const MIN_ATTACK_DAMAGE: i32 = 10;
const MAX_ATTACK_DAMAGE: i32 = 100;
#[allow(dead_code)]
const ACTION_TIMEOUT_MS: u64 = 5000;

#[derive(Debug, Clone)]
pub struct ConnectionLimits {
    pub max_message_size: usize,
    pub max_connections_per_ip: usize,
    pub max_queue_size: usize,
    pub heartbeat_interval_secs: u64,
}

impl Default for ConnectionLimits {
    fn default() -> Self {
        Self {
            max_message_size: MAX_MESSAGE_SIZE,
            max_connections_per_ip: MAX_CONNECTIONS_PER_IP,
            max_queue_size: MAX_QUEUE_SIZE,
            heartbeat_interval_secs: HEARTBEAT_INTERVAL_SECS,
        }
    }
}

#[derive(Debug, Clone)]
pub struct IpTracker {
    pub connection_count: usize,
    pub messages_sent: usize,
    pub last_message_time: Instant,
    pub rate_limited_until: Option<Instant>,
    pub banned_until: Option<Instant>,
}

impl IpTracker {
    pub fn new() -> Self {
        Self {
            connection_count: 1,
            messages_sent: 1,
            last_message_time: Instant::now(),
            rate_limited_until: None,
            banned_until: None,
        }
    }
}

impl IpTracker {
    pub fn is_rate_limited(&self) -> bool {
        self.rate_limited_until
            .map(|t| Instant::now() < t)
            .unwrap_or(false)
    }

    pub fn is_banned(&self) -> bool {
        self.banned_until
            .map(|t| Instant::now() < t)
            .unwrap_or(false)
    }
}

impl Default for IpTracker {
    fn default() -> Self {
        Self::new()
    }
}

pub struct RateLimiter {
    pub ips: HashMap<String, IpTracker>,
    pub limits: ConnectionLimits,
}

impl RateLimiter {
    pub fn new() -> Self {
        Self {
            ips: HashMap::new(),
            limits: ConnectionLimits::default(),
        }
    }

    pub fn with_limits(limits: ConnectionLimits) -> Self {
        Self {
            ips: HashMap::new(),
            limits,
        }
    }

    pub fn track_connection(&mut self, ip: &str) -> Result<(), SecurityError> {
        let should_insert = !self.ips.contains_key(ip);

        if should_insert {
            let tracker = IpTracker::new();
            if tracker.is_banned() {
                return Err(SecurityError::IpBanned);
            }
            if tracker.connection_count >= self.limits.max_connections_per_ip {
                return Err(SecurityError::TooManyConnections);
            }
            self.ips.insert(ip.to_string(), tracker);
        } else if let Some(tracker) = self.ips.get_mut(ip) {
            if tracker.is_banned() {
                return Err(SecurityError::IpBanned);
            }
            if tracker.connection_count >= self.limits.max_connections_per_ip {
                return Err(SecurityError::TooManyConnections);
            }
            tracker.connection_count += 1;
        }
        Ok(())
    }

    pub fn remove_connection(&mut self, ip: &str) {
        if let Some(tracker) = self.ips.get_mut(ip) {
            tracker.connection_count = tracker.connection_count.saturating_sub(1);
            if tracker.connection_count == 0 {
                self.ips.remove(ip);
            }
        }
    }

    pub fn check_rate_limit(&mut self, ip: &str) -> Result<(), SecurityError> {
        let tracker = self.ips.entry(ip.to_string()).or_default();

        if tracker.is_banned() {
            return Err(SecurityError::IpBanned);
        }

        if tracker.is_rate_limited() {
            return Err(SecurityError::RateLimited);
        }

        let now = Instant::now();
        let elapsed = now.duration_since(tracker.last_message_time);

        if elapsed > Duration::from_secs(RATE_LIMIT_WINDOW_SECS) {
            tracker.messages_sent = 0;
        }

        if tracker.messages_sent >= MAX_MESSAGES_PER_MINUTE {
            tracker.rate_limited_until = Some(now + Duration::from_secs(60));
            return Err(SecurityError::RateLimited);
        }

        tracker.messages_sent += 1;
        tracker.last_message_time = now;
        Ok(())
    }

    pub fn validate_message_size(&self, size: usize) -> Result<(), SecurityError> {
        if size > self.limits.max_message_size {
            return Err(SecurityError::MessageTooLarge);
        }
        Ok(())
    }

    pub fn ban_ip(&mut self, ip: &str, duration_secs: u64) {
        let tracker = self.ips.entry(ip.to_string()).or_default();
        tracker.banned_until = Some(Instant::now() + Duration::from_secs(duration_secs));
    }

    pub fn unban_ip(&mut self, ip: &str) {
        if let Some(tracker) = self.ips.get_mut(ip) {
            tracker.banned_until = None;
        }
    }

    pub fn cleanup_stale(&mut self) {
        let now = Instant::now();
        self.ips.retain(|_, tracker| {
            tracker.connection_count > 0
                || now.duration_since(tracker.last_message_time)
                    < Duration::from_secs(RATE_LIMIT_WINDOW_SECS * 10)
        });
    }
}

impl Default for RateLimiter {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum SecurityError {
    RateLimited,
    TooManyConnections,
    MessageTooLarge,
    IpBanned,
    InvalidInput,
}

impl SecurityError {
    pub fn to_http_status(&self) -> u16 {
        match self {
            SecurityError::RateLimited => 429,
            SecurityError::TooManyConnections => 503,
            SecurityError::MessageTooLarge => 413,
            SecurityError::IpBanned => 403,
            SecurityError::InvalidInput => 400,
        }
    }

    pub fn to_client_message(&self) -> &'static str {
        match self {
            SecurityError::RateLimited => "Too many requests. Please wait.",
            SecurityError::TooManyConnections => "Server busy. Try again later.",
            SecurityError::MessageTooLarge => "Message too large.",
            SecurityError::IpBanned => "Access denied.",
            SecurityError::InvalidInput => "Invalid request.",
        }
    }
}

pub struct InputValidator;

impl InputValidator {
    pub fn sanitize_string(input: &str, max_len: usize) -> String {
        input
            .chars()
            .take(max_len)
            .filter(|c| !matches!(c, '<' | '>' | '"' | '\'' | '&' | '\0'))
            .collect()
    }

    pub fn validate_player_id(id: &str) -> Result<(), SecurityError> {
        if id.is_empty() || id.len() > 64 {
            return Err(SecurityError::InvalidInput);
        }
        if !id
            .chars()
            .all(|c| c.is_alphanumeric() || c == '_' || c == '-')
        {
            return Err(SecurityError::InvalidInput);
        }
        Ok(())
    }

    pub fn validate_position(x: i32, y: i32, grid_size: i32) -> Result<(), SecurityError> {
        if x < 0 || x >= grid_size || y < 0 || y >= grid_size {
            return Err(SecurityError::InvalidInput);
        }
        Ok(())
    }

    pub fn validate_entity_id(id: &str) -> Result<(), SecurityError> {
        if id.is_empty() || id.len() > 128 {
            return Err(SecurityError::InvalidInput);
        }
        Ok(())
    }
}

pub struct MessageQueue<T> {
    queue: Vec<T>,
    max_size: usize,
}

impl<T> MessageQueue<T> {
    pub fn new(max_size: usize) -> Self {
        Self {
            queue: Vec::with_capacity(max_size),
            max_size,
        }
    }

    pub fn push(&mut self, item: T) -> bool {
        if self.queue.len() >= self.max_size {
            return false;
        }
        self.queue.push(item);
        true
    }

    pub fn pop(&mut self) -> Option<T> {
        if self.queue.is_empty() {
            None
        } else {
            Some(self.queue.remove(0))
        }
    }

    pub fn len(&self) -> usize {
        self.queue.len()
    }

    pub fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }

    pub fn clear(&mut self) {
        self.queue.clear();
    }
}

pub struct ErrorHandler;

impl ErrorHandler {
    pub fn log_error(error: &str, context: &str) {
        tracing::error!("[{}] {}", context, error);
    }

    pub fn get_client_error(error: &str) -> String {
        match error {
            s if s.contains("database") => "Database error. Please try again.".to_string(),
            s if s.contains("timeout") => "Request timed out. Please try again.".to_string(),
            s if s.contains("not found") => "Resource not found.".to_string(),
            s if s.contains("unauthorized") => "Unauthorized access.".to_string(),
            _ => "An error occurred. Please try again.".to_string(),
        }
    }

    pub fn sanitize_error_for_client(error: &str) -> String {
        let sanitized = error
            .chars()
            .filter(|c| !matches!(c, '<' | '>' | '&' | '"' | '\''))
            .collect::<String>();

        if sanitized.len() > 200 {
            sanitized[..200].to_string()
        } else {
            sanitized
        }
    }
}

#[derive(Debug, Clone)]
pub struct EntitySnapshot {
    pub id: String,
    pub x: i32,
    pub y: i32,
    pub hp: i32,
    pub ap: i32,
}

#[derive(Debug, Clone)]
pub struct AntiCheatValidator {
    pub entity_snapshots: HashMap<String, VecDeque<EntitySnapshot>>,
    pub suspicious_players: HashMap<String, SuspiciousActivity>,
    pub max_snapshots: usize,
}

#[derive(Debug, Clone)]
pub struct SuspiciousActivity {
    pub speed_hacks: u32,
    pub teleportation: u32,
    pub damage_cheat: u32,
    pub ap_cheat: u32,
    pub last_action_time: Instant,
}

impl AntiCheatValidator {
    pub fn new() -> Self {
        Self {
            entity_snapshots: HashMap::new(),
            suspicious_players: HashMap::new(),
            max_snapshots: 100,
        }
    }

    pub fn record_snapshot(&mut self, entity_id: &str, x: i32, y: i32, hp: i32, ap: i32) {
        let snapshot = EntitySnapshot {
            id: entity_id.to_string(),
            x,
            y,
            hp,
            ap,
        };

        let snapshots = self
            .entity_snapshots
            .entry(entity_id.to_string())
            .or_default();

        if snapshots.len() >= self.max_snapshots {
            snapshots.pop_front();
        }
        snapshots.push_back(snapshot);
    }

    pub fn validate_position_change(
        &mut self,
        entity_id: &str,
        from_x: i32,
        from_y: i32,
        to_x: i32,
        to_y: i32,
    ) -> Result<(), AntiCheatError> {
        let dx = (to_x - from_x).abs();
        let dy = (to_y - from_y).abs();
        let distance = dx + dy;

        if distance > MAX_MOVE_DISTANCE {
            let activity = self
                .suspicious_players
                .entry(entity_id.to_string())
                .or_insert_with(|| SuspiciousActivity {
                    speed_hacks: 0,
                    teleportation: 0,
                    damage_cheat: 0,
                    ap_cheat: 0,
                    last_action_time: Instant::now(),
                });
            activity.speed_hacks += 1;

            if activity.speed_hacks > 3 {
                return Err(AntiCheatError::SpeedHackDetected);
            }
        }

        if distance > 10 && (from_x != 0 || from_y != 0) {
            let activity = self
                .suspicious_players
                .entry(entity_id.to_string())
                .or_insert_with(|| SuspiciousActivity {
                    speed_hacks: 0,
                    teleportation: 0,
                    damage_cheat: 0,
                    ap_cheat: 0,
                    last_action_time: Instant::now(),
                });
            activity.teleportation += 1;

            if activity.teleportation > 2 {
                return Err(AntiCheatError::TeleportDetected);
            }
        }

        Ok(())
    }

    pub fn validate_damage(&self, damage: i32) -> Result<(), AntiCheatError> {
        if !(MIN_ATTACK_DAMAGE..=MAX_ATTACK_DAMAGE).contains(&damage) {
            return Err(AntiCheatError::InvalidDamage);
        }
        Ok(())
    }

    pub fn validate_ap_usage(
        &self,
        entity_id: &str,
        current_ap: i32,
        cost: i32,
    ) -> Result<(), AntiCheatError> {
        if current_ap < cost {
            let activity = self.suspicious_players.get(entity_id);
            if let Some(a) = activity {
                if a.ap_cheat > 3 {
                    return Err(AntiCheatError::ApCheatDetected);
                }
            }
            return Err(AntiCheatError::InsufficientAp);
        }
        Ok(())
    }

    pub fn validate_hp(&self, hp: i32) -> Result<(), AntiCheatError> {
        if !(0..=MAX_HP).contains(&hp) {
            return Err(AntiCheatError::InvalidHp);
        }
        Ok(())
    }

    pub fn get_player_flags(&self, entity_id: &str) -> Option<&SuspiciousActivity> {
        self.suspicious_players.get(entity_id)
    }

    pub fn is_flagged(&self, entity_id: &str) -> bool {
        self.suspicious_players
            .get(entity_id)
            .map(|a| {
                a.speed_hacks > 5 || a.teleportation > 3 || a.damage_cheat > 3 || a.ap_cheat > 5
            })
            .unwrap_or(false)
    }
}

impl Default for AntiCheatValidator {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AntiCheatError {
    SpeedHackDetected,
    TeleportDetected,
    InvalidDamage,
    InsufficientAp,
    InvalidHp,
    ApCheatDetected,
    ReplayTampered,
}

impl AntiCheatError {
    pub fn to_message(&self) -> &'static str {
        match self {
            AntiCheatError::SpeedHackDetected => "Movement too fast detected.",
            AntiCheatError::TeleportDetected => "Teleportation detected.",
            AntiCheatError::InvalidDamage => "Invalid damage value.",
            AntiCheatError::InsufficientAp => "Insufficient action points.",
            AntiCheatError::InvalidHp => "Invalid health value.",
            AntiCheatError::ApCheatDetected => "AP cheat detected.",
            AntiCheatError::ReplayTampered => "Replay integrity violation detected.",
        }
    }
}

#[derive(Debug, Clone)]
pub struct ReplayFrameWithHash {
    pub tick: u32,
    pub game_state: String,
    pub timestamp: u64,
    pub hash: u64,
}

#[derive(Debug, Clone)]
pub struct ReplayValidator {
    pub validated_replays: HashMap<String, Vec<ReplayFrameWithHash>>,
    pub max_frames: usize,
}

impl ReplayValidator {
    pub fn new() -> Self {
        Self {
            validated_replays: HashMap::new(),
            max_frames: 10000,
        }
    }

    fn compute_hash(tick: u32, game_state: &str, prev_hash: u64) -> u64 {
        use std::collections::hash_map::DefaultHasher;
        use std::hash::{Hash, Hasher};
        let mut hasher = DefaultHasher::new();
        tick.hash(&mut hasher);
        game_state.hash(&mut hasher);
        prev_hash.hash(&mut hasher);
        hasher.finish()
    }

    pub fn start_replay(&mut self, match_id: &str) {
        if !self.validated_replays.contains_key(match_id) {
            self.validated_replays
                .insert(match_id.to_string(), Vec::with_capacity(self.max_frames));
        }
    }

    pub fn add_frame(&mut self, match_id: &str, tick: u32, game_state: String, timestamp: u64) {
        let frames = self
            .validated_replays
            .entry(match_id.to_string())
            .or_default();

        let prev_hash = frames.last().map(|f| f.hash).unwrap_or(0);
        let hash = Self::compute_hash(tick, &game_state, prev_hash);

        frames.push(ReplayFrameWithHash {
            tick,
            game_state,
            timestamp,
            hash,
        });

        if frames.len() > self.max_frames {
            frames.remove(0);
        }
    }

    pub fn validate_replay(&self, match_id: &str) -> Result<(), AntiCheatError> {
        let frames = match self.validated_replays.get(match_id) {
            Some(f) => f,
            None => return Ok(()),
        };

        for i in 1..frames.len() {
            let prev = &frames[i - 1];
            let curr = &frames[i];

            let expected_hash = Self::compute_hash(curr.tick, &curr.game_state, prev.hash);

            if curr.hash != expected_hash {
                return Err(AntiCheatError::ReplayTampered);
            }
        }

        Ok(())
    }

    pub fn validate_frame(&self, match_id: &str, frame_index: usize) -> Result<(), AntiCheatError> {
        let frames = match self.validated_replays.get(match_id) {
            Some(f) => f,
            None => return Err(AntiCheatError::ReplayTampered),
        };

        if frame_index >= frames.len() {
            return Err(AntiCheatError::ReplayTampered);
        }

        if frame_index > 0 {
            let prev = &frames[frame_index - 1];
            let curr = &frames[frame_index];

            let expected_hash = Self::compute_hash(curr.tick, &curr.game_state, prev.hash);

            if curr.hash != expected_hash {
                return Err(AntiCheatError::ReplayTampered);
            }
        }

        Ok(())
    }

    pub fn get_replay_hash_chain(&self, match_id: &str) -> Option<Vec<u64>> {
        self.validated_replays
            .get(match_id)
            .map(|frames| frames.iter().map(|f| f.hash).collect())
    }

    pub fn clear_replay(&mut self, match_id: &str) {
        self.validated_replays.remove(match_id);
    }
}

impl Default for ReplayValidator {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone)]
pub struct SessionData {
    pub player_id: String,
    pub created_at: Instant,
    pub last_activity: Instant,
    pub match_id: Option<String>,
    pub is_spectating: bool,
}

impl SessionData {
    pub fn new(player_id: String) -> Self {
        let now = Instant::now();
        Self {
            player_id,
            created_at: now,
            last_activity: now,
            match_id: None,
            is_spectating: false,
        }
    }

    pub fn touch(&mut self) {
        self.last_activity = Instant::now();
    }

    pub fn set_match(&mut self, match_id: String) {
        self.match_id = Some(match_id);
        self.touch();
    }

    pub fn set_spectating(&mut self, spectating: bool) {
        self.is_spectating = spectating;
        self.touch();
    }

    pub fn is_idle(&self, timeout_secs: u64) -> bool {
        self.last_activity.elapsed() > Duration::from_secs(timeout_secs)
    }
}

pub struct SessionManager {
    pub sessions: HashMap<String, SessionData>,
    pub max_sessions: usize,
    pub session_timeout_secs: u64,
}

impl SessionManager {
    pub fn new() -> Self {
        Self {
            sessions: HashMap::new(),
            max_sessions: 10000,
            session_timeout_secs: 3600,
        }
    }

    pub fn create_session(&mut self, token: String, player_id: String) {
        if self.sessions.len() >= self.max_sessions {
            self.cleanup_idle();
        }

        if self.sessions.len() >= self.max_sessions {
            if let Some(oldest) = self.sessions.keys().next().cloned() {
                self.sessions.remove(&oldest);
            }
        }

        self.sessions.insert(token, SessionData::new(player_id));
    }

    pub fn get_session(&self, token: &str) -> Option<&SessionData> {
        self.sessions.get(token)
    }

    pub fn get_session_mut(&mut self, token: &str) -> Option<&mut SessionData> {
        self.sessions.get_mut(token)
    }

    pub fn update_activity(&mut self, token: &str) -> bool {
        if let Some(session) = self.sessions.get_mut(token) {
            session.touch();
            true
        } else {
            false
        }
    }

    pub fn end_session(&mut self, token: &str) -> Option<SessionData> {
        self.sessions.remove(token)
    }

    pub fn cleanup_idle(&mut self) {
        self.sessions
            .retain(|_, session| !session.is_idle(self.session_timeout_secs));
    }

    pub fn cleanup_player_sessions(&mut self, player_id: &str) {
        self.sessions
            .retain(|_, session| session.player_id != player_id);
    }

    pub fn session_count(&self) -> usize {
        self.sessions.len()
    }

    pub fn player_session_count(&self, player_id: &str) -> usize {
        self.sessions
            .values()
            .filter(|s| s.player_id == player_id)
            .count()
    }

    pub fn set_timeout(&mut self, seconds: u64) {
        self.session_timeout_secs = seconds;
    }

    pub fn cleanup_expired_matches(&mut self) {
        self.sessions.retain(|_, session| {
            if let Some(match_id) = &session.match_id {
                !match_id.is_empty()
            } else {
                true
            }
        });
    }
}

impl Default for SessionManager {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_rate_limiter_new_connection() {
        let mut limiter = RateLimiter::new();
        assert!(limiter.track_connection("127.0.0.1").is_ok());
        assert_eq!(limiter.ips.get("127.0.0.1").unwrap().connection_count, 1);
    }

    #[test]
    fn test_rate_limiter_max_connections() {
        let mut limiter = RateLimiter::with_limits(ConnectionLimits {
            max_connections_per_ip: 2,
            ..Default::default()
        });
        assert!(limiter.track_connection("127.0.0.1").is_ok());
        assert!(limiter.track_connection("127.0.0.1").is_ok());
        assert!(matches!(
            limiter.track_connection("127.0.0.1"),
            Err(SecurityError::TooManyConnections)
        ));
    }

    #[test]
    fn test_rate_limiter_remove_connection() {
        let mut limiter = RateLimiter::new();
        limiter.track_connection("127.0.0.1").unwrap();
        limiter.track_connection("127.0.0.1").unwrap();
        limiter.remove_connection("127.0.0.1");
        assert_eq!(limiter.ips.get("127.0.0.1").unwrap().connection_count, 1);
    }

    #[test]
    fn test_message_size_validation() {
        let limiter = RateLimiter::with_limits(ConnectionLimits {
            max_message_size: 100,
            ..Default::default()
        });
        assert!(limiter.validate_message_size(50).is_ok());
        assert!(matches!(
            limiter.validate_message_size(200),
            Err(SecurityError::MessageTooLarge)
        ));
    }

    #[test]
    fn test_ip_ban() {
        let mut limiter = RateLimiter::new();
        limiter.ban_ip("192.168.1.1", 3600);
        assert!(limiter.track_connection("192.168.1.1").is_err());
        limiter.unban_ip("192.168.1.1");
        assert!(limiter.track_connection("192.168.1.1").is_ok());
    }

    #[test]
    fn test_input_validator_sanitize() {
        let input = "Hello <script>alert('xss')</script>";
        let sanitized = InputValidator::sanitize_string(input, 100);
        assert!(!sanitized.contains("<script>"));
        assert!(!sanitized.contains("<"));
        assert!(!sanitized.contains(">"));
    }

    #[test]
    fn test_input_validator_player_id() {
        assert!(InputValidator::validate_player_id("player123").is_ok());
        assert!(InputValidator::validate_player_id("").is_err());
        assert!(InputValidator::validate_player_id("a".repeat(100).as_str()).is_err());
        assert!(InputValidator::validate_player_id("player@123").is_err());
    }

    #[test]
    fn test_input_validator_position() {
        let grid_size = 12;
        assert!(InputValidator::validate_position(0, 0, grid_size).is_ok());
        assert!(InputValidator::validate_position(11, 11, grid_size).is_ok());
        assert!(InputValidator::validate_position(-1, 0, grid_size).is_err());
        assert!(InputValidator::validate_position(12, 0, grid_size).is_err());
    }

    #[test]
    fn test_message_queue() {
        let mut queue: MessageQueue<i32> = MessageQueue::new(3);
        assert!(queue.push(1));
        assert!(queue.push(2));
        assert!(queue.push(3));
        assert!(!queue.push(4));
        assert_eq!(queue.pop(), Some(1));
        assert_eq!(queue.pop(), Some(2));
    }

    #[test]
    fn test_error_handler_sanitize() {
        let error = "Error: <script>bad</script> & 'quotes'";
        let sanitized = ErrorHandler::sanitize_error_for_client(error);
        assert!(!sanitized.contains("<script>"));
        assert!(!sanitized.contains("'quotes'"));
    }

    #[test]
    fn test_security_error_messages() {
        assert_eq!(
            SecurityError::RateLimited.to_client_message(),
            "Too many requests. Please wait."
        );
        assert_eq!(
            SecurityError::TooManyConnections.to_client_message(),
            "Server busy. Try again later."
        );
    }

    #[test]
    fn test_rate_limit_ban() {
        let mut limiter = RateLimiter::new();
        limiter.track_connection("10.0.0.1").unwrap();
        limiter.ban_ip("10.0.0.1", 60);
        let tracker = limiter.ips.get("10.0.0.1").unwrap();
        assert!(tracker.is_banned());
    }

    #[test]
    fn test_anticheat_validator_new() {
        let validator = AntiCheatValidator::new();
        assert!(validator.entity_snapshots.is_empty());
    }

    #[test]
    fn test_anticheat_record_snapshot() {
        let mut validator = AntiCheatValidator::new();
        validator.record_snapshot("player1", 5, 5, 100, 4);
        assert!(validator.entity_snapshots.contains_key("player1"));
        assert_eq!(validator.entity_snapshots.get("player1").unwrap().len(), 1);
    }

    #[test]
    fn test_anticheat_validate_position_normal() {
        let mut validator = AntiCheatValidator::new();
        assert!(validator
            .validate_position_change("player1", 5, 5, 6, 5)
            .is_ok());
    }

    #[test]
    fn test_anticheat_validate_position_speedhack() {
        let mut validator = AntiCheatValidator::new();
        for _ in 0..4 {
            let result = validator.validate_position_change("player1", 5, 5, 10, 10);
            assert!(result.is_ok() || matches!(result, Err(AntiCheatError::SpeedHackDetected)));
        }
        let result = validator.validate_position_change("player1", 5, 5, 10, 10);
        assert!(matches!(result, Err(AntiCheatError::SpeedHackDetected)));
    }

    #[test]
    fn test_anticheat_validate_damage() {
        let validator = AntiCheatValidator::new();
        assert!(validator.validate_damage(25).is_ok());
        assert!(validator.validate_damage(5).is_err());
        assert!(validator.validate_damage(150).is_err());
    }

    #[test]
    fn test_anticheat_validate_ap() {
        let validator = AntiCheatValidator::new();
        assert!(validator.validate_ap_usage("player1", 4, 2).is_ok());
        assert!(validator.validate_ap_usage("player1", 1, 2).is_err());
    }

    #[test]
    fn test_anticheat_validate_hp() {
        let validator = AntiCheatValidator::new();
        assert!(validator.validate_hp(100).is_ok());
        assert!(validator.validate_hp(0).is_ok());
        assert!(validator.validate_hp(-1).is_err());
        assert!(validator.validate_hp(150).is_err());
    }

    #[test]
    fn test_anticheat_is_flagged() {
        let mut validator = AntiCheatValidator::new();
        assert!(!validator.is_flagged("player1"));

        for _ in 0..6 {
            let _ = validator.validate_position_change("player1", 5, 5, 15, 15);
        }
        assert!(validator.is_flagged("player1"));
    }

    #[test]
    fn test_replay_validator_new() {
        let validator = ReplayValidator::new();
        assert!(validator.validated_replays.is_empty());
    }

    #[test]
    fn test_replay_validator_start_replay() {
        let mut validator = ReplayValidator::new();
        validator.start_replay("match1");
        assert!(validator.validated_replays.contains_key("match1"));
    }

    #[test]
    fn test_replay_validator_add_frame() {
        let mut validator = ReplayValidator::new();
        validator.start_replay("match1");
        validator.add_frame("match1", 1, r#"{"hp":100}"#.to_string(), 1000);
        assert_eq!(validator.validated_replays.get("match1").unwrap().len(), 1);
    }

    #[test]
    fn test_replay_validator_hash_chain() {
        let mut validator = ReplayValidator::new();
        validator.start_replay("match1");
        validator.add_frame("match1", 1, r#"{"tick":1}"#.to_string(), 1000);
        validator.add_frame("match1", 2, r#"{"tick":2}"#.to_string(), 1001);

        let chain = validator.get_replay_hash_chain("match1").unwrap();
        assert_eq!(chain.len(), 2);
        assert_ne!(chain[0], chain[1]);
    }

    #[test]
    fn test_replay_validator_validate_ok() {
        let mut validator = ReplayValidator::new();
        validator.start_replay("match1");
        validator.add_frame("match1", 1, r#"{"hp":100}"#.to_string(), 1000);
        validator.add_frame("match1", 2, r#"{"hp":90}"#.to_string(), 1001);

        assert!(validator.validate_replay("match1").is_ok());
    }

    #[test]
    fn test_replay_validator_validate_nonexistent() {
        let validator = ReplayValidator::new();
        assert!(validator.validate_replay("nonexistent").is_ok());
    }

    #[test]
    fn test_replay_validator_clear_replay() {
        let mut validator = ReplayValidator::new();
        validator.start_replay("match1");
        validator.add_frame("match1", 1, r#"{"hp":100}"#.to_string(), 1000);

        validator.clear_replay("match1");
        assert!(validator.validated_replays.get("match1").is_none());
    }

    #[test]
    fn test_session_manager_new() {
        let manager = SessionManager::new();
        assert!(manager.sessions.is_empty());
    }

    #[test]
    fn test_session_manager_create() {
        let mut manager = SessionManager::new();
        manager.create_session("token1".to_string(), "player1".to_string());
        assert_eq!(manager.session_count(), 1);
        assert!(manager.get_session("token1").is_some());
    }

    #[test]
    fn test_session_manager_update_activity() {
        let mut manager = SessionManager::new();
        manager.create_session("token1".to_string(), "player1".to_string());
        assert!(manager.update_activity("token1"));
        assert!(!manager.update_activity("invalid"));
    }

    #[test]
    fn test_session_manager_end_session() {
        let mut manager = SessionManager::new();
        manager.create_session("token1".to_string(), "player1".to_string());
        let session = manager.end_session("token1");
        assert!(session.is_some());
        assert!(manager.get_session("token1").is_none());
    }

    #[test]
    fn test_session_manager_set_match() {
        let mut manager = SessionManager::new();
        manager.create_session("token1".to_string(), "player1".to_string());
        if let Some(session) = manager.get_session_mut("token1") {
            session.set_match("match1".to_string());
        }
        assert_eq!(
            manager.get_session("token1").unwrap().match_id,
            Some("match1".to_string())
        );
    }

    #[test]
    fn test_session_manager_player_session_count() {
        let mut manager = SessionManager::new();
        manager.create_session("token1".to_string(), "player1".to_string());
        manager.create_session("token2".to_string(), "player1".to_string());
        manager.create_session("token3".to_string(), "player2".to_string());
        assert_eq!(manager.player_session_count("player1"), 2);
        assert_eq!(manager.player_session_count("player2"), 1);
    }

    #[test]
    fn test_session_manager_cleanup_player() {
        let mut manager = SessionManager::new();
        manager.create_session("token1".to_string(), "player1".to_string());
        manager.create_session("token2".to_string(), "player2".to_string());

        manager.cleanup_player_sessions("player1");
        assert_eq!(manager.session_count(), 1);
        assert!(manager.get_session("token2").is_some());
    }

    #[test]
    fn test_session_data_touch() {
        let mut session = SessionData::new("player1".to_string());
        let original = session.last_activity;
        session.touch();
        assert!(session.last_activity >= original);
    }
}

