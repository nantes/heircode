import type{GameState}from'./messages';
// Observed state differences only. No damage prediction or invented combo attribution.
export function observedChanges(before:GameState|null,after:GameState,player:string,stableIds=false):string[]{
 if(!before||after.tick<=before.tick)return[];
 const own=new Set(after.teams?.find(t=>t.player_id===player)?.entities.map(e=>e.id)||[]);
 const label=(id:string)=>{if(stableIds)return id;const team=after.teams?.find(t=>t.entities.some(e=>e.id===id));const index=team?.entities.findIndex(e=>e.id===id)??-1;return `${own.has(id)?'Tu':'Rival'} ${index>=0?index+1:id}`};
 const result:string[]=[];
 for(const entity of after.entities){
  const prior=before.entities.find(e=>e.id===entity.id);if(!prior)continue;
  const changes:string[]=[];
  if(prior.x!==entity.x||prior.y!==entity.y)changes.push(`posición (${prior.x+1},${prior.y+1}) → (${entity.x+1},${entity.y+1})`);
  if(prior.hp!==entity.hp)changes.push(`HP ${prior.hp} → ${entity.hp}${entity.hp<=0?' · cayó':''}`);
  if(prior.ap!==entity.ap)changes.push(`AP ${prior.ap} → ${entity.ap}`);
  const defense=(buffs:typeof entity.buffs)=>(buffs||[]).map(b=>b.DefenseUp).filter(n=>n!==undefined).join(',')||'0';
  if(defense(prior.buffs)!==defense(entity.buffs))changes.push(`defensa50%: ${defense(prior.buffs)} → ${defense(entity.buffs)} turnos propios`);
  const skill=after.equipped_skills?.[entity.id];if(skill){const a=prior.skill_cooldowns?.[skill]||0,b=entity.skill_cooldowns?.[skill]||0;if(a!==b)changes.push(`${skill}: espera ${a} → ${b}`)}
  if(changes.length)result.push(`${label(entity.id)}: ${changes.join('; ')}`);
 }
 for(const wall of before.trial_walls||[]){const next=after.trial_walls?.find(w=>w.x===wall.x&&w.y===wall.y);if(next&&next.hp!==wall.hp)result.push(`Muro (${wall.x+1},${wall.y+1}): HP ${wall.hp} → ${next.hp}${next.hp<=0?' · escombro':''}`)}
 if(before.current_turn!==after.current_turn)result.push(`Turno: ${label(after.current_turn)}`);
 return result;
}

/** A short, persistent receipt of allied changes. Never infers who caused them. */
export function alliedConsequences(before:GameState|null,after:GameState,player:string):string[]{
 if(!before||after.tick<=before.tick)return[];
 const own=after.teams?.find(t=>t.player_id===player)?.entities||[];const lines:string[]=[];
 for(const unit of own){const a=before.entities.find(e=>e.id===unit.id),b=after.entities.find(e=>e.id===unit.id);if(!a||!b)continue;const facts:string[]=[];
  if(a.hp!==b.hp)facts.push(`HP ${Math.max(0,a.hp)} → ${Math.max(0,b.hp)}${b.hp<=0?' · baja permanente':''}`);
  if(a.x!==b.x||a.y!==b.y)facts.push(`posición (${a.x+1},${a.y+1}) → (${b.x+1},${b.y+1})`);
  const defense=(e:typeof a)=>(e.buffs||[]).reduce((max,b)=>Math.max(max,b.DefenseUp||0),0);if(defense(a)!==defense(b))facts.push(`defensa50% ${defense(a)} → ${defense(b)} activaciones propias`);
  // Ordinary movement of the active individual is already clear on the board.
  if(facts.length&&!(a.id===before.current_turn&&a.hp===b.hp&&defense(a)===defense(b)))lines.push(`#${b.id}: ${facts.join('; ')}`);
 }
 return lines;
}
