export type Currency = "fragments" | "premium";

export type CosmeticTier =
  | "Common"
  | "Uncommon"
  | "Rare"
  | "Epic"
  | "Legendary";

export interface Cosmetic {
  id: string;
  name: string;
  tier: CosmeticTier;
  shapeType?: string;
  colorVariant?: string;
}

export interface PlayerWallet {
  fragments: number;
  premium: number;
}

export interface PlayerInventory {
  wallet: PlayerWallet;
  ownedCosmetics: string[];
  equippedCosmetics: string[];
}

export interface CosmeticCatalogItem {
  id: string;
  name: string;
  tier: CosmeticTier;
  fragmentCost: number;
  premiumCost: number;
}

export const TIER_COSTS: Record<
  CosmeticTier,
  { fragments: number; premium: number }
> = {
  Common: { fragments: 100, premium: 10 },
  Uncommon: { fragments: 250, premium: 25 },
  Rare: { fragments: 500, premium: 50 },
  Epic: { fragments: 1000, premium: 100 },
  Legendary: { fragments: 2500, premium: 250 },
};

export const TIER_DROP_RATES: Record<CosmeticTier, number> = {
  Common: 0.6,
  Uncommon: 0.25,
  Rare: 0.1,
  Epic: 0.04,
  Legendary: 0.01,
};

export const CATALOG: CosmeticCatalogItem[] = [
  {
    id: "cosmetic_0",
    name: "Neon Triangle",
    tier: "Common",
    fragmentCost: 100,
    premiumCost: 10,
  },
  {
    id: "cosmetic_1",
    name: "Cyber Square",
    tier: "Common",
    fragmentCost: 100,
    premiumCost: 10,
  },
  {
    id: "cosmetic_2",
    name: "Plasma Circle",
    tier: "Common",
    fragmentCost: 100,
    premiumCost: 10,
  },
  {
    id: "cosmetic_3",
    name: "Shadow Triangle",
    tier: "Uncommon",
    fragmentCost: 250,
    premiumCost: 25,
  },
  {
    id: "cosmetic_4",
    name: "Chrome Square",
    tier: "Uncommon",
    fragmentCost: 250,
    premiumCost: 25,
  },
  {
    id: "cosmetic_5",
    name: "Glow Circle",
    tier: "Uncommon",
    fragmentCost: 250,
    premiumCost: 25,
  },
  {
    id: "cosmetic_6",
    name: "Holographic Triangle",
    tier: "Rare",
    fragmentCost: 500,
    premiumCost: 50,
  },
  {
    id: "cosmetic_7",
    name: "Prismatic Square",
    tier: "Rare",
    fragmentCost: 500,
    premiumCost: 50,
  },
  {
    id: "cosmetic_8",
    name: "Nova Circle",
    tier: "Rare",
    fragmentCost: 500,
    premiumCost: 50,
  },
  {
    id: "cosmetic_9",
    name: "Void Walker",
    tier: "Epic",
    fragmentCost: 1000,
    premiumCost: 100,
  },
  {
    id: "cosmetic_10",
    name: "Cosmic Dust",
    tier: "Epic",
    fragmentCost: 1000,
    premiumCost: 100,
  },
  {
    id: "cosmetic_11",
    name: "Astral Projection",
    tier: "Epic",
    fragmentCost: 1000,
    premiumCost: 100,
  },
  {
    id: "cosmetic_12",
    name: "Singularity",
    tier: "Legendary",
    fragmentCost: 2500,
    premiumCost: 250,
  },
  {
    id: "cosmetic_13",
    name: "Big Bang",
    tier: "Legendary",
    fragmentCost: 2500,
    premiumCost: 250,
  },
  {
    id: "cosmetic_14",
    name: "Multiverse",
    tier: "Legendary",
    fragmentCost: 2500,
    premiumCost: 250,
  },
];

export class ClientWallet implements PlayerWallet {
  fragments: number;
  premium: number;

  constructor(fragments: number = 0, premium: number = 0) {
    this.fragments = fragments;
    this.premium = premium;
  }

  addFragments(amount: number): void {
    this.fragments = Math.max(this.fragments + amount, this.fragments);
  }

  addPremium(amount: number): void {
    this.premium = Math.max(this.premium + amount, this.premium);
  }

  spendFragments(amount: number): boolean {
    if (this.fragments >= amount) {
      this.fragments -= amount;
      return true;
    }
    return false;
  }

  spendPremium(amount: number): boolean {
    if (this.premium >= amount) {
      this.premium -= amount;
      return true;
    }
    return false;
  }

