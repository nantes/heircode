/**
 * Final-parts integration pipeline (spec v1, /downloads/meow-sinteticos-spec-partes-v1.md).
 *
 * The Estudio delivers definitive parts as a JSON bundle: SVG path data on the
 * shared 96x96 grid plus named anchors per part. This module validates a bundle
 * against the spec contract, registers its parts per layer, and lets the
 * compositor swap a definitive part in for its provisional one, layer by layer,
 * with zero code changes per delivery.
 *
 * Everything is gated behind the SAME flag as the arena swap (`?arenaSynth=1`
 * / localStorage meow.arenaSynth=1): with the flag OFF, or with no parts
 * registered, the compositor's output is byte-identical to today.
 *
 * Part-id convention (the Estudio names parts accordingly):
 *   rear_appendage: antenna-dot | cable-tail | antenna-straight | fin
 *   legs:           short | long | quad | treads | wheel | float | cradle
 *   hull:           <archetype>-<form 0..5>   (tanque|rapido|pegador|infante)
 *   core:           orb | ring | prism | cell
 *   arms:           cannon | arms | pincers
 *   head:           head-0 | head-1 | head-2
 *   face_glyph:     glyph-0 .. glyph-7   (layer accepted; hook lands with lote C)
 *   class_accessory: filo | placa | orbe
 *   mutation:       aristas-de-diamante | superconductor
 *   damage:         crack | burn | scar
 *   paint:          panel-lines | unit-number (accepted; hook lands with lote C)
 *
 * A part's `fill`/`stroke` may be a literal hex or one of the compositor-owned
 * tokens "accent" | "coreInner" | "hull" | "shade" (class accent and hue shift
 * stay compositor-owned, per spec rule "la parte no agrega acentos propios").
 */

export type PartLayer =
  | "rear_appendage"
  | "legs"
  | "hull"
  | "core"
  | "arms"
  | "head"
  | "face_glyph"
  | "class_accessory"
  | "mutation"
  | "damage"
  | "paint";

export interface PartAnchors {
  hull_center?: [number, number];
  core_at?: [number, number, number];
  head_pivot?: [number, number];
  leg_anchor?: [number, number];
  arm_anchor?: [number, number];
  shadow_rx?: number;
  mutation_zones?: [number, number][];
  damage_zones?: [number, number][];
  accent_tips?: [number, number][];
}

export interface SyntheticPartDef {
  layer: PartLayer;
  id: string;
  /** SVG path data on the shared 96x96 grid. No nested groups, no internal transforms (spec 0). */
  d: string;
  fill?: string;
  stroke?: string;
  lw?: number;
  anchors?: PartAnchors;
  /** Optional declared bounds [x, y, w, h]; validated against the canvas when present. */
  bbox?: [number, number, number, number];
}

export interface PartsBundle {
  version: string;
  parts: SyntheticPartDef[];
}

const KNOWN_LAYERS: ReadonlySet<string> = new Set([
  "rear_appendage",
  "legs",
  "hull",
  "core",
  "arms",
  "head",
  "face_glyph",
  "class_accessory",
  "mutation",
  "damage",
  "paint",
]);

/** Anchors each layer must declare (spec 1): the compositor deforms around these origins. */
const REQUIRED_ANCHORS: Partial<Record<PartLayer, (keyof PartAnchors)[]>> = {
  hull: ["hull_center"],
  core: ["core_at"],
  legs: ["leg_anchor"],
  arms: ["arm_anchor"],
  head: ["head_pivot"],
  mutation: ["mutation_zones"],
  damage: ["damage_zones"],
  class_accessory: ["accent_tips"],
};

const CANVAS = 96;

function inBounds(x: number, y: number): boolean {
  return x >= 0 && x <= CANVAS && y >= 0 && y <= CANVAS;
}

function checkPoint(errors: string[], partId: string, name: string, pt: unknown): void {
  if (!Array.isArray(pt) || pt.length < 2 || typeof pt[0] !== "number" || typeof pt[1] !== "number") {
    errors.push(`${partId}: anchor ${name} must be [x, y] numbers`);
    return;
  }
  if (!inBounds(pt[0], pt[1])) errors.push(`${partId}: anchor ${name} out of the 96x96 grid (${pt[0]}, ${pt[1]})`);
}

/** Light SVG path syntax check: commands from the standard set, numeric args, M first. */
function checkPathData(errors: string[], partId: string, d: unknown): void {
  if (typeof d !== "string" || d.trim() === "") {
    errors.push(`${partId}: empty or missing path data`);
    return;
  }
  if (!/^[Mm]/.test(d.trim())) errors.push(`${partId}: path data must start with an absolute/relative moveto`);
  if (!/^[MmLlHhVvCcSsQqTtAaZz0-9eE+.,\-\s]+$/.test(d)) {
    errors.push(`${partId}: path data contains characters outside the SVG path command set (no markup, no transforms)`);
    return;
  }
  const tokens = d.match(/[MmLlHhVvCcSsQqTtAaZz]|[+-]?(?:\d+\.?\d*|\.\d+)(?:[eE][+-]?\d+)?/g);
  if (!tokens || tokens.join("").replace(/[\s,]/g, "") !== d.replace(/[\s,]/g, "")) {
    errors.push(`${partId}: path data does not tokenize cleanly as SVG commands and numbers`);
  }
}

