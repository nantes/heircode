/** Player-facing line for an individual's heritable mutation. Numbers mirror server genetics.rs (EDGE_*). */
export function mutationLine(mutation?: string | null): string | null {
  if (!mutation) return null;
  if (mutation === "AristasDeDiamante") return "Mutación: Aristas de diamante. +10% de daño y 10% menos de defensa ante habilidades. Se hereda con frecuencia si un padre la tiene.";
  if (mutation === "Superconductor") return "Mutación: Superconductor. +1 casilla de movimiento por acción de mover (máximo 3) y 10% menos de defensa ante habilidades. Se hereda con frecuencia si un padre la tiene.";
  return "Mutación presente (sin descripción en esta versión).";
}

/** Movement range the server will accept for a unit in combat: base range plus the Superconductor bonus (mirrors server genetics::movement; cap 3). The server stays authoritative. */
export function effectiveMoveRange(genes?: { move_range?: number; mutation?: string | null } | null): number {
  const base = genes?.move_range ?? 1;
  return genes?.mutation === "Superconductor" ? Math.min(base + 1, 3) : base;
}

/** Squares moved by one Shift+Arrow press: at least 2, or the full effective range (3 with Superconductor on a fast unit). */
export function longStride(genes?: { move_range?: number; mutation?: string | null } | null): number {
  return Math.max(2, effectiveMoveRange(genes));
}
