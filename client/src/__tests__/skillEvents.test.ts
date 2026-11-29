import { describe, it, expect } from "vitest";
import { skillEventLines } from "../skillEvents";
const base: any = { player: "x" };
describe("skillEventLines", () => {
  it("empty without events", () => expect(skillEventLines(base)).toEqual([]));
  it("states observed hp and position changes", () => {
    const r = { ...base, last_skill_events: [
      { tick: 3, caster_id: "9", skill: "OrbeSingularidad", target_id: "10", changes: [{ entity_id: "10", hp_before: 100, hp_after: 60, from: [8, 6], to: [6, 5] }] },
      { tick: 5, caster_id: "8", skill: "PlacaFortaleza", target_id: "8", changes: [] },
    ] };
    expect(skillEventLines(r)).toEqual([
      "1. #9 usó Singularidad sobre #10. #10: HP 100 → 60, posición (9,7) → (7,6)",
      "2. #8 usó Fortaleza sobre sí mismo. Sin cambio de HP, posición ni efecto de estado registrado.",
    ]);
  });
  it("clamps negative hp and omits unchanged parts", () => {
    const r = { ...base, last_skill_events: [{ tick: 1, caster_id: "1", skill: "FiloEstocada", target_id: "2", changes: [{ entity_id: "2", hp_before: 20, hp_after: -5, from: [1, 1], to: [1, 1] }] }] };
    expect(skillEventLines(r)[0]).toBe("1. #1 usó Estocada sobre #2. #2: HP 20 → 0");
  });
  it("shows a defense effect gained by the use, as recorded", () => {
    const r = { ...base, last_skill_events: [{ tick: 2, caster_id: "8", skill: "PlacaFortaleza", target_id: "8", changes: [{ entity_id: "8", hp_before: 100, hp_after: 100, from: [1, 1], to: [1, 1], buffs_before: [], buffs_after: [{ DefenseUp: 2 }] }] }] };
    expect(skillEventLines(r)).toEqual(["1. #8 usó Fortaleza sobre sí mismo. #8: Defensa 50% activa, 2 turnos"]);
  });
});