export function validatePartsBundle(bundle: unknown): { ok: boolean; errors: string[]; parts: SyntheticPartDef[] } {
  const errors: string[] = [];
  const b = bundle as PartsBundle;
  if (!b || typeof b !== "object") return { ok: false, errors: ["bundle is not an object"], parts: [] };
  if (typeof b.version !== "string" || b.version === "") errors.push("bundle.version is required");
  if (!Array.isArray(b.parts)) return { ok: false, errors: ["bundle.parts must be an array"], parts: [] };
  const seen = new Set<string>();
  const parts: SyntheticPartDef[] = [];
  b.parts.forEach((raw, i) => {
    const p = raw as SyntheticPartDef;
    const partId = `parts[${i}] (${p?.layer ?? "?"}:${p?.id ?? "?"})`;
    if (!KNOWN_LAYERS.has(p?.layer)) {
      errors.push(`${partId}: unknown layer`);
      return;
    }
    if (typeof p.id !== "string" || p.id.trim() === "") {
      errors.push(`${partId}: empty id`);
      return;
    }
    const key = `${p.layer}:${p.id}`;
    if (seen.has(key)) {
      errors.push(`${partId}: duplicate ${key}`);
      return;
    }
    seen.add(key);
    checkPathData(errors, partId, p.d);
    if (p.lw !== undefined && (typeof p.lw !== "number" || p.lw <= 0)) errors.push(`${partId}: lw must be a positive number`);
    if (p.bbox !== undefined) {
      if (!Array.isArray(p.bbox) || p.bbox.length !== 4 || p.bbox.some((v) => typeof v !== "number")) {
        errors.push(`${partId}: bbox must be [x, y, w, h] numbers`);
      } else {
        const [x, y, w, h] = p.bbox;
        if (w <= 0 || h <= 0 || !inBounds(x, y) || x + w > CANVAS || y + h > CANVAS) {
          errors.push(`${partId}: bbox [${p.bbox}] escapes the 96x96 grid`);
        }
      }
    }
    for (const req of REQUIRED_ANCHORS[p.layer] ?? []) {
      const a = p.anchors?.[req];
      if (a === undefined) {
        errors.push(`${partId}: missing required anchor ${req}`);
        continue;
      }
      if (req === "core_at") {
        checkPoint(errors, partId, req, a);
        if (Array.isArray(a) && (typeof a[2] !== "number" || a[2] <= 0 || a[2] > CANVAS / 2)) {
          errors.push(`${partId}: core_at radius must be in (0, 48]`);
        }
      } else if (Array.isArray(a) && Array.isArray(a[0])) {
        (a as [number, number][]).forEach((pt, j) => checkPoint(errors, partId, `${req}[${j}]`, pt));
      } else {
        checkPoint(errors, partId, req, a);
      }
    }
    parts.push(p);
  });
  return { ok: errors.length === 0, errors, parts };
}

/* ---------- registry ---------- */

const registry = new Map<string, SyntheticPartDef>();
let registryVersion = "";

/**
 * Validate and register a bundle. Strict: any error registers nothing, so a
 * broken delivery can never half-apply. Returns the validation report.
 */
export function registerSyntheticParts(bundle: unknown): { ok: boolean; errors: string[]; registered: number } {
  const v = validatePartsBundle(bundle);
  if (!v.ok) return { ok: false, errors: v.errors, registered: 0 };
  for (const p of v.parts) registry.set(`${p.layer}:${p.id}`, p);
  registryVersion = (bundle as PartsBundle).version;
  return { ok: true, errors: [], registered: v.parts.length };
}

export function clearSyntheticParts(): void {
  registry.clear();
  registryVersion = "";
}

export function syntheticPartsInfo(): { count: number; version: string } {
  return { count: registry.size, version: registryVersion };
}

/* ---------- flag (same arenaSynth flag as the arena swap) ---------- */

let testOverride: boolean | null = null;

/** Test hook: force the parts flag on/off; pass null to restore real behavior. */
export function __setSyntheticPartsEnabled(v: boolean | null): void {
  testOverride = v;
}

export function syntheticPartsEnabled(): boolean {
  if (testOverride !== null) return testOverride;
  try {
    const q = new URLSearchParams(location.search).get("arenaSynth");
    if (q === "1") {
      localStorage.setItem("meow.arenaSynth", "1");
      return true;
    }
    return localStorage.getItem("meow.arenaSynth") === "1";
  } catch {
    return false;
  }
}

/** Compositor lookup: the registered definitive part for a layer variant, or null (provisional fallback). */
export function syntheticPart(layer: PartLayer, id: string): SyntheticPartDef | null {
  if (!syntheticPartsEnabled()) return null;
  return registry.get(`${layer}:${id}`) ?? null;
}
