import { afterEach, describe, expect, it } from "vitest";
import { composeSyntheticAvatar, type SyntheticAvatarInput } from "../syntheticAvatar";
import {
  __setSyntheticPartsEnabled,
  clearSyntheticParts,
  registerSyntheticParts,
  syntheticPart,
  syntheticPartsInfo,
  validatePartsBundle,
  type PartsBundle,
} from "../syntheticParts";

const fixtureBundle = (overrides: Partial<PartsBundle["parts"][number]> = {}): PartsBundle => ({
  version: "lote-test-1",
  parts: [
    {
      layer: "hull",
      id: "pegador-0",
      d: "M30 40 L62 34 L66 64 L38 70 Z",
      fill: "hull",
      stroke: "#3a4356",
      lw: 2,
      anchors: { hull_center: [48, 68] },
      ...overrides,
    },
  ],
});

const units: SyntheticAvatarInput[] = [
  { id: "u-tanque", shape: "square", genes: { hp: 175, speed: 8, power: 12, energy: 30 }, chipEquipped: true, stage: "adult" },
  { id: "u-rapido", shape: "circle", genes: { hp: 70, speed: 33, power: 10, energy: 12 }, chipEquipped: true, stage: "adult", fatigue: true },
  { id: "u-pegador", shape: "triangle", genes: { hp: 100, speed: 12, power: 31, energy: 36 }, chipEquipped: true, stage: "adult", mutation: "AristasDeDiamante", damage: 2 },
  { id: "u-sin-chip", shape: "triangle", genes: { hp: 100, speed: 10, power: 20, energy: 30 }, chipEquipped: false, stage: "adult", mutation: "Superconductor" },
  { id: "u-infante", shape: "circle", genes: { hp: 100, speed: 10, power: 20, energy: 30 }, chipEquipped: false, stage: "infant", damage: 1 },
];

afterEach(() => {
  clearSyntheticParts();
  __setSyntheticPartsEnabled(null);
});

describe("validatePartsBundle", () => {
  it("accepts a well-formed bundle", () => {
    const v = validatePartsBundle(fixtureBundle());
    expect(v.ok).toBe(true);
    expect(v.errors).toEqual([]);
  });

  it("rejects an unknown layer", () => {
    const v = validatePartsBundle(fixtureBundle({ layer: "wings" as never }));
    expect(v.ok).toBe(false);
    expect(v.errors.join(" ")).toMatch(/unknown layer/);
  });

  it("rejects a missing required anchor", () => {
    const v = validatePartsBundle(fixtureBundle({ anchors: undefined }));
    expect(v.ok).toBe(false);
    expect(v.errors.join(" ")).toMatch(/hull_center/);
  });

  it("rejects markup or transforms inside path data", () => {
    expect(validatePartsBundle(fixtureBundle({ d: "M0 0 L1 1 <g transform='scale(2)'>" })).ok).toBe(false);
    expect(validatePartsBundle(fixtureBundle({ d: "" })).ok).toBe(false);
    expect(validatePartsBundle(fixtureBundle({ d: "L10 10 L20 20" })).ok).toBe(false);
  });

  it("rejects out-of-grid anchors and bad core radius", () => {
    expect(validatePartsBundle(fixtureBundle({ anchors: { hull_center: [120, 68] } })).ok).toBe(false);
    const core = validatePartsBundle({
      version: "t",
      parts: [{ layer: "core", id: "orb", d: "M40 60 A8 8 0 1 0 56 60", anchors: { core_at: [48, 60, 0] } }],
    });
    expect(core.ok).toBe(false);
    expect(core.errors.join(" ")).toMatch(/core_at radius/);
  });

  it("rejects duplicate layer:id and bbox escaping the grid", () => {
    const dup = validatePartsBundle({ version: "t", parts: [...fixtureBundle().parts, ...fixtureBundle().parts] });
    expect(dup.ok).toBe(false);
    expect(dup.errors.join(" ")).toMatch(/duplicate/);
    expect(validatePartsBundle(fixtureBundle({ bbox: [80, 80, 30, 10] })).ok).toBe(false);
  });
});

