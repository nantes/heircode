export type Tier = "F" | "D" | "C" | "B" | "A" | "S";
export type MatchResult = "win" | "loss";

export type {
  OnlineStatus,
  PlayerProfile,
  FriendRequest,
  Clan,
} from "./social";

export type { CosmeticTier, Cosmetic } from "./economy";

export type {
  EntityState,
  Buff,
  GameState,
  ActionType,
  Action,
  GameMessage,
  ShapeType,
} from "./messages";

export class RankedClient {
  private lp: number = 0;
  private tier: Tier = "F";
  private division: number = 1;
  private wins: number = 0;
  private losses: number = 0;

  constructor() {
    this.lp = 0;
    this.tier = "F";
    this.division = 1;
    this.wins = 0;
    this.losses = 0;
  }

  getLP(): number {
    return this.lp;
  }

  getTier(): Tier {
    return this.tier;
  }

  getDivision(): number {
    return this.division;
  }

  getFormattedRank(): string {
    const tierChar = this.tier;
    const divStr =
      this.division === 1 ? "I" : this.division === 2 ? "II" : "III";
    return `${tierChar}${divStr}`;
  }

  getWinRate(): number {
    const total = this.wins + this.losses;
    if (total === 0) return 0.5;
    return this.wins / total;
  }

  getRankProgress(): number {
    const tierStarts: Record<Tier, number> = {
      F: 0,
      D: 200,
      C: 400,
      B: 800,
      A: 1400,
      S: 2200,
    };
    const tierEnds: Record<Tier, number> = {
      F: 200,
      D: 400,
      C: 800,
      B: 1400,
      A: 2200,
      S: 3200,
    };
    const start = tierStarts[this.tier];
    const end = tierEnds[this.tier];
    return ((this.lp - start) / (end - start)) * 100;
  }

  simulateMatch(result: MatchResult, opponentTier: Tier): number {
    const tierValues: Record<Tier, number> = {
      F: 1,
      D: 2,
      C: 3,
      B: 4,
      A: 5,
      S: 6,
    };

    const selfValue = tierValues[this.tier];
    const opponentValue = tierValues[opponentTier];

    let lpChange: number;
    if (selfValue < opponentValue) {
      lpChange = result === "win" ? 35 : -5;
    } else if (selfValue > opponentValue + 1) {
      lpChange = result === "win" ? 15 : -25;
    } else {
      lpChange = result === "win" ? 25 : -15;
    }

    this.lp = Math.max(0, this.lp + lpChange);
    this.updateTierAndDivision();

    if (result === "win") {
      this.wins++;
    } else {
      this.losses++;
    }

    return lpChange;
  }

  private updateTierAndDivision(): void {
    if (this.lp < 200) {
      this.tier = "F";
    } else if (this.lp < 400) {
      this.tier = "D";
    } else if (this.lp < 800) {
      this.tier = "C";
    } else if (this.lp < 1400) {
      this.tier = "B";
    } else if (this.lp < 2200) {
      this.tier = "A";
    } else {
      this.tier = "S";
    }

    this.updateDivision();
  }

  private updateDivision(): void {
    const tierRanges: Record<Tier, { start: number; size: number }> = {
      F: { start: 0, size: 67 },
      D: { start: 200, size: 67 },
      C: { start: 400, size: 134 },
      B: { start: 800, size: 200 },
      A: { start: 1400, size: 267 },
      S: { start: 2200, size: 1000 },
    };

    const range = tierRanges[this.tier];
    const position = this.lp - range.start;
    this.division = Math.min(3, Math.floor(position / range.size) + 1);
  }
}

export function calculateLPChange(
  result: MatchResult,
  performance: "higher" | "similar" | "lower",
): number {
  if (result === "win") {
    switch (performance) {
      case "higher":
        return 35;
      case "similar":
        return 25;
      case "lower":
        return 15;
    }
  } else {
    switch (performance) {
      case "higher":
        return -5;
      case "similar":
        return -15;
      case "lower":
        return -25;
    }
  }
}

export function getTierFromLP(lp: number): Tier {
  if (lp < 200) return "F";
  if (lp < 400) return "D";
  if (lp < 800) return "C";
  if (lp < 1400) return "B";
  if (lp < 2200) return "A";
  return "S";
}

export function getTierColor(tier: Tier): string {
  const colors: Record<Tier, string> = {
    S: "#FFD700",
    A: "#9B59B6",
    B: "#3498DB",
    C: "#2ECC71",
    D: "#E67E22",
    F: "#95A5A6",
  };
  return colors[tier];
}

