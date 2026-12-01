import type { GameState } from './messages';
import { abilityPreview, abilityRules } from './preview';
import { skillDescriptions } from './skillDescriptions';
import { SKILLS } from './skills';

export interface HostedSkillSummary {
  /** Skill display name without chip prefix (Estocada), or null when no skill is usable yet. */
  name: string | null;
  cost: number | null;
  range: number | null;
  /** Own-turn wait after use, from the client skill table; null when unknown. */
  cooldownTurns: number | null;
  status: string;
  /** The full legacy text: description, status, collateral warning and legend. */
  full: string;
}

/** Confirmed rules and geometry only. Never suggests a combo or predicts damage. */
export function hostedSkillSummary(state: GameState | null, playerId: string, targetId: string | null): HostedSkillSummary {
 const actor = state?.entities.find(u => u.id === state.current_turn && u.hp > 0);
 if (!state || !actor) return { name: null, cost: null, range: null, cooldownTurns: null, status: 'Esperando habilidad confirmada.', full: 'Esperando habilidad confirmada.' };
 const skill = state.equipped_skills?.[actor.id];
 const legend = import.meta.env.VITE_MEOW_HOTSEAT === '1' ? 'A=Equipo A (tu cuenta) · B=Equipo B (rival) · *=activo.' : 'T=tuyo · R=rival · *=activo.';
 if (!skill) return { name: null, cost: null, range: null, cooldownTurns: null, status: 'Sin habilidad equipada.', full: `#${actor.id}: sin habilidad equipada. ${legend}` };
 const own = state.teams?.some(t => t.player_id === playerId && t.entities.some(u => u.id === actor.id));
 const cooldown = actor.skill_cooldowns?.[skill] || 0;
 const rule = abilityRules[skill];
 const status = !own ? 'Turno rival. Controles detenidos.' : cooldown > 0 ? `Espera ${cooldown} turno(s) propios.` : actor.ap < rule.cost ? `AP insuficientes: ${actor.ap}/${rule.cost}.` : abilityPreview(state, actor.id, targetId)?.reason || 'Alcance y recursos disponibles.';
 const preview = own ? abilityPreview(state, actor.id, targetId) : null;
 const collateral = preview && ['FiloTorbellino', 'PlacaPulso'].includes(skill) && preview.allies.length ? ` Área incluye aliados: ${preview.allies.map(id => '#' + id).join(', ')}. También reciben daño; no se predice el daño final.` : '';
 const full = `#${actor.id} · ${skillDescriptions[skill]}. ${status}${collateral} ${legend}`;
 const name = skill.replace(/^(Filo|Placa|Orbe)/, '');
 let cooldownTurns: number | null = null;
 for (const shape of Object.values(SKILLS)) for (const info of [shape.q, shape.e]) if (info.name === name) cooldownTurns = info.cooldown;
 return { name, cost: rule.cost, range: rule.range, cooldownTurns, status, full };
}

/** Confirmed rules and geometry only. Never suggests a combo or predicts damage. */
export function hostedSkillInfo(state: GameState | null, playerId: string, targetId: string | null): string {
 return hostedSkillSummary(state, playerId, targetId).full;
}
