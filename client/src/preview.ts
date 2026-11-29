import { effectiveMoveRange, longStride } from "./mutationLabel";
import type{EntityState,GameState,SkillType}from'./messages';
export const abilityRules:Record<SkillType,{cost:number;range:number|null;own:boolean}>={FiloEstocada:{cost:2,range:1,own:false},FiloTorbellino:{cost:3,range:null,own:true},PlacaFortaleza:{cost:2,range:null,own:true},PlacaPulso:{cost:3,range:2,own:false},OrbeSingularidad:{cost:3,range:3,own:false},OrbeTeleport:{cost:2,range:4,own:false}};
export function abilityPreview(state:GameState,actorId:string,targetId:string|null){
 const actor=state.entities.find(e=>e.id===actorId&&e.hp>0);if(!actor)return null;
 const skill=state.equipped_skills?.[actorId];if(!skill)return null;

 const rule=abilityRules[skill],target=rule.own?actor:state.entities.find(e=>e.id===targetId&&e.hp>0);const team=state.teams?.find(t=>t.entities.some(e=>e.id===actorId));const friendly=(e:EntityState)=>e.id===actorId||!!team?.entities.some(u=>u.id===e.id);
 const reason=state.current_turn!==actorId?'No es su turno':!target?'Elegí rival':!rule.own&&friendly(target)?'Objetivo aliado':actor.ap<rule.cost?'AP insuficientes':(actor.skill_cooldowns?.[skill]||0)>0?'En espera':rule.range!==null&&Math.abs(actor.x-target.x)+Math.abs(actor.y-target.y)>rule.range?'Fuera de alcance':null;
 if(!target)return{skill,...rule,reason,affected:[] as EntityState[],cells:[] as[number,number][],allies:[] as string[]};
 const area=skill==='FiloTorbellino'||skill==='PlacaPulso';const cells:[number,number][]=area?[[target.x,target.y],[target.x-1,target.y],[target.x+1,target.y],[target.x,target.y-1],[target.x,target.y+1]]:[[target.x,target.y]];
 const affected=state.entities.filter(e=>e.hp>0&&cells.some(([x,y])=>e.x===x&&e.y===y)&&(skill!=='FiloTorbellino'||e.id!==actorId));
 return{skill,...rule,reason,affected,cells:cells.filter(([x,y])=>x>=0&&x<12&&y>=0&&y<10),allies:affected.filter(friendly).map(e=>e.id)};
}

/** Only known legality, not a tactical recommendation or damage prediction. */
export function combatAvailability(state:GameState,actorId:string,targetId:string|null,key:string):string|null{
 const actor=state.entities.find(e=>e.id===actorId&&e.hp>0);if(!actor||state.current_turn!==actorId)return'No es su turno';
 if(key==='Enter')return null;
 if(key.startsWith('LongArrow')){if(effectiveMoveRange(state.combat_genes?.[actorId])<2)return'Velocidad insuficiente';if(actor.ap<1)return'AP insuficientes';const deltas:Record<string,[number,number]>={LongArrowUp:[0,-1],LongArrowDown:[0,1],LongArrowLeft:[-1,0],LongArrowRight:[1,0]};const d=deltas[key];if(!d)return'Acción desconocida';const stride=longStride(state.combat_genes?.[actorId]);for(let step=1;step<=stride;step++){const x=actor.x+d[0]*step,y=actor.y+d[1]*step;if(x<0||x>=12||y<0||y>=10||state.trial_walls?.some(w=>w.hp>0&&w.x===x&&w.y===y)||state.entities.some(e=>e.id!==actor.id&&e.hp>0&&e.x===x&&e.y===y))return'Paso largo bloqueado';if(step<stride&&state.trial_pits?.some(([px,py])=>px===x&&py===y))return'No se salta un pozo';}return null;}
 if(key.startsWith('Arrow')){
  if(actor.ap<1)return'AP insuficientes';const deltas:Record<string,[number,number]>={ArrowUp:[0,-1],ArrowDown:[0,1],ArrowLeft:[-1,0],ArrowRight:[1,0]};const d=deltas[key];if(!d)return null;const x=actor.x+d[0],y=actor.y+d[1];
  if(x<0||x>=12||y<0||y>=10||state.trial_walls?.some(w=>w.hp>0&&w.x===x&&w.y===y)||state.entities.some(e=>e.id!==actor.id&&e.hp>0&&e.x===x&&e.y===y))return'Casilla ocupada o fuera del tablero';
  return null; // A pit is a legal, dangerous choice, not an illegal move.
 }
 if(key==='q'||key==='e'){
  const pairs:Record<string,[SkillType,SkillType]>={Triangle:['FiloEstocada','FiloTorbellino'],Square:['PlacaFortaleza','PlacaPulso'],Circle:['OrbeSingularidad','OrbeTeleport']};
  const requested=pairs[actor.shape]?.[key==='q'?0:1];if(!requested||requested!==state.equipped_skills?.[actorId])return'Habilidad no equipada';
  return abilityPreview(state,actorId,targetId)?.reason||null;
 }
 if(key===' '){
  if(actor.ap<2)return'AP insuficientes';const target=state.entities.find(e=>e.id===targetId&&e.hp>0);if(!target)return'Elegí rival';
  if(state.teams?.some(t=>t.entities.some(e=>e.id===actorId)&&t.entities.some(e=>e.id===target.id)))return'Objetivo aliado';
  if(Math.abs(actor.x-target.x)+Math.abs(actor.y-target.y)>1)return'Fuera de alcance';
 }
 return null;
}

