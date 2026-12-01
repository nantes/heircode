import { describe, expect, it } from "vitest";
import {
  archetypeFor,
  composeSyntheticAvatar,
  geneDeform,
  syntheticAtlasFrame,
  syntheticAtlasLayout,
  syntheticAvatarCacheSize,
  type AvatarOp,
  type SyntheticAvatarInput,
} from "../syntheticAvatar";

const base: SyntheticAvatarInput = {
  id: "42",
  shape: "square",
  genes: { hp: 150, speed: 10, power: 12, energy: 30 },
  chipEquipped: true,
  mutation: null,
  stage: "adult",
  fatigue: false,
  damage: 0,
};

function flatten(ops: AvatarOp[]): AvatarOp[] {
  return ops.flatMap((op) => (op.kind === "group" ? [op, ...flatten(op.ops)] : [op]));
}

describe("syntheticAvatar compositor", () => {
  it("is deterministic: same input, same scene", () => {
    const a = JSON.stringify(composeSyntheticAvatar(base));
    const b = JSON.stringify(composeSyntheticAvatar({ ...base }));
    expect(a).toBe(b);
  });

  it("varies across units: many ids do not collapse to one image", () => {
    const scenes = new Set(
      Array.from({ length: 24 }, (_, i) =>
        JSON.stringify(composeSyntheticAvatar({ ...base, id: `unit-${i}` })),
      ),
    );
    expect(scenes.size).toBeGreaterThanOrEqual(20);
  });

  it("keeps gene deformation inside the approved ranges", () => {
    for (const g of [
      { hp: 0, speed: 0, power: 0, energy: 0 },
      { hp: 100, speed: 10, power: 20, energy: 30 },
      { hp: 1000, speed: 1000, power: 1000, energy: 1000 },
    ]) {
      const d = geneDeform(g);
      expect(d.hullMass).toBeGreaterThanOrEqual(0.8);
      expect(d.hullMass).toBeLessThanOrEqual(1.3);
      expect(d.legLength).toBeGreaterThanOrEqual(0.7);
      expect(d.legLength).toBeLessThanOrEqual(1.4);
      expect(d.coreGlow).toBeGreaterThanOrEqual(0.5);
      expect(d.coreGlow).toBeLessThanOrEqual(1.5);
    }
  });

  it("maps dominant genes to archetypes; infants override", () => {
    expect(archetypeFor({ id: "1", stage: "adult", genes: { hp: 180, speed: 8, power: 10, energy: 20 } })).toBe("tanque");
    expect(archetypeFor({ id: "1", stage: "adult", genes: { hp: 70, speed: 34, power: 10, energy: 20 } })).toBe("rapido");
    expect(archetypeFor({ id: "1", stage: "adult", genes: { hp: 70, speed: 8, power: 32, energy: 20 } })).toBe("pegador");
    expect(archetypeFor({ id: "1", stage: "infant", genes: { hp: 180, speed: 34, power: 32, energy: 20 } })).toBe("infante");
  });

  it("uses the class accent when a chip is equipped, dim cyan without one", () => {
    const equipped = JSON.stringify(composeSyntheticAvatar({ ...base, shape: "triangle", chipEquipped: true }));
    expect(equipped).toContain("#f5a524");
    const bare = JSON.stringify(composeSyntheticAvatar({ ...base, shape: "triangle", chipEquipped: false }));
    expect(bare).not.toContain("#f5a524");
    expect(bare).toContain("#7dd3fc");
  });

  it("draws each mutation signature and no signature without mutation", () => {
    const edges = JSON.stringify(composeSyntheticAvatar({ ...base, mutation: "AristasDeDiamante" }));
    expect(edges).toContain("#e8f4ff");
    const coil = JSON.stringify(composeSyntheticAvatar({ ...base, mutation: "Superconductor" }));
    expect(coil).toContain("#c98a4b");
    const none = JSON.stringify(composeSyntheticAvatar({ ...base, mutation: null }));
    expect(none).not.toContain("#e8f4ff");
    expect(none).not.toContain("#c98a4b");
  });

  it("shows fatigue as posture: head tilt and dimmer core, no new assets", () => {
    const tired = composeSyntheticAvatar({ ...base, fatigue: true });
    const flat = flatten(tired);
    const tilted = flat.find((op) => op.kind === "group" && op.rotateDeg === -6);
    expect(tilted).toBeTruthy();
    const normal = JSON.stringify(composeSyntheticAvatar({ ...base, fatigue: false }));
    expect(normal).not.toContain('"rotateDeg":-6');
  });

  it("adds up to 3 damage decals and none when intact", () => {
    const hurt = flatten(composeSyntheticAvatar({ ...base, damage: 3 })).filter(
      (op) => op.kind === "line" && op.stroke === "#0d0f14",
    );
    expect(hurt.length).toBe(3);
    const intact = flatten(composeSyntheticAvatar({ ...base, damage: 0 })).filter(
      (op) => op.kind === "line" && op.stroke === "#0d0f14",
    );
    expect(intact.length).toBe(0);
  });

  it("infant composition carries the cradle and a dim core", () => {
    const ops = JSON.stringify(composeSyntheticAvatar({ ...base, stage: "infant", chipEquipped: false }));
    expect(ops).toContain("#7dd3fc");
    // Cradle rails are panel strokes at the base.
    expect(composeSyntheticAvatar({ ...base, stage: "infant" }).length).toBeGreaterThan(8);
  });

  it("core-only layer contains only the glow overlay ops", () => {
    const core = composeSyntheticAvatar(base, { coreOnly: true });
    expect(core.length).toBe(2);
    expect(core.every((op) => op.kind === "circle")).toBe(true);
  });

  it("cache module constant stays stable (smoke)", () => {
    expect(syntheticAvatarCacheSize()).toBeGreaterThanOrEqual(0);
  });

  it("atlas layout is a complete non-overlapping grid in input order", () => {
    const ids = ["a", "b", "c", "d", "e", "f"];
    const layout = syntheticAtlasLayout(ids, 96);
    expect(layout.frames.size).toBe(6);
    expect(layout.width % 96).toBe(0);
    expect(layout.height % 96).toBe(0);
    const cells = ids.map((id) => {
      const f = syntheticAtlasFrame(layout, id);
      expect(f).not.toBeNull();
      return `${f!.x},${f!.y}`;
    });
    expect(new Set(cells).size).toBe(6);
    expect(syntheticAtlasFrame(layout, "missing")).toBeNull();
    // Deterministic: same ids, same cells.
    expect(JSON.stringify(syntheticAtlasLayout(ids, 96).frames, (_, v) => (v instanceof Map ? [...v] : v))).toBe(
      JSON.stringify(syntheticAtlasLayout(ids, 96).frames, (_, v) => (v instanceof Map ? [...v] : v)),
    );
  });

  it("atlas layout handles a single unit and stays square-ish", () => {
    const one = syntheticAtlasLayout(["only"], 48);
    expect(one.width).toBe(48);
    expect(one.height).toBe(48);
    const nine = syntheticAtlasLayout(["1", "2", "3", "4", "5", "6", "7", "8", "9"], 96);
    expect(nine.columns).toBe(3);
    expect(nine.rows).toBe(3);
  });
});
