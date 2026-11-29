export type OnlineStatus = "Online" | "InMatch" | "InLobby" | "Offline";

export interface PlayerProfile {
  id: string;
  username: string;
  status: OnlineStatus;
  level: number;
  clan_id: string | null;
}

export interface FriendRequest {
  from_player: string;
  to_player: string;
  timestamp: number;
}

export interface Clan {
  id: string;
  name: string;
  tag: string;
  leader_id: string;
  officers: string[];
  members: string[];
  created_at: number;
  level: number;
  xp: number;
}

export class SocialManager {
  private players: Map<string, PlayerProfile> = new Map();
  private friendships: Map<string, Set<string>> = new Map();
  private pendingRequests: FriendRequest[] = [];
  private clans: Map<string, Clan> = new Map();
  private playerClans: Map<string, string> = new Map();

  register_player(id: string, username: string): void {
    const profile: PlayerProfile = {
      id,
      username,
      status: "Offline",
      level: 1,
      clan_id: null,
    };
    this.players.set(id, profile);
    this.friendships.set(id, new Set());
  }

  set_status(playerId: string, status: OnlineStatus): void {
    const player = this.players.get(playerId);
    if (player) {
      player.status = status;
    }
  }

  get_profile(playerId: string): PlayerProfile | undefined {
    return this.players.get(playerId);
  }

  send_friend_request(from: string, to: string): boolean {
    if (from === to) return false;
    if (!this.players.has(from) || !this.players.has(to)) return false;
    if (this.are_friends(from, to)) return false;
    if (
      this.pendingRequests.some(
        (r) => r.from_player === from && r.to_player === to,
      )
    )
      return false;

    const request: FriendRequest = {
      from_player: from,
      to_player: to,
      timestamp: Date.now(),
    };
    this.pendingRequests.push(request);
    return true;
  }

  accept_friend_request(from: string, to: string): boolean {
    const idx = this.pendingRequests.findIndex(
      (r) => r.from_player === from && r.to_player === to,
    );
    if (idx === -1) return false;

    this.pendingRequests.splice(idx, 1);
    this.friendships.get(from)?.add(to);
    this.friendships.get(to)?.add(from);
    return true;
  }

  decline_friend_request(from: string, to: string): boolean {
    const idx = this.pendingRequests.findIndex(
      (r) => r.from_player === from && r.to_player === to,
    );
    if (idx === -1) return false;
    this.pendingRequests.splice(idx, 1);
    return true;
  }

  remove_friend(player1: string, player2: string): boolean {
    this.friendships.get(player1)?.delete(player2);
    this.friendships.get(player2)?.delete(player1);
    return true;
  }

  are_friends(player1: string, player2: string): boolean {
    return this.friendships.get(player1)?.has(player2) ?? false;
  }

  get_friends(playerId: string): PlayerProfile[] {
    const friendIds = this.friendships.get(playerId);
    if (!friendIds) return [];
    return Array.from(friendIds)
      .map((id) => this.players.get(id))
      .filter((p): p is PlayerProfile => p !== undefined);
  }

  get_pending_requests(playerId: string): FriendRequest[] {
    return this.pendingRequests.filter((r) => r.to_player === playerId);
  }

  get_online_friends(playerId: string): PlayerProfile[] {
    return this.get_friends(playerId).filter((p) => p.status !== "Offline");
  }

  create_clan(leaderId: string, name: string, tag: string): string | null {
    if (!this.players.has(leaderId)) return null;
    if (this.playerClans.has(leaderId)) return null;
    if (name.length < 3 || name.length > 24) return null;
    if (tag.length < 2 || tag.length > 5) return null;
    if (Array.from(this.clans.values()).some((c) => c.tag === tag)) return null;

    const clanId = `clan_${Date.now()}`;
    const clan: Clan = {
      id: clanId,
      name,
      tag,
      leader_id: leaderId,
      officers: [],
      members: [leaderId],
      created_at: Date.now(),
      level: 1,
      xp: 0,
    };
    this.clans.set(clanId, clan);
    this.playerClans.set(leaderId, clanId);
    const player = this.players.get(leaderId);
    if (player) player.clan_id = clanId;
    return clanId;
  }

  join_clan(playerId: string, clanId: string): boolean {
    if (this.playerClans.has(playerId)) return false;
    const clan = this.clans.get(clanId);
    if (!clan) return false;
    if (clan.members.length >= 50) return false;

    clan.members.push(playerId);
    this.playerClans.set(playerId, clanId);
    const player = this.players.get(playerId);
    if (player) player.clan_id = clanId;
    return true;
  }

  leave_clan(playerId: string): boolean {
    const clanId = this.playerClans.get(playerId);
    if (!clanId) return false;
    const clan = this.clans.get(clanId);
    if (!clan) return false;

    if (clan.leader_id === playerId && clan.members.length > 1) return false;

    this.playerClans.delete(playerId);
    clan.members = clan.members.filter((m) => m !== playerId);
    clan.officers = clan.officers.filter((o) => o !== playerId);
    const player = this.players.get(playerId);
    if (player) player.clan_id = null;

    if (clan.members.length === 0) {
      this.clans.delete(clanId);
    }
    return true;
  }

  kick_from_clan(leaderId: string, targetId: string): boolean {
    const clanId = this.playerClans.get(leaderId);
    if (!clanId) return false;
    const clan = this.clans.get(clanId);
    if (!clan) return false;
    if (clan.leader_id !== leaderId) return false;
    if (leaderId === targetId) return false;

    clan.members = clan.members.filter((m) => m !== targetId);
    clan.officers = clan.officers.filter((o) => o !== targetId);
    this.playerClans.delete(targetId);
    const player = this.players.get(targetId);
    if (player) player.clan_id = null;
    return true;
  }

  promote_to_officer(leaderId: string, targetId: string): boolean {
    const clanId = this.playerClans.get(leaderId);
    if (!clanId) return false;
    const clan = this.clans.get(clanId);
    if (!clan) return false;
    if (clan.leader_id !== leaderId) return false;

    if (!clan.officers.includes(targetId)) {
      clan.officers.push(targetId);
    }
    return true;
  }

  get_clan(clanId: string): Clan | undefined {
    return this.clans.get(clanId);
  }

  get_player_clan(playerId: string): Clan | undefined {
    const clanId = this.playerClans.get(playerId);
    if (!clanId) return undefined;
    return this.clans.get(clanId);
  }
}