describe("registry", () => {
  it("registers a valid bundle and looks parts up when the flag is on", () => {
    const r = registerSyntheticParts(fixtureBundle());
    expect(r).toEqual({ ok: true, errors: [], registered: 1 });
    expect(syntheticPartsInfo()).toEqual({ count: 1, version: "lote-test-1" });
    __setSyntheticPartsEnabled(true);
    expect(syntheticPart("hull", "pegador-0")?.d).toBe("M30 40 L62 34 L66 64 L38 70 Z");
  });

  it("is strict: any error registers nothing", () => {
    const r = registerSyntheticParts(fixtureBundle({ anchors: undefined }));
    expect(r.ok).toBe(false);
    expect(r.registered).toBe(0);
    expect(syntheticPartsInfo().count).toBe(0);
  });

  it("returns null lookups when the flag is off, even with parts registered", () => {
    registerSyntheticParts(fixtureBundle());
    __setSyntheticPartsEnabled(false);
    expect(syntheticPart("hull", "pegador-0")).toBeNull();
  });
});

describe("compositor integration (drop-in per layer)", () => {
  it("with the flag off, registered parts change nothing (byte-identical ops)", () => {
    __setSyntheticPartsEnabled(false);
    const before = units.map((u) => JSON.stringify(composeSyntheticAvatar(u)));
    registerSyntheticParts(fixtureBundle());
    const after = units.map((u) => JSON.stringify(composeSyntheticAvatar(u)));
    expect(after).toEqual(before);
  });

  it("with the flag on but no parts registered, ops are unchanged", () => {
    __setSyntheticPartsEnabled(false);
    const before = units.map((u) => JSON.stringify(composeSyntheticAvatar(u)));
    clearSyntheticParts();
    __setSyntheticPartsEnabled(true);
    const after = units.map((u) => JSON.stringify(composeSyntheticAvatar(u)));
    expect(after).toEqual(before);
  });

  it("a registered hull swaps in as a path op around its declared anchor; other layers untouched", () => {
    __setSyntheticPartsEnabled(true);
    registerSyntheticParts(fixtureBundle());
    // u-pegador: hashId("u-pegador:hull") % 6 picks the form; register every pegador form to cover it.
    for (let f = 0; f < 6; f++) {
      registerSyntheticParts({
        version: `f${f}`,
        parts: [{ layer: "hull", id: `pegador-${f}`, d: `M30 40 L62 ${34 + f} L66 64 L38 70 Z`, anchors: { hull_center: [50, 66] } }],
      });
    }
    const ops = composeSyntheticAvatar(units[2]);
    const hullGroup = ops.find((o) => o.kind === "group" && o.scaleX !== 1 && o.scaleY === 1);
    expect(hullGroup).toBeDefined();
    if (hullGroup?.kind !== "group") throw new Error("unreachable");
    expect(hullGroup.cx).toBe(50); // declared hull_center, not the provisional (48, 68)
    expect(hullGroup.cy).toBe(66);
    expect(hullGroup.ops).toHaveLength(1);
    expect(hullGroup.ops[0].kind).toBe("path");
    // Legs/head/etc. remain provisional (no parts registered for them).
    expect(ops.some((o) => o.kind === "rect")).toBe(true); // provisional head rect still there
  });

  it("a registered class accessory resolves the accent token to the unit's class color", () => {
    __setSyntheticPartsEnabled(true);
    registerSyntheticParts({
      version: "acc",
      parts: [
        { layer: "class_accessory", id: "filo", d: "M40 34 L26 24 L38 44 Z", fill: "accent", anchors: { accent_tips: [[26, 24]] } },
      ],
    });
    const ops = composeSyntheticAvatar(units[2]); // triangle = Filo amber #f5a524
    const acc = ops.find((o) => o.kind === "path" && o.d === "M40 34 L26 24 L38 44 Z");
    expect(acc).toBeDefined();
    if (acc?.kind !== "path") throw new Error("unreachable");
    expect(acc.fill).toBe("#f5a524");
  });
});
