/**
 * Synthetic avatar compositor (art direction v1, approved via Main 2026-12-01):
 * silhouette = archetype (genes), accent = class, glow = energy.
 * Pure-data scene graph (`composeSyntheticAvatar`) + a thin Canvas2D renderer,
 * so the composition is deterministic and unit-testable without a canvas.
 * Presentation only: never touches rules, engine, Glicko or matchmaking.
 * Part paths are provisional (ported from the Estudio's approved mockups);
 * final hand-drawn parts swap in per layer without changing this system
 * (loader/registry in syntheticParts.ts, behind the same arenaSynth flag).
 */

import { syntheticPart, type SyntheticPartDef } from "./syntheticParts";

export type AvatarOp =
  | { kind: "ellipse"; cx: number; cy: number; rx: number; ry: number; fill: string; alpha?: number }
  | { kind: "circle"; cx: number; cy: number; r: number; fill?: string; stroke?: string; lw?: number; alpha?: number }
  | { kind: "rect"; x: number; y: number; w: number; h: number; rx?: number; fill?: string; stroke?: string; lw?: number; alpha?: number }
  | { kind: "path"; d: string; fill?: string; stroke?: string; lw?: number; alpha?: number }
  | { kind: "line"; pts: [number, number][]; stroke: string; lw: number; alpha?: number }
  | { kind: "group"; ops: AvatarOp[]; cx?: number; cy?: number; scaleX?: number; scaleY?: number; rotateDeg?: number };

export interface SyntheticGenes {
  hp: number;
  speed: number;
  power: number;
  energy: number;
}

export interface SyntheticAvatarInput {
  id: string;
  /** Class identity: triangle=Filo, square=Placa, circle=Orbe (server shape_type). */
  shape: string;
  genes: SyntheticGenes;
  /** Class chip assigned and intact. Without it the accent drops to the dim "no chip" tone. */
  chipEquipped: boolean;
  mutation?: string | null;
  stage: "infant" | "adult";
  fatigue?: boolean;
  /** 0..2 visible wear decals (mapped from condition; max 3 per art direction). */
  damage?: number;
}

export type Archetype = "tanque" | "rapido" | "pegador" | "infante";

/* ---------- deterministic PRNG (FNV-1a -> mulberry32) ---------- */

function hashId(id: string): number {
  let h = 0x811c9dc5;
  for (let i = 0; i < id.length; i++) {
    h ^= id.charCodeAt(i);
    h = Math.imul(h, 0x01000193);
  }
  return h >>> 0;
}

