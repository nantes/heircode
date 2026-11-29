import { describe, it, expect } from "vitest";
import { lineupFacts } from "../lineupFacts";
import { skillDescriptions } from "../skillDescriptions";
const shapes: Record<string, string> = { "1": "triangle", "2": "square", "3": "circle" };
describe("lineupFacts", () => {
  it("empty", () => expect(lineupFacts([], () => undefined, () => undefined)).toEqual([]));
  it("compact summary from rules, full text as detail, in order", () => {
    const abil: Record<string, any> = { "1": "FiloEstocada", "2": "PlacaFortaleza", "3": "OrbeTeleport" };
    const r = lineupFacts(["2", "1", "3"], (i) => shapes[i], (i) => abil[i]);
    expect(r.map((x) => x.summary)).toEqual([
      "1. #2 Placa · Fortaleza · 2 AP · sobre sí",
      "2. #1 Filo · Estocada · 2 AP · alcance 1",
      "3. #3 Orbe · Teleport · 2 AP · alcance 4",
    ]);
    expect(r[1].detail).toBe(skillDescriptions.FiloEstocada);
  });
  it("missing ability stated; no bonus text anywhere", () => {
    const r = lineupFacts(["1"], (i) => shapes[i], () => undefined);
    expect(r[0]).toEqual({ summary: "1. #1 Filo · sin habilidad elegida", detail: "" });
    expect(JSON.stringify(r)).not.toContain("Bonos");
  });
});
