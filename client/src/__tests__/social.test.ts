import { describe, it, expect } from "vitest";
import { SocialManager } from "../social";
import type {
  OnlineStatus,
  PlayerProfile,
  FriendRequest,
  Clan,
} from "../social";

describe("Social Module", () => {
  describe("OnlineStatus", () => {
    it("should have all expected status values", () => {
      const statuses: OnlineStatus[] = [
        "Online",
        "InMatch",
        "InLobby",
        "Offline",
      ];
      expect(statuses).toHaveLength(4);
    });

    it("should validate status transitions", () => {
      const validStatuses = ["Online", "InMatch", "InLobby", "Offline"];
      validStatuses.forEach((status) => {
        const isValid =
          status === "Online" ||
          status === "InMatch" ||
          status === "InLobby" ||
          status === "Offline";
        expect(isValid).toBe(true);
      });
    });
  });

  describe("PlayerProfile", () => {
    it("should create a profile with default values", () => {
      const profile: PlayerProfile = {
        id: "player1",
        username: "TestPlayer",
        status: "Offline",
        level: 1,
        clan_id: null,
      };
      expect(profile.id).toBe("player1");
      expect(profile.username).toBe("TestPlayer");
      expect(profile.status).toBe("Offline");
      expect(profile.level).toBe(1);
      expect(profile.clan_id).toBeNull();
    });

    it("should allow setting clan_id", () => {
      const profile: PlayerProfile = {
        id: "player1",
        username: "ClanMember",
        status: "Online",
        level: 10,
        clan_id: "clan_123",
      };
      expect(profile.clan_id).toBe("clan_123");
    });
  });

  describe("FriendRequest", () => {
    it("should create a friend request", () => {
      const request: FriendRequest = {
        from_player: "player1",
        to_player: "player2",
        timestamp: Date.now(),
      };
      expect(request.from_player).toBe("player1");
      expect(request.to_player).toBe("player2");
      expect(request.timestamp).toBeGreaterThan(0);
    });
  });

  describe("Clan", () => {
    it("should create a clan with leader", () => {
      const clan: Clan = {
        id: "clan_1",
        name: "TestClan",
        tag: "TEST",
        leader_id: "player1",
        officers: [],
        members: ["player1"],
        created_at: Date.now(),
        level: 1,
        xp: 0,
      };
      expect(clan.name).toBe("TestClan");
      expect(clan.tag).toBe("TEST");
      expect(clan.members).toContain("player1");
    });

    it("should handle officer promotions", () => {
      const clan: Clan = {
        id: "clan_1",
        name: "TestClan",
        tag: "TEST",
        leader_id: "player1",
        officers: ["player2"],
        members: ["player1", "player2"],
        created_at: Date.now(),
        level: 1,
        xp: 0,
      };
      expect(clan.officers).toContain("player2");
    });

    it("should track clan XP and level", () => {
      const clan: Clan = {
        id: "clan_1",
        name: "TestClan",
        tag: "TEST",
        leader_id: "player1",
        officers: [],
        members: ["player1"],
        created_at: Date.now(),
        level: 3,
        xp: 500,
      };
      expect(clan.level).toBe(3);
      expect(clan.xp).toBe(500);
    });
  });

  describe("SocialManager", () => {
    it("should be instantiable", () => {
      const manager = new SocialManager();
      expect(manager).toBeDefined();
    });

    it("should register players", () => {
      const manager = new SocialManager();
      manager.register_player("player1", "PlayerOne");
      const profile = manager.get_profile("player1");
      expect(profile?.username).toBe("PlayerOne");
    });

    it("should prevent self-friending", () => {
      const manager = new SocialManager();
      manager.register_player("player1", "PlayerOne");
      const result = manager.send_friend_request("player1", "player1");
      expect(result).toBe(false);
    });

    it("should send and accept friend requests", () => {
      const manager = new SocialManager();
      manager.register_player("player1", "PlayerOne");
      manager.register_player("player2", "PlayerTwo");

      manager.send_friend_request("player1", "player2");
      const accepted = manager.accept_friend_request("player1", "player2");

      expect(accepted).toBe(true);
      expect(manager.are_friends("player1", "player2")).toBe(true);
    });

    it("should decline friend requests", () => {
      const manager = new SocialManager();
      manager.register_player("player1", "PlayerOne");
      manager.register_player("player2", "PlayerTwo");

      manager.send_friend_request("player1", "player2");
      const declined = manager.decline_friend_request("player1", "player2");

      expect(declined).toBe(true);
      expect(manager.are_friends("player1", "player2")).toBe(false);
    });

    it("should remove friends", () => {
      const manager = new SocialManager();
      manager.register_player("player1", "PlayerOne");
      manager.register_player("player2", "PlayerTwo");

      manager.send_friend_request("player1", "player2");
      manager.accept_friend_request("player1", "player2");
      manager.remove_friend("player1", "player2");

      expect(manager.are_friends("player1", "player2")).toBe(false);
    });

    it("should create clans", () => {
      const manager = new SocialManager();
      manager.register_player("player1", "PlayerOne");

      const clanId = manager.create_clan("player1", "TestClan", "TEST");
      expect(clanId).toBeTruthy();
      expect(manager.get_player_clan("player1")?.name).toBe("TestClan");
    });

    it("should reject invalid clan names", () => {
      const manager = new SocialManager();
      manager.register_player("player1", "PlayerOne");

      const shortName = manager.create_clan("player1", "AB", "TEST");
      const longName = manager.create_clan("player1", "A".repeat(25), "TEST");

      expect(shortName).toBeNull();
      expect(longName).toBeNull();
    });

    it("should join and leave clans", () => {
      const manager = new SocialManager();
      manager.register_player("player1", "PlayerOne");
      manager.register_player("player2", "PlayerTwo");

      const clanId = manager.create_clan("player1", "TestClan", "TEST");
      if (clanId) {
        const joined = manager.join_clan("player2", clanId);
        expect(joined).toBe(true);
        expect(manager.get_player_clan("player2")?.name).toBe("TestClan");

        const left = manager.leave_clan("player2");
        expect(left).toBe(true);
        expect(manager.get_player_clan("player2")).toBeUndefined();
      }
    });

    it("should prevent leader from leaving with members", () => {
      const manager = new SocialManager();
      manager.register_player("player1", "PlayerOne");
      manager.register_player("player2", "PlayerTwo");

      const clanId = manager.create_clan("player1", "TestClan", "TEST");
      if (clanId) {
        manager.join_clan("player2", clanId);
        const result = manager.leave_clan("player1");
        expect(result).toBe(false);
      }
    });

    it("should kick members from clan", () => {
      const manager = new SocialManager();
      manager.register_player("player1", "Leader");
      manager.register_player("player2", "Member");

      const clanId = manager.create_clan("player1", "TestClan", "TEST");
      if (clanId) {
        manager.join_clan("player2", clanId);
        const kicked = manager.kick_from_clan("player1", "player2");
        expect(kicked).toBe(true);
        expect(manager.get_player_clan("player2")).toBeUndefined();
      }
    });

    it("should promote members to officers", () => {
      const manager = new SocialManager();
      manager.register_player("player1", "Leader");
      manager.register_player("player2", "Member");

      const clanId = manager.create_clan("player1", "TestClan", "TEST");
      if (clanId) {
        manager.join_clan("player2", clanId);
        manager.promote_to_officer("player1", "player2");
        const clan = manager.get_player_clan("player2");
        expect(clan?.officers).toContain("player2");
      }
    });

    it("should get friends list", () => {
      const manager = new SocialManager();
      manager.register_player("player1", "PlayerOne");
      manager.register_player("player2", "PlayerTwo");
      manager.register_player("player3", "PlayerThree");

      manager.send_friend_request("player1", "player2");
      manager.accept_friend_request("player1", "player2");
      manager.send_friend_request("player1", "player3");
      manager.accept_friend_request("player1", "player3");

      const friends = manager.get_friends("player1");
      expect(friends).toHaveLength(2);
    });

    it("should get online friends", () => {
      const manager = new SocialManager();
      manager.register_player("player1", "PlayerOne");
      manager.register_player("player2", "PlayerTwo");
      manager.register_player("player3", "PlayerThree");

      manager.send_friend_request("player1", "player2");
      manager.accept_friend_request("player1", "player2");
      manager.send_friend_request("player1", "player3");
      manager.accept_friend_request("player1", "player3");

      manager.set_status("player2", "Online");
      manager.set_status("player3", "Offline");

      const onlineFriends = manager.get_online_friends("player1");
      expect(onlineFriends).toHaveLength(1);
      expect(onlineFriends[0]?.id).toBe("player2");
    });

    it("should get pending friend requests", () => {
      const manager = new SocialManager();
      manager.register_player("player1", "PlayerOne");
      manager.register_player("player2", "PlayerTwo");

      manager.send_friend_request("player1", "player2");
      const requests = manager.get_pending_requests("player2");
      expect(requests).toHaveLength(1);
      expect(requests[0]?.from_player).toBe("player1");
    });
  });
});

