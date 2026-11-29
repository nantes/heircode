import { skillDescriptions } from "./skillDescriptions";
import { abilityRules } from "./preview";
import type { SkillType } from "./messages";

const className: Record<string, string> = { triangle: "Filo", square: "Placa", circle: "Orbe" };

export interface LineupFact { summary: string; detail: string }

/** Facts about each chosen unit's own ability, in activation order. Compact summary from abilityRules
 * (cost, range) with the full rule text as detail. No team bonuses, no pairs, no recommendations. */
export function lineupFacts(
  order: string[],
  shapeOf: (id: string) => string | undefined,
  abilityOf: (id: string) => SkillType | undefined,
): LineupFact[] {
  return order.map((id, i) => {
    const ability = abilityOf(id);
    const cls = className[shapeOf(id) ?? ""] ?? shapeOf(id) ?? "?";
    const head = `${i + 1}. #${id} ${cls}`;
    if (!ability) return { summary: `${head} · sin habilidad elegida`, detail: "" };
    const full = skillDescriptions[ability];
    const rule = abilityRules[ability];
    const name = full.split(":")[0];
    const range = rule.range === null ? "sobre sí" : `alcance ${rule.range}`;
    return { summary: `${head} · ${name} · ${rule.cost} AP · ${range}`, detail: full };
  });
}
