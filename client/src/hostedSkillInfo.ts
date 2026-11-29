import type { GameState } from './messages';
import { abilityPreview, abilityRules } from './preview';
import { skillDescriptions } from './skillDescriptions';

/** Confirmed rules and geometry only. Never suggests a combo or predicts damage. */
export function hostedSkillInfo(state: GameState | null, playerId: string, targetId: string | null): string {
 const actor = state?.entities.find(u => u.id === state.current_turn && u.hp > 0);
 if (!state || !actor) return 'Esperando habilidad confirmada.';
 const skill = state.equipped_skills?.[actor.id];
 const legend = import.meta.env.VITE_MEOW_HOTSEAT === '1' ? 'A=Equipo A (tu cuenta) · B=Equipo B (rival) · *=activo.' : 'T=tuyo · R=rival · *=activo.';
 if (!skill) return `#${actor.id}: sin habilidad equipada. ${legend}`;
 const own = state.teams?.some(t => t.player_id === playerId && t.entities.some(u => u.id === actor.id));
 const cooldown = actor.skill_cooldowns?.[skill] || 0;
 const rule = abilityRules[skill];
 const status = !own ? 'Turno rival. Controles detenidos.' : cooldown > 0 ? `Espera ${cooldown} turno(s) propios.` : actor.ap < rule.cost ? `AP insuficientes: ${actor.ap}/${rule.cost}.` : abilityPreview(state, actor.id, targetId)?.reason || 'Alcance y recursos disponibles.';
 const preview = own ? abilityPreview(state, actor.id, targetId) : null;
 const collateral = preview && ['FiloTorbellino', 'PlacaPulso'].includes(skill) && preview.allies.length ? ` Área incluye aliados: ${preview.allies.map(id => '#' + id).join(', ')}. También reciben daño; no se predice el daño final.` : '';
 return `#${actor.id} · ${skillDescriptions[skill]}. ${status}${collateral} ${legend}`;
}
