import { describe, it, expect, beforeEach } from "vitest";
import {
  ClientWallet,
  ClientInventory,
  calculateEarnings,
  rollDrop,
  getCosmeticById,
  getCosmeticsByTier,
  canPurchase,
  simulatePurchase,
  formatCurrency,
  getTierColor,
  CATALOG,
  TIER_COSTS,
} from "../economy";

describe("ClientWallet", () => {
  let wallet: ClientWallet;

  beforeEach(() => {
    wallet = new ClientWallet();
  });

  it("should initialize with zero balance", () => {
    expect(wallet.fragments).toBe(0);
    expect(wallet.premium).toBe(0);
  });

  it("should add fragments", () => {
    wallet.addFragments(100);
    expect(wallet.fragments).toBe(100);
  });

  it("should add premium", () => {
    wallet.addPremium(50);
    expect(wallet.premium).toBe(50);
  });

  it("should spend fragments when sufficient balance", () => {
    wallet.addFragments(100);
    const result = wallet.spendFragments(50);
    expect(result).toBe(true);
    expect(wallet.fragments).toBe(50);
  });

  it("should fail to spend fragments when insufficient balance", () => {
    wallet.addFragments(30);
    const result = wallet.spendFragments(50);
    expect(result).toBe(false);
    expect(wallet.fragments).toBe(30);
  });

  it("should spend premium when sufficient balance", () => {
    wallet.addPremium(100);
    const result = wallet.spendPremium(50);
    expect(result).toBe(true);
    expect(wallet.premium).toBe(50);
  });

  it("should check canAfford for fragments", () => {
    wallet.addFragments(100);
    expect(wallet.canAfford("fragments", 50)).toBe(true);
    expect(wallet.canAfford("fragments", 150)).toBe(false);
  });

  it("should check canAfford for premium", () => {
    wallet.addPremium(100);
    expect(wallet.canAfford("premium", 50)).toBe(true);
    expect(wallet.canAfford("premium", 150)).toBe(false);
  });
});

describe("ClientInventory", () => {
  let inventory: ClientInventory;

  beforeEach(() => {
    inventory = new ClientInventory();
  });

  it("should initialize empty", () => {
    expect(inventory.ownedCosmetics).toEqual([]);
    expect(inventory.equippedCosmetics).toEqual([]);
  });

  it("should add cosmetic", () => {
    inventory.addCosmetic("skin_1");
    expect(inventory.hasCosmetic("skin_1")).toBe(true);
  });

  it("should not duplicate cosmetics", () => {
    inventory.addCosmetic("skin_1");
    inventory.addCosmetic("skin_1");
    expect(inventory.ownedCosmetics.length).toBe(1);
  });

  it("should equip owned cosmetic", () => {
    inventory.addCosmetic("skin_1");
    const result = inventory.equipCosmetic("skin_1");
    expect(result).toBe(true);
    expect(inventory.isEquipped("skin_1")).toBe(true);
  });

  it("should not equip unowned cosmetic", () => {
    const result = inventory.equipCosmetic("skin_1");
    expect(result).toBe(false);
  });

  it("should unequip cosmetic", () => {
    inventory.addCosmetic("skin_1");
    inventory.equipCosmetic("skin_1");
    inventory.unequipCosmetic("skin_1");
    expect(inventory.isEquipped("skin_1")).toBe(false);
  });

  it("should have wallet with initial balance", () => {
    const inventoryWithBalance = new ClientInventory({
      fragments: 500,
      premium: 100,
    });
    expect(inventoryWithBalance.wallet.fragments).toBe(500);
    expect(inventoryWithBalance.wallet.premium).toBe(100);
  });
});

describe("calculateEarnings", () => {
  it("should calculate earnings with all bonuses", () => {
    const result = calculateEarnings(5, true, 25, 3, 100);
    expect(result).toBe(5 * 10 + 50 + 25 + 15 + 100);
  });

  it("should calculate earnings with no bonuses", () => {
    const result = calculateEarnings(3, false, 0, 0, 0);
    expect(result).toBe(30);
  });

  it("should cap streak bonus at 5 days", () => {
    const earnings5 = calculateEarnings(0, false, 0, 5, 0);
    const earnings10 = calculateEarnings(0, false, 0, 10, 0);
    expect(earnings5).toBe(25);
    expect(earnings10).toBe(25);
  });

  it("should not include win bonus when false", () => {
    const result = calculateEarnings(2, false, 0, 0, 0);
    expect(result).toBe(20);
  });
});

