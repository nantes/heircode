// Team composition bonuses. Must match server/src/skills.rs synergy_from_members (authoritative).
// Units: damage = power percentage points, defense = % less damage taken,
// speed = speed-gene points (movement 2 needs 28+), ap = extra AP at each unit activation.
export type SynergyShape = "triangle" | "square" | "circle";
export interface SynergyMember { shape: SynergyShape; x: number; y: number }
export interface Synergies { damage: number; defense: number; speed: number; ap: number }

export function teamSynergies(members: SynergyMember[]): Synergies {
  const b: Synergies = { damage: 0, defense: 0, speed: 0, ap: 0 };
  if (!members.length) return b;
  const n = (s: SynergyShape) => members.filter((m) => m.shape === s).length;
  const [tri, sq, circ] = [n("triangle"), n("square"), n("circle")];
  if (tri >= 3) b.damage += 15;
  if (sq >= 3) b.defense += 20;
  if (circ >= 3) b.ap += 1;
  for (let i = 0; i < members.length; i++) {
    for (let j = i + 1; j < members.length; j++) {
      if (Math.abs(members[i].x - members[j].x) + Math.abs(members[i].y - members[j].y) === 1) b.speed += 2;
    }
  }
  // Mixed teams: resilience and mobility, no cross-shape damage or AP (see server comment).
  if (tri >= 1 && circ >= 1) b.speed += 5;
  if (tri >= 1 && sq >= 1) b.defense += 5;
  if (sq >= 1 && circ >= 1) b.defense += 5;
  return b;
}

/** Only the numbers that are in effect now; no recipes. Empty when nothing applies. */
export function synergyText(b: Synergies): string {
  const parts: string[] = [];
  if (b.damage > 0) parts.push(`+${b.damage} potencia`);
  if (b.defense > 0) parts.push(`-${b.defense}% daño recibido`);
  if (b.speed > 0) parts.push(`+${b.speed} velocidad`);
  if (b.ap > 0) parts.push(`+${b.ap} AP`);
  return parts.length ? `Bonos de equipo en efecto: ${parts.join(", ")}` : "";
}
