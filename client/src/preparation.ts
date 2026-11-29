// Trial-only activation order; stable individual IDs, never shape or array-index equipment.
export function reconcileOrder(order:string[],selected:string[],roster:string[]):string[]{
 const valid=new Set(selected);const kept=order.filter((id,i)=>valid.has(id)&&order.indexOf(id)===i);
 return [...kept,...roster.filter(id=>valid.has(id)&&!kept.includes(id))];
}
export function shiftIndividual(order:string[],id:string,delta:number):string[]{
 const index=order.indexOf(id),next=index+delta;if(index<0||next<0||next>=order.length)return [...order];
 const result=[...order];[result[index],result[next]]=[result[next],result[index]];return result;
}

import type{SkillType}from'./messages';
const trialOptions:SkillType[][]=[['FiloEstocada','FiloTorbellino'],['PlacaFortaleza','PlacaPulso'],['OrbeSingularidad','OrbeTeleport']];
export function readTrialChoices(raw:string|null):[SkillType,SkillType,SkillType]{
 const defaults:[SkillType,SkillType,SkillType]=['FiloEstocada','PlacaFortaleza','OrbeSingularidad'];
 try{const parsed=JSON.parse(raw||'null');if(Array.isArray(parsed)&&parsed.length===3&&parsed.every(s=>trialOptions.some(options=>options.includes(s))))return parsed as[SkillType,SkillType,SkillType];}catch{}
 return defaults;
}

export function readTrialOrder(raw:string|null):[number,number,number]{
 try{const value=JSON.parse(raw||'null');if(Array.isArray(value)&&value.length===3&&[0,1,2].every(n=>value.includes(n)))return value as[number,number,number];}catch{}
 return[0,1,2];
}

export type SavedPreparationUnit={id:number;shape:string;life:string;retired?:boolean;locked?:boolean};
export function readSavedPreparation(raw:string|null,roster:SavedPreparationUnit[]):{individual_id:string;ability:SkillType}[]{
 const options:Record<string,SkillType[]>={triangle:trialOptions[0],square:trialOptions[1],circle:trialOptions[2]};
 try{const parsed:unknown=JSON.parse(raw||'null');if(!Array.isArray(parsed)||parsed.length>3)return[];const seen=new Set<string>();
  return parsed.filter((value):value is{individual_id:string;ability:SkillType}=>{
   if(!value||typeof value!=='object'||typeof value.individual_id!=='string')return false;
   const unit=roster.find(u=>String(u.id)===value.individual_id);if(!unit||unit.life!=='alive'||unit.retired||unit.locked||!options[unit.shape]?.includes(value.ability)||seen.has(value.individual_id))return false;
   seen.add(value.individual_id);return true;
  });
 }catch{return[]}
}

export function deploymentSlots(deployment:number[],ids:string[]):number[]{
 const slots=ids.map(()=>-1),used=new Set<number>();deployment.slice(0,3).forEach((id,slot)=>{const index=ids.indexOf(String(id));if(index>=0){slots[index]=slot;used.add(slot);}});return slots.map(slot=>{if(slot>=0)return slot;const free=[0,1,2].find(n=>!used.has(n))!;used.add(free);return free;});
}