  canAfford(currency: Currency, amount: number): boolean {
    return currency === "fragments"
      ? this.fragments >= amount
      : this.premium >= amount;
  }
}

export class ClientInventory implements PlayerInventory {
  wallet: ClientWallet;
  ownedCosmetics: string[] = [];
  equippedCosmetics: string[] = [];

  constructor(initialWallet?: PlayerWallet) {
    this.wallet = new ClientWallet(
      initialWallet?.fragments ?? 0,
      initialWallet?.premium ?? 0,
    );
  }

  addCosmetic(cosmeticId: string): void {
    if (!this.ownedCosmetics.includes(cosmeticId)) {
      this.ownedCosmetics.push(cosmeticId);
    }
  }

  hasCosmetic(cosmeticId: string): boolean {
    return this.ownedCosmetics.includes(cosmeticId);
  }

  equipCosmetic(cosmeticId: string): boolean {
    if (
      this.hasCosmetic(cosmeticId) &&
      !this.equippedCosmetics.includes(cosmeticId)
    ) {
      this.equippedCosmetics.push(cosmeticId);
      return true;
    }
    return false;
  }

  unequipCosmetic(cosmeticId: string): void {
    this.equippedCosmetics = this.equippedCosmetics.filter(
      (id) => id !== cosmeticId,
    );
  }

  isEquipped(cosmeticId: string): boolean {
    return this.equippedCosmetics.includes(cosmeticId);
  }
}

export function calculateEarnings(
  killCount: number,
  win: boolean,
  dailyBonus: number,
  streakDays: number,
  rankUp: number,
): number {
  const killFragments = killCount * 10;
  const winBonus = win ? 50 : 0;
  const streakBonus = Math.min(streakDays, 5) * 5;
  return killFragments + winBonus + dailyBonus + streakBonus + rankUp;
}

export function rollDrop(): CosmeticTier {
  const roll = Math.random();
  let cumulative = 0;

  for (const [tier, rate] of Object.entries(TIER_DROP_RATES)) {
    cumulative += rate;
    if (roll < cumulative) {
      return tier as CosmeticTier;
    }
  }

  return "Common";
}

export function getCosmeticById(id: string): CosmeticCatalogItem | undefined {
  return CATALOG.find((c) => c.id === id);
}

export function getCosmeticsByTier(tier: CosmeticTier): CosmeticCatalogItem[] {
  return CATALOG.filter((c) => c.tier === tier);
}

export function canPurchase(
  inventory: PlayerInventory,
  cosmeticId: string,
  currency: Currency,
): boolean {
  const cosmetic = getCosmeticById(cosmeticId);
  if (!cosmetic) return false;
  if (inventory.ownedCosmetics.includes(cosmeticId)) return false;

  const cost =
    currency === "fragments" ? cosmetic.fragmentCost : cosmetic.premiumCost;
  const balance =
    currency === "fragments"
      ? inventory.wallet.fragments
      : inventory.wallet.premium;

  return balance >= cost;
}

export function simulatePurchase(
  inventory: ClientInventory,
  cosmeticId: string,
  currency: Currency,
): { success: boolean; error?: string } {
  const cosmetic = getCosmeticById(cosmeticId);
  if (!cosmetic) {
    return { success: false, error: "Cosmetic not found" };
  }

  if (inventory.hasCosmetic(cosmeticId)) {
    return { success: false, error: "Already owned" };
  }

  const cost =
    currency === "fragments" ? cosmetic.fragmentCost : cosmetic.premiumCost;

  if (!inventory.wallet.canAfford(currency, cost)) {
    return { success: false, error: "Insufficient funds" };
  }

  const spent =
    currency === "fragments"
      ? inventory.wallet.spendFragments(cost)
      : inventory.wallet.spendPremium(cost);

  if (spent) {
    inventory.addCosmetic(cosmeticId);
    return { success: true };
  }

  return { success: false, error: "Purchase failed" };
}

export function formatCurrency(amount: number, currency: Currency): string {
  if (currency === "premium") {
    return `${amount} 💎`;
  }
  return `${amount.toLocaleString()} 🌟`;
}

export function getTierColor(tier: CosmeticTier): string {
  const colors: Record<CosmeticTier, string> = {
    Common: "#9ca3af",
    Uncommon: "#22c55e",
    Rare: "#3b82f6",
    Epic: "#a855f7",
    Legendary: "#f59e0b",
  };
  return colors[tier];
}