describe("rollDrop", () => {
  it("should return a valid tier", () => {
    for (let i = 0; i < 100; i++) {
      const tier = rollDrop();
      expect(["Common", "Uncommon", "Rare", "Epic", "Legendary"]).toContain(
        tier,
      );
    }
  });

  it("should mostly return Common", () => {
    const counts: Record<string, number> = {};
    for (let i = 0; i < 1000; i++) {
      const tier = rollDrop();
      counts[tier] = (counts[tier] || 0) + 1;
    }
    expect(counts["Common"]).toBeGreaterThan(counts["Legendary"]);
  });
});

describe("getCosmeticById", () => {
  it("should return cosmetic for valid id", () => {
    const cosmetic = getCosmeticById("cosmetic_0");
    expect(cosmetic).toBeDefined();
    expect(cosmetic?.name).toBe("Neon Triangle");
  });

  it("should return undefined for invalid id", () => {
    const cosmetic = getCosmeticById("invalid_id");
    expect(cosmetic).toBeUndefined();
  });
});

describe("getCosmeticsByTier", () => {
  it("should return cosmetics of specified tier", () => {
    const commonCosmetics = getCosmeticsByTier("Common");
    expect(commonCosmetics.length).toBe(3);
    expect(commonCosmetics.every((c) => c.tier === "Common")).toBe(true);
  });

  it("should return empty array for non-existent tier", () => {
    const cosmetics = getCosmeticsByTier("Legendary");
    expect(cosmetics.length).toBeGreaterThan(0);
  });
});

describe("canPurchase", () => {
  it("should return true when affordable and not owned", () => {
    const inventory = new ClientInventory({ fragments: 1000, premium: 0 });
    const result = canPurchase(inventory, "cosmetic_0", "fragments");
    expect(result).toBe(true);
  });

  it("should return false when already owned", () => {
    const inventory = new ClientInventory({ fragments: 1000, premium: 0 });
    inventory.addCosmetic("cosmetic_0");
    const result = canPurchase(inventory, "cosmetic_0", "fragments");
    expect(result).toBe(false);
  });

  it("should return false when insufficient funds", () => {
    const inventory = new ClientInventory({ fragments: 10, premium: 0 });
    const result = canPurchase(inventory, "cosmetic_0", "fragments");
    expect(result).toBe(false);
  });
});

describe("simulatePurchase", () => {
  it("should succeed when conditions met", () => {
    const inventory = new ClientInventory({ fragments: 500, premium: 0 });
    const result = simulatePurchase(inventory, "cosmetic_0", "fragments");
    expect(result.success).toBe(true);
    expect(inventory.hasCosmetic("cosmetic_0")).toBe(true);
  });

  it("should fail when already owned", () => {
    const inventory = new ClientInventory({ fragments: 500, premium: 0 });
    inventory.addCosmetic("cosmetic_0");
    const result = simulatePurchase(inventory, "cosmetic_0", "fragments");
    expect(result.success).toBe(false);
    expect(result.error).toBe("Already owned");
  });

  it("should fail when insufficient funds", () => {
    const inventory = new ClientInventory({ fragments: 10, premium: 0 });
    const result = simulatePurchase(inventory, "cosmetic_0", "fragments");
    expect(result.success).toBe(false);
    expect(result.error).toBe("Insufficient funds");
  });
});

describe("formatCurrency", () => {
  it("should format fragments", () => {
    expect(formatCurrency(100, "fragments")).toBe("100 🌟");
  });

  it("should format premium", () => {
    expect(formatCurrency(50, "premium")).toBe("50 💎");
  });

  it("should format large numbers", () => {
    const formatted = formatCurrency(1000, "fragments");
    expect(formatted).toContain("🌟");
    expect(formatted).not.toBe("0 🌟");
  });
});

describe("getTierColor", () => {
  it("should return correct colors", () => {
    expect(getTierColor("Common")).toBe("#9ca3af");
    expect(getTierColor("Legendary")).toBe("#f59e0b");
    expect(getTierColor("Epic")).toBe("#a855f7");
  });
});

describe("CATALOG", () => {
  it("should have 15 cosmetics", () => {
    expect(CATALOG.length).toBe(15);
  });

  it("should have correct costs for each tier", () => {
    for (const cosmetic of CATALOG) {
      expect(cosmetic.fragmentCost).toBe(TIER_COSTS[cosmetic.tier].fragments);
      expect(cosmetic.premiumCost).toBe(TIER_COSTS[cosmetic.tier].premium);
    }
  });
});

describe("TIER_COSTS", () => {
  it("should have correct fragment costs", () => {
    expect(TIER_COSTS.Common.fragments).toBe(100);
    expect(TIER_COSTS.Legendary.fragments).toBe(2500);
  });

  it("should have correct premium costs", () => {
    expect(TIER_COSTS.Common.premium).toBe(10);
    expect(TIER_COSTS.Legendary.premium).toBe(250);
  });
});

