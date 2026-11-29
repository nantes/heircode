use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OnlineStatus {
    Online,
    InMatch,
    InLobby,
    Offline,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayerProfile {
    pub id: String,
    pub username: String,
    pub status: OnlineStatus,
    pub level: u32,
    pub clan_id: Option<String>,
}

impl PlayerProfile {
    pub fn new(id: String, username: String) -> Self {
        Self {
            id,
            username,
            status: OnlineStatus::Offline,
            level: 1,
            clan_id: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FriendRequest {
    pub from_player: String,
    pub to_player: String,
    pub timestamp: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SocialManager {
    pub players: HashMap<String, PlayerProfile>,
    pub friendships: HashMap<String, HashSet<String>>,
    pub pending_requests: Vec<FriendRequest>,
    pub clans: HashMap<String, Clan>,
    pub player_clans: HashMap<String, String>,
}

impl SocialManager {
    pub fn new() -> Self {
        Self {
            players: HashMap::new(),
            friendships: HashMap::new(),
            pending_requests: Vec::new(),
            clans: HashMap::new(),
            player_clans: HashMap::new(),
        }
    }

    pub fn register_player(&mut self, id: String, username: String) {
        let profile = PlayerProfile::new(id.clone(), username);
        self.players.insert(id.clone(), profile);
        self.friendships.insert(id, HashSet::new());
    }

    pub fn set_status(&mut self, player_id: &str, status: OnlineStatus) {
        if let Some(player) = self.players.get_mut(player_id) {
            player.status = status;
        }
    }

    pub fn send_friend_request(&mut self, from: &str, to: &str) -> Result<(), SocialError> {
        if from == to {
            return Err(SocialError::CannotFriendSelf);
        }

        if !self.players.contains_key(from) {
            return Err(SocialError::PlayerNotFound);
        }

        if !self.players.contains_key(to) {
            return Err(SocialError::PlayerNotFound);
        }

        if self.are_friends(from, to) {
            return Err(SocialError::AlreadyFriends);
        }

        if self
            .pending_requests
            .iter()
            .any(|r| r.from_player == from && r.to_player == to)
        {
            return Err(SocialError::RequestAlreadySent);
        }

        let request = FriendRequest {
            from_player: from.to_string(),
            to_player: to.to_string(),
            timestamp: current_timestamp(),
        };

        self.pending_requests.push(request);
        Ok(())
    }

    pub fn accept_friend_request(&mut self, from: &str, to: &str) -> Result<(), SocialError> {
        let request_idx = self
            .pending_requests
            .iter()
            .position(|r| r.from_player == from && r.to_player == to)
            .ok_or(SocialError::RequestNotFound)?;

        self.pending_requests.remove(request_idx);

        self.friendships
            .entry(from.to_string())
            .or_default()
            .insert(to.to_string());
        self.friendships
            .entry(to.to_string())
            .or_default()
            .insert(from.to_string());

        Ok(())
    }

    pub fn decline_friend_request(&mut self, from: &str, to: &str) -> Result<(), SocialError> {
        let request_idx = self
            .pending_requests
            .iter()
            .position(|r| r.from_player == from && r.to_player == to)
            .ok_or(SocialError::RequestNotFound)?;

        self.pending_requests.remove(request_idx);
        Ok(())
    }

    pub fn remove_friend(&mut self, player1: &str, player2: &str) -> Result<(), SocialError> {
        if let Some(friends) = self.friendships.get_mut(player1) {
            friends.remove(player2);
        }
        if let Some(friends) = self.friendships.get_mut(player2) {
            friends.remove(player1);
        }
        Ok(())
    }

    pub fn are_friends(&self, player1: &str, player2: &str) -> bool {
        self.friendships
            .get(player1)
            .map(|f| f.contains(player2))
            .unwrap_or(false)
    }

    pub fn get_friends(&self, player_id: &str) -> Vec<&PlayerProfile> {
        self.friendships
            .get(player_id)
            .map(|friends| {
                friends
                    .iter()
                    .filter_map(|friend_id| self.players.get(friend_id))
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn get_pending_requests(&self, player_id: &str) -> Vec<&FriendRequest> {
        self.pending_requests
            .iter()
            .filter(|r| r.to_player == player_id)
            .collect()
    }

    pub fn get_online_friends(&self, player_id: &str) -> Vec<&PlayerProfile> {
        self.get_friends(player_id)
            .into_iter()
            .filter(|p| p.status != OnlineStatus::Offline)
            .collect()
    }

    pub fn create_clan(
        &mut self,
        leader_id: &str,
        name: String,
        tag: String,
    ) -> Result<String, SocialError> {
        if !self.players.contains_key(leader_id) {
            return Err(SocialError::PlayerNotFound);
        }

        if self.player_clans.contains_key(leader_id) {
            return Err(SocialError::AlreadyInClan);
        }

        if name.len() < 3 || name.len() > 24 {
            return Err(SocialError::InvalidClanName);
        }

        if tag.len() < 2 || tag.len() > 5 {
            return Err(SocialError::InvalidClanTag);
        }

        if self.clans.values().any(|c| c.tag == tag) {
            return Err(SocialError::TagTaken);
        }

        let clan_id = format!("clan_{}", uuid_simple());

        let clan = Clan::new(clan_id.clone(), name, tag, leader_id.to_string());
        self.clans.insert(clan_id.clone(), clan);
        self.player_clans
            .insert(leader_id.to_string(), clan_id.clone());

        if let Some(player) = self.players.get_mut(leader_id) {
            player.clan_id = Some(clan_id.clone());
        }

        Ok(clan_id)
    }

    pub fn invite_to_clan(&mut self, leader_id: &str, invitee_id: &str) -> Result<(), SocialError> {
        let clan_id = self
            .player_clans
            .get(leader_id)
            .ok_or(SocialError::NotInClan)?;

        let clan = self.clans.get(clan_id).ok_or(SocialError::ClanNotFound)?;

        if !clan.is_leader(leader_id) && !clan.is_officer(leader_id) {
            return Err(SocialError::InsufficientPermissions);
        }

        if self.player_clans.contains_key(invitee_id) {
            return Err(SocialError::AlreadyInClan);
        }

        Ok(())
    }

    pub fn join_clan(&mut self, player_id: &str, clan_id: &str) -> Result<(), SocialError> {
        if self.player_clans.contains_key(player_id) {
            return Err(SocialError::AlreadyInClan);
        }

        let clan = self
            .clans
            .get_mut(clan_id)
            .ok_or(SocialError::ClanNotFound)?;

        if clan.members.len() >= 50 {
            return Err(SocialError::ClanFull);
        }

        clan.add_member(player_id);
        self.player_clans
            .insert(player_id.to_string(), clan_id.to_string());

        if let Some(player) = self.players.get_mut(player_id) {
            player.clan_id = Some(clan_id.to_string());
        }

        Ok(())
    }

    pub fn leave_clan(&mut self, player_id: &str) -> Result<(), SocialError> {
        let clan_id = self
            .player_clans
            .get(player_id)
            .ok_or(SocialError::NotInClan)?
            .clone();

        let clan = self
            .clans
            .get_mut(&clan_id)
            .ok_or(SocialError::ClanNotFound)?;

        if clan.is_leader(player_id) && clan.members.len() > 1 {
            return Err(SocialError::LeaderCannotLeave);
        }

        self.player_clans.remove(player_id);
        clan.remove_member(player_id);

        if let Some(player) = self.players.get_mut(player_id) {
            player.clan_id = None;
        }

        if clan.members.is_empty() {
            self.clans.remove(&clan_id);
        }

        Ok(())
    }

    pub fn kick_from_clan(&mut self, leader_id: &str, target_id: &str) -> Result<(), SocialError> {
        let clan_id = self
            .player_clans
            .get(leader_id)
            .ok_or(SocialError::NotInClan)?;

        let clan = self
            .clans
            .get_mut(clan_id)
            .ok_or(SocialError::ClanNotFound)?;

        if !clan.is_leader(leader_id) {
            return Err(SocialError::InsufficientPermissions);
        }

        if leader_id == target_id {
            return Err(SocialError::CannotKickSelf);
        }

        clan.remove_member(target_id);
        self.player_clans.remove(target_id);

        if let Some(player) = self.players.get_mut(target_id) {
            player.clan_id = None;
        }

        Ok(())
    }

    pub fn promote_to_officer(
        &mut self,
        leader_id: &str,
        target_id: &str,
    ) -> Result<(), SocialError> {
        let clan_id = self
            .player_clans
            .get(leader_id)
            .ok_or(SocialError::NotInClan)?;

        let clan = self
            .clans
            .get_mut(clan_id)
            .ok_or(SocialError::ClanNotFound)?;

        if !clan.is_leader(leader_id) {
            return Err(SocialError::InsufficientPermissions);
        }

        clan.promote_to_officer(target_id);
        Ok(())
    }

    pub fn get_clan(&self, clan_id: &str) -> Option<&Clan> {
        self.clans.get(clan_id)
    }

    pub fn get_player_clan(&self, player_id: &str) -> Option<&Clan> {
        self.player_clans
            .get(player_id)
            .and_then(|id| self.clans.get(id))
    }
}

impl Default for SocialManager {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Clan {
    pub id: String,
    pub name: String,
    pub tag: String,
    pub leader_id: String,
    pub officers: HashSet<String>,
    pub members: HashSet<String>,
    pub created_at: u64,
    pub level: u32,
    pub xp: u32,
}

impl Clan {
    pub fn new(id: String, name: String, tag: String, leader_id: String) -> Self {
        let mut members = HashSet::new();
        members.insert(leader_id.clone());

        Self {
            id,
            name,
            tag,
            leader_id,
            officers: HashSet::new(),
            members,
            created_at: current_timestamp(),
            level: 1,
            xp: 0,
        }
    }

    pub fn is_leader(&self, player_id: &str) -> bool {
        self.leader_id == player_id
    }

    pub fn is_officer(&self, player_id: &str) -> bool {
        self.officers.contains(player_id)
    }

    pub fn is_member(&self, player_id: &str) -> bool {
        self.members.contains(player_id)
    }

    pub fn add_member(&mut self, player_id: &str) {
        self.members.insert(player_id.to_string());
    }

    pub fn remove_member(&mut self, player_id: &str) {
        self.members.remove(player_id);
        self.officers.remove(player_id);
        if self.leader_id == player_id {
            if let Some(new_leader) = self.members.iter().next() {
                self.leader_id = new_leader.clone();
            }
        }
    }

    pub fn promote_to_officer(&mut self, player_id: &str) {
        if self.is_member(player_id) {
            self.officers.insert(player_id.to_string());
        }
    }

    pub fn add_xp(&mut self, amount: u32) {
        self.xp += amount;
        while self.xp >= xp_for_next_level(self.level) {
            self.xp -= xp_for_next_level(self.level);
            self.level += 1;
        }
    }
}

fn current_timestamp() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn uuid_simple() -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    format!("{:x}{:x}", now.as_secs(), now.subsec_nanos())
}

fn xp_for_next_level(level: u32) -> u32 {
    1000 * level
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SocialError {
    PlayerNotFound,
    AlreadyFriends,
    RequestAlreadySent,
    RequestNotFound,
    CannotFriendSelf,
    AlreadyInClan,
    NotInClan,
    ClanNotFound,
    ClanFull,
    InsufficientPermissions,
    InvalidClanName,
    InvalidClanTag,
    TagTaken,
    LeaderCannotLeave,
    CannotKickSelf,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn create_test_manager() -> SocialManager {
        let mut manager = SocialManager::new();
        manager.register_player("p1".to_string(), "Player1".to_string());
        manager.register_player("p2".to_string(), "Player2".to_string());
        manager.register_player("p3".to_string(), "Player3".to_string());
        manager
    }

    #[test]
    fn test_register_player() {
        let mut manager = SocialManager::new();
        manager.register_player("test".to_string(), "TestUser".to_string());
        assert!(manager.players.contains_key("test"));
        assert_eq!(manager.players.get("test").unwrap().username, "TestUser");
    }

    #[test]
    fn test_set_status() {
        let mut manager = SocialManager::new();
        manager.register_player("test".to_string(), "TestUser".to_string());
        manager.set_status("test", OnlineStatus::InMatch);
        assert_eq!(
            manager.players.get("test").unwrap().status,
            OnlineStatus::InMatch
        );
    }

    #[test]
    fn test_send_friend_request() {
        let mut manager = create_test_manager();
        let result = manager.send_friend_request("p1", "p2");
        assert!(result.is_ok());
        assert_eq!(manager.pending_requests.len(), 1);
    }

    #[test]
    fn test_cannot_friend_self() {
        let mut manager = create_test_manager();
        let result = manager.send_friend_request("p1", "p1");
        assert_eq!(result, Err(SocialError::CannotFriendSelf));
    }

    #[test]
    fn test_accept_friend_request() {
        let mut manager = create_test_manager();
        manager.send_friend_request("p1", "p2").unwrap();
        manager.accept_friend_request("p1", "p2").unwrap();
        assert!(manager.are_friends("p1", "p2"));
        assert!(manager.are_friends("p2", "p1"));
        assert_eq!(manager.pending_requests.len(), 0);
    }

    #[test]
    fn test_decline_friend_request() {
        let mut manager = create_test_manager();
        manager.send_friend_request("p1", "p2").unwrap();
        manager.decline_friend_request("p1", "p2").unwrap();
        assert!(!manager.are_friends("p1", "p2"));
        assert_eq!(manager.pending_requests.len(), 0);
    }

    #[test]
    fn test_remove_friend() {
        let mut manager = create_test_manager();
        manager.send_friend_request("p1", "p2").unwrap();
        manager.accept_friend_request("p1", "p2").unwrap();
        manager.remove_friend("p1", "p2").unwrap();
        assert!(!manager.are_friends("p1", "p2"));
    }

    #[test]
    fn test_get_friends() {
        let mut manager = create_test_manager();
        manager.send_friend_request("p1", "p2").unwrap();
        manager.accept_friend_request("p1", "p2").unwrap();
        manager.send_friend_request("p1", "p3").unwrap();
        manager.accept_friend_request("p1", "p3").unwrap();

        let friends = manager.get_friends("p1");
        assert_eq!(friends.len(), 2);
    }

    #[test]
    fn test_create_clan() {
        let mut manager = create_test_manager();
        let result = manager.create_clan("p1", "TestClan".to_string(), "TEST".to_string());
        assert!(result.is_ok());
        let clan_id = result.unwrap();
        assert!(manager.clans.contains_key(&clan_id));
        assert_eq!(manager.players.get("p1").unwrap().clan_id, Some(clan_id));
    }

    #[test]
    fn test_invalid_clan_name() {
        let mut manager = create_test_manager();
        let result = manager.create_clan("p1", "AB".to_string(), "TEST".to_string());
        assert_eq!(result, Err(SocialError::InvalidClanName));
    }

    #[test]
    fn test_join_clan() {
        let mut manager = create_test_manager();
        let clan_id = manager
            .create_clan("p1", "TestClan".to_string(), "TEST".to_string())
            .unwrap();
        manager.join_clan("p2", &clan_id).unwrap();
        assert!(manager.player_clans.get("p2").is_some());
    }

    #[test]
    fn test_leave_clan() {
        let mut manager = create_test_manager();
        let clan_id = manager
            .create_clan("p1", "TestClan".to_string(), "TEST".to_string())
            .unwrap();
        manager.join_clan("p2", &clan_id).unwrap();
        manager.leave_clan("p2").unwrap();
        assert!(manager.player_clans.get("p2").is_none());
    }

    #[test]
    fn test_leader_cannot_leave() {
        let mut manager = create_test_manager();
        let clan_id = manager
            .create_clan("p1", "TestClan".to_string(), "TEST".to_string())
            .unwrap();
        manager.join_clan("p2", &clan_id).unwrap();
        let result = manager.leave_clan("p1");
        assert_eq!(result, Err(SocialError::LeaderCannotLeave));
    }

    #[test]
    fn test_kick_from_clan() {
        let mut manager = create_test_manager();
        let clan_id = manager
            .create_clan("p1", "TestClan".to_string(), "TEST".to_string())
            .unwrap();
        manager.join_clan("p2", &clan_id).unwrap();
        manager.kick_from_clan("p1", "p2").unwrap();
        assert!(manager.player_clans.get("p2").is_none());
    }

    #[test]
    fn test_promote_to_officer() {
        let mut manager = create_test_manager();
        let clan_id = manager
            .create_clan("p1", "TestClan".to_string(), "TEST".to_string())
            .unwrap();
        manager.join_clan("p2", &clan_id).unwrap();
        manager.promote_to_officer("p1", "p2").unwrap();
        let clan = manager.get_clan(&clan_id).unwrap();
        assert!(clan.is_officer("p2"));
    }

    #[test]
    fn test_clan_xp_and_level() {
        let mut manager = create_test_manager();
        let clan_id = manager
            .create_clan("p1", "TestClan".to_string(), "TEST".to_string())
            .unwrap();
        let clan = manager.clans.get_mut(&clan_id).unwrap();
        clan.add_xp(1000);
        assert_eq!(clan.level, 2);
    }

    #[test]
    fn test_get_online_friends() {
        let mut manager = create_test_manager();
        manager.send_friend_request("p1", "p2").unwrap();
        manager.accept_friend_request("p1", "p2").unwrap();
        manager.set_status("p2", OnlineStatus::Online);
        manager.set_status("p3", OnlineStatus::Offline);

        let online = manager.get_online_friends("p1");
        assert_eq!(online.len(), 1);
        assert_eq!(online[0].id, "p2");
    }

    #[test]
    fn test_already_in_clan() {
        let mut manager = create_test_manager();
        let clan_id = manager
            .create_clan("p1", "TestClan".to_string(), "TEST".to_string())
            .unwrap();
        manager.join_clan("p2", &clan_id).unwrap();
        let result = manager.join_clan("p2", &clan_id);
        assert_eq!(result, Err(SocialError::AlreadyInClan));
    }

    #[test]
    fn test_clan_full() {
        let mut manager = SocialManager::new();
        manager.register_player("p1".to_string(), "Player1".to_string());
        let clan_id = manager
            .create_clan("p1", "TestClan".to_string(), "TEST".to_string())
            .unwrap();

        for i in 2..=50 {
            manager.register_player(format!("p{}", i), format!("Player{}", i));
            manager.join_clan(&format!("p{}", i), &clan_id).unwrap();
        }

        manager.register_player("p51".to_string(), "Player51".to_string());
        let result = manager.join_clan("p51", &clan_id);
        assert_eq!(result, Err(SocialError::ClanFull));
    }
}

