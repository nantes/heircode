export const ShapeType = {
  Triangle: "triangle",
  Square: "square",
  Circle: "circle",
} as const;

export type ShapeTypeValue = (typeof ShapeType)[keyof typeof ShapeType];

export const SkillType = {
  FiloEstocada: "filo_estocada",
  FiloTorbellino: "filo_torbellino",
  PlacaFortaleza: "placa_fortaleza",
  PlacaPulso: "placa_pulso",
  OrbeSingularidad: "orbe_singularidad",
  OrbeTeleport: "orbe_teleport",
} as const;

export type SkillTypeValue = (typeof SkillType)[keyof typeof SkillType];

export interface SkillInfo {
  type: SkillTypeValue;
  name: string;
  apCost: number;
  range: number;
  cooldown: number;
  description: string;
  key: string;
}

export const SKILLS: Record<
  ShapeTypeValue,
  { q: SkillInfo; e: SkillInfo; passive: string }
> = {
  [ShapeType.Triangle]: {
    q: {
      type: SkillType.FiloEstocada,
      name: "Estocada",
      apCost: 2,
      range: 1,
      cooldown: 2,
      description: "35 damage, pushback 1 tile. +20% damage vs low HP enemies.",
      key: "Q",
    },
    e: {
      type: SkillType.FiloTorbellino,
      name: "Torbellino",
      apCost: 3,
      range: 1,
      cooldown: 3,
      description: "25 damage to ALL adjacent enemies. 360° attack.",
      key: "E",
    },
    passive: "+20% damage vs enemies below 50% HP",
  },
  [ShapeType.Square]: {
    q: {
      type: SkillType.PlacaFortaleza,
      name: "Fortaleza",
      apCost: 2,
      range: 0,
      cooldown: 3,
      description: "+50% defense for 2 turns. Self-cast.",
      key: "Q",
    },
    e: {
      type: SkillType.PlacaPulso,
      name: "Pulso",
      apCost: 3,
      range: 2,
      cooldown: 3,
      description: "20 damage, knockback, AoE to adjacent tiles.",
      key: "E",
    },
    passive: "Takes 20% less damage (passive)",
  },
  [ShapeType.Circle]: {
    q: {
      type: SkillType.OrbeSingularidad,
      name: "Singularidad",
      apCost: 3,
      range: 3,
      cooldown: 4,
      description: "40 damage, pulls enemy 2 tiles closer.",
      key: "Q",
    },
    e: {
      type: SkillType.OrbeTeleport,
      name: "Teleport",
      apCost: 2,
      range: 4,
      cooldown: 3,
      description: "Swap positions with target within 4 tiles.",
      key: "E",
    },
    passive: "+1 AP at start of each turn",
  },
};

export function canUseSkill(
  ap: number,
  skillInfo: SkillInfo,
  currentCooldown: number,
): boolean {
  return ap >= skillInfo.apCost && currentCooldown <= 0;
}

export function getSkillRange(type: SkillTypeValue): number {
  const skill = Object.values(SKILLS)
    .flatMap((s) => [s.q, s.e])
    .find((s) => s.type === type);
  return skill?.range ?? 1;
}

export function getSkillAPCost(type: SkillTypeValue): number {
  const skill = Object.values(SKILLS)
    .flatMap((s) => [s.q, s.e])
    .find((s) => s.type === type);
  return skill?.apCost ?? 2;
}