/** Geometry only. Damage can kill first; no future turn or combo is simulated. */
export function displacementPreview(state:GameState,actorId:string,targetId:string|null){
 const preview=abilityPreview(state,actorId,targetId);if(!preview||preview.reason)return null;
 const actor=state.entities.find(e=>e.id===actorId)!;const target=state.entities.find(e=>e.id===targetId);if(!target)return null;
 const skill=preview.skill;type Cell=[number,number];
 if(skill==='OrbeTeleport')return{targetId:target.id,from:[target.x,target.y] as Cell,to:[actor.x,actor.y] as Cell,path:[[actor.x,actor.y]] as Cell[],swapFrom:[actor.x,actor.y] as Cell,swapTo:[target.x,target.y] as Cell,stop:null,pit:!!state.trial_pits?.some(([x,y])=>x===actor.x&&y===actor.y||x===target.x&&y===target.y),conditional:false};
 if(!['FiloEstocada','PlacaPulso','OrbeSingularidad'].includes(skill))return null;
 const pull=skill==='OrbeSingularidad';const dx=pull?actor.x-target.x:target.x-actor.x,dy=pull?actor.y-target.y:target.y-actor.y;
 const goal:Cell=[target.x+Math.sign(dx)*(pull?Math.min(2,Math.abs(dx)):1),target.y+Math.sign(dy)*(pull?Math.min(2,Math.abs(dy)):1)];
 let x=target.x,y=target.y,stop:string|null=null,pit=false;const path:Cell[]=[];
 while(x!==goal[0]||y!==goal[1]){const nx=x+Math.sign(goal[0]-x),ny=y+Math.sign(goal[1]-y);
  if(state.trial_walls?.some(w=>w.hp>0&&w.x===nx&&w.y===ny)){stop=pull?'Muro: detiene la atracción':'Muro: se rompe, frena el empuje y añade daño';break;}
  if(nx<0||nx>=12||ny<0||ny>=10){stop='Borde: detiene el desplazamiento';break;}
  const blocker=state.entities.find(e=>e.id!==target.id&&e.hp>0&&e.x===nx&&e.y===ny);if(blocker){stop='Unidad #'+blocker.id+': detiene el desplazamiento';break;}
  x=nx;y=ny;path.push([x,y]);if(state.trial_pits?.some(([px,py])=>px===x&&py===y)){pit=true;stop='Pozo en el recorrido: baja permanente';break;}
 }
 return{targetId:target.id,from:[target.x,target.y] as Cell,to:[x,y] as Cell,path,swapFrom:null,swapTo:null,stop,pit,conditional:true};
}
export function displacementLabel(p:ReturnType<typeof displacementPreview>):string{
 if(!p)return'';const cell=([x,y]:[number,number])=>`(${x+1},${y+1})`;
 if(p.swapTo)return`Intercambio: vos ${cell(p.swapTo)}, objetivo ${cell(p.to)}. No recorre casillas intermedias.${p.pit?' Pozo en un extremo: riesgo de baja.':''}`;
 return`Si el objetivo sobrevive al daño: ${cell(p.from)} → ${cell(p.to)}.${p.stop?' '+p.stop+'.':''}`;
}