function mulberry32(seed: number): () => number {
  let a = seed >>> 0;
  return () => {
    a |= 0;
    a = (a + 0x6d2b79f5) | 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

/* ---------- color helpers ---------- */

const CLASS_COLOR: Record<string, string> = {
  triangle: "#f5a524", // Filo amber
  square: "#38bdf8", // Placa cyan
  circle: "#c084fc", // Orbe violet
};
const NO_CHIP_COLOR = "#7dd3fc";
const CORE_INNER: Record<string, string> = {
  triangle: "#ffe9bd",
  square: "#bfeaff",
  circle: "#eedcff",
  none: "#d6f1ff",
};
const HULL_BASE = "#2b3240";
const HULL_SHADE = "#232a38";
const HULL_DEEP = "#1a1f2a";
const PANEL = "#3a4356";
const SCREEN = "#10141c";
const CRYSTAL = "#e8f4ff";
const CRYSTAL_EDGE = "#a5d8ff";
const COPPER = "#c98a4b";
const SCAR = "#0d0f14";

function hexToHsl(hex: string): [number, number, number] {
  const n = parseInt(hex.slice(1), 16);
  const r = ((n >> 16) & 255) / 255;
  const g = ((n >> 8) & 255) / 255;
  const b = (n & 255) / 255;
  const max = Math.max(r, g, b);
  const min = Math.min(r, g, b);
  const l = (max + min) / 2;
  if (max === min) return [0, 0, l];
  const d = max - min;
  const s = l > 0.5 ? d / (2 - max - min) : d / (max + min);
  let h = 0;
  if (max === r) h = ((g - b) / d + (g < b ? 6 : 0)) * 60;
  else if (max === g) h = ((b - r) / d + 2) * 60;
  else h = ((r - g) / d + 4) * 60;
  return [h, s, l];
}

function hslToHex(h: number, s: number, l: number): string {
  h = ((h % 360) + 360) % 360;
  const c = (1 - Math.abs(2 * l - 1)) * s;
  const x = c * (1 - Math.abs(((h / 60) % 2) - 1));
  const m = l - c / 2;
  let rgb: [number, number, number];
  if (h < 60) rgb = [c, x, 0];
  else if (h < 120) rgb = [x, c, 0];
  else if (h < 180) rgb = [0, c, x];
  else if (h < 240) rgb = [0, x, c];
  else if (h < 300) rgb = [x, 0, c];
  else rgb = [c, 0, x];
  const to = (v: number) => Math.round((v + m) * 255).toString(16).padStart(2, "0");
  return `#${to(rgb[0])}${to(rgb[1])}${to(rgb[2])}`;
}

/** Per-unit hue shift of the hull graphite, ±12° from the id seed (art direction). */
function hueShift(hex: string, deg: number): string {
  const [h, s, l] = hexToHsl(hex);
  return hslToHex(h + deg, s, l);
}

/* ---------- gene mapping (presentation-only anchors from server genetics: baseline 100/10/20/30) ---------- */

function norm(value: number, lo: number, hi: number): number {
  return Math.max(0, Math.min(1, (value - lo) / (hi - lo)));
}

export interface GeneDeform {
  hullMass: number; // 0.8–1.3
  legLength: number; // 0.7–1.4
  armSize: number; // 0.8–1.4
  coreGlow: number; // 0.5–1.5
}

export function geneDeform(g: SyntheticGenes): GeneDeform {
  return {
    hullMass: 0.8 + 0.5 * norm(g.hp, 60, 180),
    legLength: 0.7 + 0.7 * norm(g.speed, 6, 34),
    armSize: 0.8 + 0.6 * norm(g.power, 8, 32),
    coreGlow: 0.5 + 1.0 * norm(g.energy, 8, 38),
  };
}

/** Dominant gene picks the archetype; ties break by the id seed. Infants override. */
export function archetypeFor(input: Pick<SyntheticAvatarInput, "genes" | "stage" | "id">): Archetype {
  if (input.stage === "infant") return "infante";
  const nHp = norm(input.genes.hp, 60, 180);
  const nSpeed = norm(input.genes.speed, 6, 34);
  const nPower = norm(input.genes.power, 8, 32);
  const rand = mulberry32(hashId(input.id));
  const entries: [Archetype, number][] = [
    ["tanque", nHp],
    ["rapido", nSpeed],
    ["pegador", nPower],
  ];
  entries.sort((a, b) => b[1] - a[1] || rand() - 0.5);
  return entries[0][0];
}

/* ---------- part builders (provisional paths ported from the approved mockups) ---------- */

type Cx = {
  input: SyntheticAvatarInput;
  rand: () => number;
  accent: string;
  coreInner: string;
  hull: string;
  shade: string;
  deform: GeneDeform;
  archetype: Archetype;
};

/** A definitive part as a path op; color tokens resolve to compositor-owned colors (spec: the part adds no accents of its own). */
function partToOp(ctx: Cx, part: SyntheticPartDef, fallback: { fill?: string; stroke?: string; lw?: number }): AvatarOp {
  const resolve = (v: string | undefined): string | undefined =>
    v === "accent" ? ctx.accent : v === "coreInner" ? ctx.coreInner : v === "hull" ? ctx.hull : v === "shade" ? ctx.shade : v;
  return { kind: "path", d: part.d, fill: resolve(part.fill) ?? fallback.fill, stroke: resolve(part.stroke) ?? fallback.stroke, lw: part.lw ?? fallback.lw };
}

function headOps(ctx: Cx, x: number, y: number, w: number, h: number): AvatarOp[] {
  const { rand, coreInner } = ctx;
  const variant = Math.floor(rand() * 3); // 0 rect, 1 round-ish, 2 visor
  const rx = variant === 1 ? Math.min(4, h / 2) : variant === 2 ? 2 : 3;
  const headPart = syntheticPart("head", `head-${variant}`);
  const ops: AvatarOp[] = [headPart ? partToOp(ctx, headPart, { fill: SCREEN, stroke: PANEL, lw: 2 }) : { kind: "rect", x, y, w, h, rx, fill: SCREEN, stroke: PANEL, lw: 2 }];
  // Face glyph from the id: 2 dots plus an optional third element, stable per unit.
  const gy = y + h / 2;
  const dx = Math.max(3, w * 0.2);
  ops.push({ kind: "circle", cx: x + w / 2 - dx, cy: gy, r: 1.8, fill: coreInner });
  ops.push({ kind: "circle", cx: x + w / 2 + dx, cy: gy, r: 1.8, fill: coreInner });
  if (rand() > 0.5) {
    ops.push({ kind: "line", pts: [[x + w / 2, gy - 2], [x + w / 2, gy + 2]], stroke: coreInner, lw: 1.4 });
  }
  return ops;
}

const CORE_VARIANTS = ["orb", "ring", "prism", "cell"] as const;

function coreOps(ctx: Cx, cx: number, cy: number, r: number): AvatarOp[] {
  const glow = ctx.input.fatigue ? ctx.deform.coreGlow * 0.6 : ctx.deform.coreGlow;
  // Variant derives from the id hash (not the rand stream) so a registered part never shifts other layers.
  const corePart = syntheticPart("core", CORE_VARIANTS[hashId(`${ctx.input.id}:core`) % CORE_VARIANTS.length]);
  if (corePart) {
    const s = Math.max(0.6, Math.min(1.3, glow));
    const op = partToOp(ctx, corePart, { fill: HULL_DEEP, stroke: ctx.accent, lw: 2 });
    if (ctx.input.fatigue && op.kind === "path") op.alpha = 0.75;
    return [{ kind: "group", cx, cy, scaleX: s, scaleY: s, ops: [op] }];
  }
  return [
    { kind: "circle", cx, cy, r: r * Math.max(0.6, Math.min(1.3, glow)), fill: HULL_DEEP, stroke: ctx.accent, lw: 2, alpha: ctx.input.fatigue ? 0.75 : 1 },
    { kind: "circle", cx, cy, r: Math.max(1.2, r * 0.42 * glow), fill: ctx.coreInner, alpha: ctx.input.fatigue ? 0.6 : 1 },
  ];
}

/** Ops that belong to the energy core glow, for the pulsing overlay layer. */
function coreOverlayOps(ctx: Cx, cx: number, cy: number, r: number): AvatarOp[] {
  const glow = ctx.input.fatigue ? ctx.deform.coreGlow * 0.6 : ctx.deform.coreGlow;
  return [
    { kind: "circle", cx, cy, r: Math.max(1.2, r * 0.42 * glow), fill: ctx.coreInner, alpha: ctx.input.fatigue ? 0.6 : 1 },
    { kind: "circle", cx, cy, r: r * Math.max(0.7, Math.min(1.4, glow)) + 2, fill: ctx.accent, alpha: 0.18 },
  ];
}

function mutationOps(ctx: Cx, hullCx: number, hullCy: number): AvatarOp[] {
  const m = ctx.input.mutation;
  if (m === "AristasDeDiamante") {
    // Crystals break the silhouette (approved signature).
    const part = syntheticPart("mutation", "aristas-de-diamante");
    if (part) return [partToOp(ctx, part, { fill: CRYSTAL, stroke: CRYSTAL_EDGE, lw: 1.4 })];
    return [
      { kind: "path", d: `M${hullCx - 16} ${hullCy} L${hullCx - 28} ${hullCy - 8} L${hullCx - 18} ${hullCy + 6} Z`, fill: CRYSTAL, stroke: CRYSTAL_EDGE, lw: 1.4 },
      { kind: "path", d: `M${hullCx - 8} ${hullCy - 14} L${hullCx - 12} ${hullCy - 28} L${hullCx - 2} ${hullCy - 16} Z`, fill: CRYSTAL, stroke: CRYSTAL_EDGE, lw: 1.4 },
      { kind: "path", d: `M${hullCx + 16} ${hullCy} L${hullCx + 28} ${hullCy - 6} L${hullCx + 18} ${hullCy + 8} Z`, fill: CRYSTAL, stroke: CRYSTAL_EDGE, lw: 1.4 },
    ];
  }
  if (m === "Superconductor") {
    // Copper coil around the core.
    const part = syntheticPart("mutation", "superconductor");
    if (part) return [partToOp(ctx, part, { stroke: COPPER, lw: 2 })];
    return [
      { kind: "path", d: `M${hullCx - 13} ${hullCy + 4} A13 5 0 0 1 ${hullCx + 13} ${hullCy + 4}`, stroke: COPPER, lw: 2 },
      { kind: "path", d: `M${hullCx - 13} ${hullCy + 9} A13 5 0 0 1 ${hullCx + 13} ${hullCy + 9}`, stroke: COPPER, lw: 2 },
    ];
  }
  return [];
}

function damageOps(ctx: Cx, hullCx: number, hullCy: number): AvatarOp[] {
  const n = Math.max(0, Math.min(3, ctx.input.damage ?? 0));
  const decalIds = ["crack", "burn", "scar"] as const;
  const ops: AvatarOp[] = [];
  for (let i = 0; i < n; i++) {
    const ox = (ctx.rand() - 0.5) * 22;
    const oy = (ctx.rand() - 0.5) * 16;
    const part = syntheticPart("damage", decalIds[i % decalIds.length]);
    if (part) {
      ops.push(partToOp(ctx, part, { stroke: SCAR, lw: 1.8 }));
      continue;
    }
    ops.push({
      kind: "line",
      pts: [
        [hullCx + ox - 3, hullCy + oy - 3],
        [hullCx + ox, hullCy + oy + 1],
        [hullCx + ox + 3, hullCy + oy - 2],
      ],
      stroke: SCAR,
      lw: 1.8,
      alpha: 0.9,
    });
  }
  return ops;
}

function classAccessoryOps(ctx: Cx): AvatarOp[] {
  if (!ctx.input.chipEquipped) return [];
  const cls = ctx.input.shape;
  const accIds: Record<string, string> = { triangle: "filo", square: "placa", circle: "orbe" };
  const part = syntheticPart("class_accessory", accIds[cls] ?? "");
  if (part) return [partToOp(ctx, part, { fill: ctx.accent })];
  if (cls === "triangle") {
    // Filo: swept fins.
    return [
      { kind: "path", d: "M40 34 L26 24 L38 44 Z", fill: ctx.accent },
      { kind: "path", d: "M56 34 L70 24 L58 44 Z", fill: ctx.accent },
    ];
  }
  if (cls === "square") {
    // Placa: shield plates on the flanks.
    return [
      { kind: "path", d: "M12 52 L20 44 L24 58 L16 62 Z", fill: ctx.accent, alpha: 0.9 },
      { kind: "path", d: "M84 52 L76 44 L72 58 L80 62 Z", fill: ctx.accent, alpha: 0.9 },
    ];
  }
  if (cls === "circle") {
    // Orbe: orbital ring with a drone.
    return [
      { kind: "path", d: "M18 50 A30 10 0 0 0 78 50", stroke: ctx.accent, lw: 2, alpha: 0.85 },
      { kind: "path", d: "M78 50 A30 10 0 0 0 18 50", stroke: ctx.accent, lw: 2, alpha: 0.35 },
      { kind: "circle", cx: 78, cy: 50, r: 3, fill: ctx.accent },
    ];
  }
  return [];
}

const REAR_APPENDAGE_IDS = ["antenna-dot", "cable-tail", "antenna-straight", "fin"] as const;

function rearAppendageOps(ctx: Cx): AvatarOp[] {
  const v = Math.floor(ctx.rand() * 4);
  const part = syntheticPart("rear_appendage", REAR_APPENDAGE_IDS[v]);
  if (part) return [partToOp(ctx, part, { stroke: PANEL, lw: 2 })];
  if (v === 0) return [{ kind: "line", pts: [[54, 14], [61, 6]], stroke: PANEL, lw: 2 }, { kind: "circle", cx: 62, cy: 5, r: 1.6, fill: ctx.accent }];
  if (v === 1) return [{ kind: "path", d: "M30 60 C22 66 20 74 26 80", stroke: PANEL, lw: 2 }];
  if (v === 2) return [{ kind: "path", d: "M48 16 L48 8", stroke: PANEL, lw: 2 }, { kind: "circle", cx: 48, cy: 7, r: 1.4, fill: ctx.coreInner }];
  return [];
}

function legOps(ctx: Cx, kind: "short" | "long" | "quad"): AvatarOp[] {
  const len = ctx.input.fatigue ? ctx.deform.legLength * 0.9 : ctx.deform.legLength;
  const g = (ops: AvatarOp[], cx: number, cy: number): AvatarOp => ({ kind: "group", ops, cx, cy, scaleY: len, scaleX: 1 });
  const part = syntheticPart("legs", kind);
  if (part) {
    const [ax, ay] = part.anchors?.leg_anchor ?? (kind === "long" ? [48, 62] : [48, 68]);
    return [g([partToOp(ctx, part, { stroke: PANEL, lw: 4 })], ax, ay)];
  }
  if (kind === "short") {
    return [g([
      { kind: "path", d: "M28 68 v10 h10 v-10", fill: ctx.shade, stroke: PANEL, lw: 2 },
      { kind: "path", d: "M58 68 v10 h10 v-10", fill: ctx.shade, stroke: PANEL, lw: 2 },
    ], 48, 68)];
  }
  if (kind === "quad") {
    return [g([
      { kind: "line", pts: [[32, 66], [28, 84]], stroke: PANEL, lw: 4 },
      { kind: "line", pts: [[44, 68], [42, 84]], stroke: PANEL, lw: 4 },
      { kind: "line", pts: [[56, 68], [58, 84]], stroke: PANEL, lw: 4 },
      { kind: "line", pts: [[66, 66], [70, 84]], stroke: PANEL, lw: 4 },
    ], 48, 68)];
  }
  return [g([
    { kind: "line", pts: [[44, 62], [40, 86]], stroke: PANEL, lw: 4 },
    { kind: "line", pts: [[52, 62], [56, 86]], stroke: PANEL, lw: 4 },
    { kind: "line", pts: [[40, 86], [34, 86]], stroke: ctx.accent, lw: 3 },
    { kind: "line", pts: [[56, 86], [62, 86]], stroke: ctx.accent, lw: 3 },
  ], 48, 62)];
}

interface BodyOps {
  hull: AvatarOp[];
  coreAt: [number, number, number];
  headAt: [number, number, number, number];
  legs: AvatarOp[];
  /** Definitive part anchor (spec: hull_center); provisional hulls deform around (48, 68). */
  hullAnchor?: [number, number];
}

function hullPart(ctx: Cx, archetype: Archetype): SyntheticPartDef | null {
  // Form from the id hash (not the rand stream) so a registered part never shifts other layers.
  const form = hashId(`${ctx.input.id}:hull`) % 6;
  return syntheticPart("hull", `${archetype}-${form}`);
}

function tanqueBody(ctx: Cx): BodyOps {
  const part = hullPart(ctx, "tanque");
  if (part) {
    return {
      hull: [partToOp(ctx, part, { fill: ctx.hull, stroke: PANEL, lw: 2 })],
      coreAt: [48, 60, 6],
      headAt: [38, 22, 20, 15],
      legs: legOps(ctx, "short"),
      hullAnchor: part.anchors?.hull_center,
    };
  }
  return {
    hull: [
      { kind: "path", d: "M18 70 L24 50 L72 50 L78 70 Z", fill: HULL_DEEP },
      { kind: "path", d: "M16 68 L23 46 L73 46 L80 68 Z", fill: ctx.hull, stroke: PANEL, lw: 2 },
      { kind: "path", d: "M23 46 L30 36 L66 36 L73 46 Z", fill: ctx.shade, stroke: PANEL, lw: 2 },
      { kind: "rect", x: 30, y: 52, w: 36, h: 9, rx: 2, fill: PANEL },
      { kind: "rect", x: 30, y: 52, w: 36, h: 3, rx: 1.5, fill: ctx.accent, alpha: 0.85 },
    ],
    coreAt: [48, 60, 6],
    headAt: [38, 22, 20, 15],
    legs: legOps(ctx, "short"),
  };
}

function rapidoBody(ctx: Cx): BodyOps {
  const part = hullPart(ctx, "rapido");
  if (part) {
    return {
      hull: [partToOp(ctx, part, { fill: ctx.hull, stroke: PANEL, lw: 2 })],
      coreAt: [48, 46, 5],
      headAt: [42, 12, 12, 10],
      legs: legOps(ctx, "long"),
      hullAnchor: part.anchors?.hull_center,
    };
  }
  return {
    hull: [
      { kind: "path", d: "M40 30 L48 20 L56 30 L54 62 L42 62 Z", fill: ctx.hull, stroke: PANEL, lw: 2 },
      { kind: "path", d: "M48 20 L50 62 L54 62 L56 30 Z", fill: ctx.shade, alpha: 0.8 },
    ],
    coreAt: [48, 46, 5],
    headAt: [42, 12, 12, 10],
    legs: legOps(ctx, "long"),
  };
}

function pegadorBody(ctx: Cx): BodyOps {
  const part = hullPart(ctx, "pegador");
  if (part) {
    return {
      hull: [partToOp(ctx, part, { fill: ctx.hull, stroke: PANEL, lw: 2 })],
      coreAt: [48, 54, 4.6],
      headAt: [52, 26, 13, 11],
      legs: legOps(ctx, "long"),
      hullAnchor: part.anchors?.hull_center,
    };
  }
  return {
    hull: [
      { kind: "path", d: "M34 44 L58 38 L62 62 L40 68 Z", fill: ctx.hull, stroke: PANEL, lw: 2 },
      { kind: "path", d: "M58 38 L62 62 L66 58 L62 36 Z", fill: ctx.shade, alpha: 0.8 },
    ],
    coreAt: [48, 54, 4.6],
    headAt: [52, 26, 13, 11],
    legs: legOps(ctx, "long"),
  };
}

function armOps(ctx: Cx): AvatarOp[] {
  const s = ctx.deform.armSize;
  if (ctx.archetype === "pegador") {
    const part = syntheticPart("arms", "cannon");
    if (part) {
      const [ax, ay] = part.anchors?.arm_anchor ?? [58, 47];
      return [{ kind: "group", cx: ax, cy: ay, scaleX: s, scaleY: s, ops: [partToOp(ctx, part, { fill: PANEL, stroke: HULL_DEEP, lw: 1.5 })] }];
    }
    return [{
      kind: "group", cx: 58, cy: 47, scaleX: s, scaleY: s, ops: [
        { kind: "path", d: "M58 44 L82 40 L84 50 L60 54 Z", fill: PANEL, stroke: HULL_DEEP, lw: 1.5 },
        { kind: "rect", x: 80, y: 41, w: 8, h: 7, rx: 1, fill: ctx.accent },
        { kind: "path", d: "M36 52 L26 60 L30 66 L40 58 Z", fill: ctx.shade, stroke: PANEL, lw: 2 },
      ],
    }];
  }
  if (s > 1.15) {
    const part = syntheticPart("arms", "arms");
    if (part) {
      const [ax, ay] = part.anchors?.arm_anchor ?? [48, 55];
      return [{ kind: "group", cx: ax, cy: ay, scaleX: s, scaleY: s, ops: [partToOp(ctx, part, { fill: ctx.shade, stroke: PANEL, lw: 2 })] }];
    }
    return [{
      kind: "group", cx: 48, cy: 55, scaleX: s, scaleY: s, ops: [
        { kind: "path", d: "M34 50 L26 58 L30 64 L40 56 Z", fill: ctx.shade, stroke: PANEL, lw: 2 },
        { kind: "path", d: "M62 50 L70 58 L66 64 L56 56 Z", fill: ctx.shade, stroke: PANEL, lw: 2 },
      ],
    }];
  }
  return [];
}

function infantOps(ctx: Cx): AvatarOp[] {
  const cradlePart = syntheticPart("legs", "cradle");
  const bodyPart = hullPart(ctx, "infante");
  return [
    { kind: "ellipse", cx: 48, cy: 84, rx: 14, ry: 3.4, fill: "#000", alpha: 0.4 },
    // Cradle.
    ...(cradlePart
      ? [partToOp(ctx, cradlePart, { stroke: PANEL, lw: 2.4 })]
      : [
          { kind: "line", pts: [[30, 78], [66, 78]], stroke: PANEL, lw: 2.4, alpha: 0.8 } as AvatarOp,
          { kind: "line", pts: [[34, 78], [34, 72]], stroke: PANEL, lw: 2.4, alpha: 0.8 } as AvatarOp,
          { kind: "line", pts: [[62, 78], [62, 72]], stroke: PANEL, lw: 2.4, alpha: 0.8 } as AvatarOp,
        ]),
    // Round little body.
    ...(bodyPart
      ? [partToOp(ctx, bodyPart, { fill: ctx.hull, stroke: PANEL, lw: 2 })]
      : [
          { kind: "circle", cx: 48, cy: 62, r: 15, fill: ctx.hull, stroke: PANEL, lw: 2 } as AvatarOp,
          { kind: "path", d: "M57 51 a15 15 0 0 1 4 16 l-5 -3 a10 10 0 0 0 -3 -11 Z", fill: ctx.shade, alpha: 0.8 } as AvatarOp,
        ]),
    // Dim core.
    { kind: "circle", cx: 48, cy: 64, r: 4, fill: "#22303a", stroke: ctx.accent, lw: 1.6, alpha: 0.9 },
    { kind: "circle", cx: 48, cy: 64, r: 1.4, fill: ctx.coreInner, alpha: 0.85 },
    // Big head-screen with antenna.
    { kind: "rect", x: 38, y: 30, w: 20, h: 15, rx: 4, fill: SCREEN, stroke: PANEL, lw: 2 },
    { kind: "circle", cx: 44, cy: 37, r: 2.2, fill: ctx.coreInner },
    { kind: "circle", cx: 52, cy: 37, r: 2.2, fill: ctx.coreInner },
    { kind: "line", pts: [[48, 30], [48, 25]], stroke: PANEL, lw: 2 },
    { kind: "circle", cx: 48, cy: 23, r: 2, fill: ctx.accent, alpha: 0.8 },
    // Little legs.
    { kind: "line", pts: [[42, 75], [42, 81]], stroke: PANEL, lw: 3.4 },
    { kind: "line", pts: [[54, 75], [54, 81]], stroke: PANEL, lw: 3.4 },
  ];
}

/* ---------- the compositor ---------- */

export function composeSyntheticAvatar(input: SyntheticAvatarInput, opts?: { coreOnly?: boolean }): AvatarOp[] {
  const rand = mulberry32(hashId(`meow-synth:${input.id}`));
  const chip = input.chipEquipped;
  const accent = chip ? (CLASS_COLOR[input.shape] ?? NO_CHIP_COLOR) : NO_CHIP_COLOR;
  const coreInner = chip ? (CORE_INNER[input.shape] ?? CORE_INNER.none) : CORE_INNER.none;
  const shift = rand() * 24 - 12;
  const ctx: Cx = {
    input,
    rand,
    accent,
    coreInner,
    hull: hueShift(HULL_BASE, shift),
    shade: hueShift(HULL_SHADE, shift),
    deform: geneDeform(input.genes),
    archetype: archetypeFor(input),
  };

  if (ctx.archetype === "infante") {
    const all = infantOps(ctx);
    return opts?.coreOnly ? all.filter((o) => o.kind === "circle" && o.cx === 48 && o.cy === 64) : all;
  }

  const body = ctx.archetype === "tanque" ? tanqueBody(ctx) : ctx.archetype === "rapido" ? rapidoBody(ctx) : pegadorBody(ctx);
  const [coreCx, coreCy, coreR] = body.coreAt;

  if (opts?.coreOnly) return coreOverlayOps(ctx, coreCx, coreCy, coreR);

  const ops: AvatarOp[] = [];
  // 0 ground shadow.
  ops.push({ kind: "ellipse", cx: 48, cy: ctx.archetype === "tanque" ? 86 : 87, rx: ctx.archetype === "tanque" ? 26 : 16, ry: ctx.archetype === "tanque" ? 5 : 4, fill: "#000", alpha: 0.4 });
  // 1 rear appendage.
  ops.push(...rearAppendageOps(ctx));
  // 2 legs.
  ops.push(...body.legs);
  // 3 hull (gene-deformed mass; definitive parts deform around their declared hull_center).
  const [hax, hay] = body.hullAnchor ?? [48, 68];
  ops.push({ kind: "group", cx: hax, cy: hay, scaleX: ctx.deform.hullMass, scaleY: 1, ops: body.hull });
  // 4 core.
  ops.push(...coreOps(ctx, coreCx, coreCy, coreR));
  // 5 arms.
  ops.push(...armOps(ctx));
  // 6 head-screen (fatigue = posture, not an asset).
  const [hx, hy, hw, hh] = body.headAt;
  const head = headOps(ctx, hx, hy, hw, hh);
  if (input.fatigue) ops.push({ kind: "group", cx: hx + hw / 2, cy: hy + hh, rotateDeg: -6, ops: head });
  else ops.push(...head);
  // 7 class accessory (chip equipped only).
  ops.push(...classAccessoryOps(ctx));
  // 8 mutation signature.
  ops.push(...mutationOps(ctx, 48, 52));
  // 9 damage decals.
  ops.push(...damageOps(ctx, 48, 54));
  return ops;
}

/* ---------- canvas renderer (browser only; tests target the pure scene) ---------- */

function renderOps(ctx2d: CanvasRenderingContext2D, ops: AvatarOp[]): void {
  for (const op of ops) {
    ctx2d.save();
    if ("alpha" in op && op.alpha !== undefined) ctx2d.globalAlpha = op.alpha;
    switch (op.kind) {
      case "ellipse":
        ctx2d.beginPath();
        ctx2d.ellipse(op.cx, op.cy, op.rx, op.ry, 0, 0, Math.PI * 2);
        if (op.fill && op.fill !== "none") { ctx2d.fillStyle = op.fill; ctx2d.fill(); }
        break;
      case "circle":
        ctx2d.beginPath();
        ctx2d.arc(op.cx, op.cy, op.r, 0, Math.PI * 2);
        if (op.fill) { ctx2d.fillStyle = op.fill; ctx2d.fill(); }
        if (op.stroke) { ctx2d.strokeStyle = op.stroke; ctx2d.lineWidth = op.lw ?? 1; ctx2d.stroke(); }
        break;
      case "rect":
        ctx2d.beginPath();
        if (op.rx) ctx2d.roundRect(op.x, op.y, op.w, op.h, op.rx);
        else ctx2d.rect(op.x, op.y, op.w, op.h);
        if (op.fill) { ctx2d.fillStyle = op.fill; ctx2d.fill(); }
        if (op.stroke) { ctx2d.strokeStyle = op.stroke; ctx2d.lineWidth = op.lw ?? 1; ctx2d.stroke(); }
        break;
      case "path": {
        const p = new Path2D(op.d);
        if (op.fill) { ctx2d.fillStyle = op.fill; ctx2d.fill(p); }
        if (op.stroke) { ctx2d.strokeStyle = op.stroke; ctx2d.lineWidth = op.lw ?? 1; ctx2d.stroke(p); }
        break;
      }
      case "line":
        ctx2d.beginPath();
        op.pts.forEach(([x, y], i) => (i === 0 ? ctx2d.moveTo(x, y) : ctx2d.lineTo(x, y)));
        ctx2d.strokeStyle = op.stroke;
        ctx2d.lineWidth = op.lw;
        ctx2d.lineCap = "round";
        ctx2d.stroke();
        break;
      case "group":
        ctx2d.translate(op.cx ?? 0, op.cy ?? 0);
        if (op.rotateDeg) ctx2d.rotate((op.rotateDeg * Math.PI) / 180);
        ctx2d.scale(op.scaleX ?? 1, op.scaleY ?? 1);
        ctx2d.translate(-(op.cx ?? 0), -(op.cy ?? 0));
        renderOps(ctx2d, op.ops);
        break;
    }
    ctx2d.restore();
  }
}

const canvasCache = new Map<string, string>();

function canonical(input: SyntheticAvatarInput): string {
  return JSON.stringify([
    input.id,
    input.shape,
    input.genes.hp,
    input.genes.speed,
    input.genes.power,
    input.genes.energy,
    input.chipEquipped ? 1 : 0,
    input.mutation ?? "",
    input.stage,
    input.fatigue ? 1 : 0,
    input.damage ?? 0,
  ]);
}

/** Cached data URL for the composed avatar. Same input -> same image, on every client. */
export function syntheticAvatarDataUrl(input: SyntheticAvatarInput, size = 96, opts?: { coreOnly?: boolean }): string {
  const key = `${canonical(input)}|${size}|${opts?.coreOnly ? "core" : "full"}`;
  const hit = canvasCache.get(key);
  if (hit) return hit;
  const canvas = document.createElement("canvas");
  canvas.width = size;
  canvas.height = size;
  const ctx2d = canvas.getContext("2d");
  if (!ctx2d) return "";
  ctx2d.scale(size / 96, size / 96);
  renderOps(ctx2d, composeSyntheticAvatar(input, opts));
  const url = canvas.toDataURL("image/png");
  if (canvasCache.size > 500) canvasCache.clear();
  canvasCache.set(key, url);
  return url;
}

/** Test hook: cache size. */
export function syntheticAvatarCacheSize(): number {
  return canvasCache.size;
}

/* ---------- atlas baking (combat optimization: bake active units once per scene load) ---------- */

export interface AtlasFrame {
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface SyntheticAtlasLayout {
  cell: number;
  columns: number;
  rows: number;
  width: number;
  height: number;
  frames: Map<string, number>;
}

/** Grid layout for N units; deterministic (input order). Pure: testable without canvas. */
export function syntheticAtlasLayout(ids: string[], cell = 96): SyntheticAtlasLayout {
  const n = Math.max(1, ids.length);
  const columns = Math.min(n, Math.max(1, Math.ceil(Math.sqrt(n))));
  const rows = Math.ceil(n / columns);
  const frames = new Map<string, number>();
  ids.forEach((id, i) => frames.set(id, i));
  return { cell, columns, rows, width: columns * cell, height: rows * cell, frames };
}

export function syntheticAtlasFrame(layout: SyntheticAtlasLayout, id: string): AtlasFrame | null {
  const i = layout.frames.get(id);
  if (i === undefined) return null;
  return { x: (i % layout.columns) * layout.cell, y: Math.floor(i / layout.columns) * layout.cell, w: layout.cell, h: layout.cell };
}

/** Bake the active units into one canvas (browser). Same compositor, atlas output. */
export function bakeSyntheticAtlas(units: SyntheticAvatarInput[], cell = 96, opts?: { coreOnly?: boolean }): { canvas: HTMLCanvasElement; layout: SyntheticAtlasLayout } {
  const layout = syntheticAtlasLayout(units.map((u) => u.id), cell);
  const canvas = document.createElement("canvas");
  canvas.width = layout.width;
  canvas.height = layout.height;
  const ctx2d = canvas.getContext("2d");
  if (ctx2d) {
    ctx2d.scale(cell / 96, cell / 96);
    for (const u of units) {
      const frame = syntheticAtlasFrame(layout, u.id);
      if (!frame) continue;
      ctx2d.save();
      ctx2d.translate(frame.x * (96 / cell), frame.y * (96 / cell));
      renderOps(ctx2d, composeSyntheticAvatar(u, opts));
      ctx2d.restore();
    }
  }
  return { canvas, layout };
}

/**
 * Register a baked atlas in a Phaser scene: one texture, one frame per unit id.
 * The arena swap (entities using their frame) is a separate approved-later decision.
 */
export function registerSyntheticAtlas(
  scene: { textures: { addCanvas: (key: string, canvas: HTMLCanvasElement) => unknown; get: (key: string) => { add: (name: string, index: number, x: number, y: number, w: number, h: number) => void } } },
  key: string,
  units: SyntheticAvatarInput[],
  cell = 96,
): SyntheticAtlasLayout {
  const { canvas, layout } = bakeSyntheticAtlas(units, cell);
  scene.textures.addCanvas(key, canvas);
  const texture = scene.textures.get(key);
  for (const id of layout.frames.keys()) {
    const f = syntheticAtlasFrame(layout, id)!;
    texture.add(`unit-${id}`, 0, f.x, f.y, f.w, f.h);
  }
  return layout;
}

/* ---------- DOM element with idle bob + core pulse (approved first-delivery animation) ---------- */

let cssInjected = false;
function injectCss(): void {
  if (cssInjected || typeof document === "undefined") return;
  cssInjected = true;
  const style = document.createElement("style");
  style.textContent = `
@keyframes meow-synth-bob{0%,100%{transform:translateY(0)}50%{transform:translateY(-2px)}}
@keyframes meow-synth-pulse{0%,100%{opacity:.55}50%{opacity:1}}
.meow-synth-avatar{position:relative;display:inline-block;flex-shrink:0}
.meow-synth-avatar img{position:absolute;inset:0;width:100%;height:100%;image-rendering:auto;pointer-events:none}
.meow-synth-avatar .meow-synth-body{animation:meow-synth-bob 3.2s ease-in-out infinite}
.meow-synth-avatar .meow-synth-core{animation:meow-synth-pulse 2.4s ease-in-out infinite}
@media (prefers-reduced-motion:reduce){.meow-synth-avatar img{animation:none}}
`;
  document.head.append(style);
}

/** DOM element: composed body (idle bob) + core overlay (glow pulse). Size in CSS px. */
export function syntheticAvatarElement(input: SyntheticAvatarInput, size = 64): HTMLElement {
  injectCss();
  const wrap = document.createElement("span");
  wrap.className = "meow-synth-avatar";
  wrap.style.width = `${size}px`;
  wrap.style.height = `${size}px`;
  wrap.setAttribute("aria-hidden", "true");
  const body = document.createElement("img");
  body.className = "meow-synth-body";
  body.alt = "";
  body.src = syntheticAvatarDataUrl(input, size * 2);
  const core = document.createElement("img");
  core.className = "meow-synth-core";
  core.alt = "";
  core.src = syntheticAvatarDataUrl(input, size * 2, { coreOnly: true });
  wrap.append(body, core);
  return wrap;
}
