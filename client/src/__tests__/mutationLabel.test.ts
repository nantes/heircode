import { describe, expect, it } from "vitest";
import { effectiveMoveRange, longStride, mutationLine } from "../mutationLabel";
describe("mutationLine", () => {
  it("shows nothing without a mutation", () => { expect(mutationLine(undefined)).toBeNull(); expect(mutationLine(null)).toBeNull(); });
  it("states the trade-off of the known mutation", () => { const l = mutationLine("AristasDeDiamante")!; expect(l).toContain("+10% de daño"); expect(l).toContain("10% menos de defensa"); });
  it("states the trade-off of Superconductor", () => { const l = mutationLine("Superconductor")!; expect(l).toContain("+1 casilla de movimiento por acción de mover"); expect(l).toContain("ante habilidades"); expect(l).toContain("10% menos de defensa"); });
  it("never hides an unknown mutation", () => { expect(mutationLine("Otra")).toContain("Mutación presente"); });
  it("effective move range adds the Superconductor bonus and nothing else", () => {
    expect(effectiveMoveRange({ move_range: 1 })).toBe(1);
    expect(effectiveMoveRange({ move_range: 1, mutation: "Superconductor" })).toBe(2);
    expect(effectiveMoveRange({ move_range: 3, mutation: "Superconductor" })).toBe(3);
    expect(effectiveMoveRange({ move_range: 1, mutation: "AristasDeDiamante" })).toBe(1);
    expect(effectiveMoveRange(undefined)).toBe(1);
  });
  it("Shift+Arrow stride is 2, or 3 for a Superconductor unit with base range 2", () => {
    expect(longStride({ move_range: 1 })).toBe(2);
    expect(longStride({ move_range: 2 })).toBe(2);
    expect(longStride({ move_range: 1, mutation: "Superconductor" })).toBe(2);
    expect(longStride({ move_range: 2, mutation: "Superconductor" })).toBe(3);
  });
});
