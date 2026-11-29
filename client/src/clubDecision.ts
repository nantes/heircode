import type{GameMessage}from'./messages';
type Report=Extract<GameMessage,{type:'LabReport'}>['payload'];
export function cycleDecision(report:Report,parents?:number[]):string[]{
 const club=report.club;if(!club)return[];const d=club.day;
 const alive=(report.units||[]).filter(u=>u.life==='alive'&&!u.retired&&!u.locked);
 const life=(id:number)=>club.units.find(u=>u.id===id);
 const ready=alive.filter(u=>{const l=life(u.id);return l&&d>=l.adult_at&&d<l.dies_at&&d>=l.unavailable_until&&!l.training});
 const lines:string[]=[];
 if(parents){
  const distinct=new Set(parents);if(distinct.size!==2||parents.some(id=>!ready.some(u=>u.id===id)||d<(life(id)?.fatigue_until??0)))return['Elegí dos adultos distintos, recuperados y disponibles.'];
  const remaining=ready.filter(u=>!distinct.has(u.id)).length;
  lines.push(`Después de este cruce: ${remaining} ${remaining===1?"adulto disponible":"adultos disponibles"} para alinear ahora. Los padres #${parents[0]} y #${parents[1]} vuelven en día ${d+2}, cansados hasta día ${d+4} (menos 10% HP).`);
  lines.push(`La cría será adulta en día ${d+4}. Necesita formación antes: hasta dos habilidades elegidas; luego el repertorio queda cerrado.`);
 }else{
  lines.push(`Disponibles ahora: ${ready.length} ${ready.length===1?"adulto":"adultos"} de ${plural(alive.length,"vivo","vivos")}. Elegís de uno a tres; no se agregan reemplazos.`);
  const returns=club.units.filter(l=>alive.some(u=>u.id===l.id)&&d<l.unavailable_until);if(returns.length)lines.push(`De baja: ${returns.map(l=>`#${l.id} vuelve en día ${l.unavailable_until}, cansado hasta ${l.fatigue_until}`).join('; ')}.`);
  const infants=club.units.filter(l=>alive.some(u=>u.id===l.id)&&d<l.adult_at);if(infants.length)lines.push(`En formación: ${infants.map(l=>`#${l.id}, adulto en día ${l.adult_at}, ${l.learned.length}/2 habilidades`).join('; ')}. Entrená antes de madurar; las habilidades no se completan solas.`);
 }
 lines.push('Podés esperar con Resolver entrenamiento y avanzar un día: envejece un día a todo el plantel y resuelve tareas. No juega ni consume una fecha, no resta puntos. Cada combate cerrado también gasta un día.');
 const expires=club.units.filter(l=>alive.some(u=>u.id===l.id)&&d+1>=l.dies_at);if(expires.length)lines.push(`Próximo día: fin de vida de ${expires.map(l=>'#'+l.id).join(', ')}. El chip equipado se pierde.`);
 return lines;
}
export function addCycleDecision(container:HTMLElement,report:Report,parents?:number[]):void{
 container.replaceChildren();for(const line of cycleDecision(report,parents)){const p=document.createElement('p');p.textContent=line;container.append(p);}
}

export function breedReadyCount(report:Report):number{
 const club=report.club;if(!club)return 0;const d=club.day;
 return(report.units||[]).filter(u=>{if(u.life!=='alive'||u.retired||u.locked)return false;const l=club.units.find(x=>x.id===u.id);return !!l&&d>=l.adult_at&&d<l.dies_at&&d>=l.unavailable_until&&!l.training&&d>=l.fatigue_until}).length;
}

export const plural=(n:number,one:string,many:string)=>`${n} ${n===1?one:many}`;
