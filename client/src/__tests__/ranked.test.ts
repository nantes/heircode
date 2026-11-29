import { describe, it, expect } from "vitest";
import {
  RankedClient,
  calculateLPChange,
  getTierFromLP,
  getTierColor,
} from "../ranked";

describe("Ranked Client Module", () => {
  describe("RankedClient", () => {
    it("should create a ranked client with default values", () => {
      const client = new RankedClient();
      expect(client.getLP()).toBe(0);
      expect(client.getTier()).toBe("F");
      expect(client.getDivision()).toBe(1);
      expect(client.getWinRate()).toBe(0.5);
    });

    it("should return formatted rank FI for F tier division 1", () => {
      const client = new RankedClient();
      expect(client.getFormattedRank()).toBe("FI");
    });

    it("should simulate a win against similar tier", () => {
      const client = new RankedClient();
      const lpChange = client.simulateMatch("win", "F");
      expect(lpChange).toBe(25);
      expect(client.getLP()).toBe(25);
      expect(client.getWinRate()).toBe(1);
    });

    it("should simulate a loss against similar tier", () => {
      const client = new RankedClient();
      const lpChange = client.simulateMatch("loss", "F");
      expect(lpChange).toBe(-15);
      expect(client.getLP()).toBe(0);
      expect(client.getWinRate()).toBe(0);
    });

    it("should simulate win against higher tier", () => {
      const client = new RankedClient();
      for (let i = 0; i < 10; i++) {
        client.simulateMatch("win", "F");
      }
      expect(client.getTier()).toBe("D");
      const lpBefore = client.getLP();
      const lpChange = client.simulateMatch("win", "A");
      expect(lpChange).toBe(35);
      expect(client.getLP()).toBe(lpBefore + 35);
    });

    it("should simulate loss against lower tier", () => {
      const client = new RankedClient();
      for (let i = 0; i < 40; i++) {
        client.simulateMatch("win", "F");
      }
      expect(client.getTier()).toBe("C");
      const lpBefore = client.getLP();
      const lpChange = client.simulateMatch("loss", "F");
      expect(lpChange).toBe(-25);
      expect(client.getLP()).toBe(lpBefore - 25);
    });

    it("should not go below 0 LP", () => {
      const client = new RankedClient();
      for (let i = 0; i < 10; i++) {
        client.simulateMatch("loss", "S");
      }
      expect(client.getLP()).toBe(0);
    });

    it("should update tier on promotion", () => {
      const client = new RankedClient();
      for (let i = 0; i < 8; i++) {
        client.simulateMatch("win", "F");
      }
      expect(client.getTier()).toBe("D");
    });

    it("should calculate rank progress", () => {
      const client = new RankedClient();
      for (let i = 0; i < 3; i++) {
        client.simulateMatch("win", "F");
      }
      const progress = client.getRankProgress();
      expect(progress).toBeGreaterThan(0);
      expect(progress).toBeLessThan(100);
    });

    it("should update division after multiple wins", () => {
      const client = new RankedClient();
      for (let i = 0; i < 5; i++) {
        client.simulateMatch("win", "F");
      }
      expect(client.getDivision()).toBe(2);
    });
  });

  describe("calculateLPChange", () => {
    it("should calculate win vs higher rated as +35", () => {
      expect(calculateLPChange("win", "higher")).toBe(35);
    });

    it("should calculate win vs similar rated as +25", () => {
      expect(calculateLPChange("win", "similar")).toBe(25);
    });

    it("should calculate win vs lower rated as +15", () => {
      expect(calculateLPChange("win", "lower")).toBe(15);
    });

    it("should calculate loss vs higher rated as -5", () => {
      expect(calculateLPChange("loss", "higher")).toBe(-5);
    });

    it("should calculate loss vs similar rated as -15", () => {
      expect(calculateLPChange("loss", "similar")).toBe(-15);
    });

    it("should calculate loss vs lower rated as -25", () => {
      expect(calculateLPChange("loss", "lower")).toBe(-25);
    });
  });

  describe("getTierFromLP", () => {
    it("should return F tier for low LP", () => {
      expect(getTierFromLP(0)).toBe("F");
      expect(getTierFromLP(199)).toBe("F");
    });

    it("should return D tier for 200-399 LP", () => {
      expect(getTierFromLP(200)).toBe("D");
      expect(getTierFromLP(399)).toBe("D");
    });

    it("should return C tier for 400-799 LP", () => {
      expect(getTierFromLP(400)).toBe("C");
      expect(getTierFromLP(799)).toBe("C");
    });

    it("should return B tier for 800-1399 LP", () => {
      expect(getTierFromLP(800)).toBe("B");
      expect(getTierFromLP(1399)).toBe("B");
    });

    it("should return A tier for 1400-2199 LP", () => {
      expect(getTierFromLP(1400)).toBe("A");
      expect(getTierFromLP(2199)).toBe("A");
    });

    it("should return S tier for 2200+ LP", () => {
      expect(getTierFromLP(2200)).toBe("S");
      expect(getTierFromLP(3000)).toBe("S");
    });
  });

  describe("getTierColor", () => {
    it("should return correct colors for each tier", () => {
      expect(getTierColor("S")).toBe("#FFD700");
      expect(getTierColor("A")).toBe("#9B59B6");
      expect(getTierColor("B")).toBe("#3498DB");
      expect(getTierColor("C")).toBe("#2ECC71");
      expect(getTierColor("D")).toBe("#E67E22");
      expect(getTierColor("F")).toBe("#95A5A6");
    });
  });
});

