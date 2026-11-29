import type {GameMessage} from './messages';
import {skillEventLines} from './skillEvents';
type Report=Extract<GameMessage,{type:'LabReport'}>['payload'];
export function lastMatchRows(report:Report):{id:number;status:string;facts:string[]}[]{
 return (report.last_units||[]).map(u=>({id:u.entity_id,status:u.final.hp<=0?'Baja en este encuentro':'Sobrevivió a este encuentro',facts:[
  `HP del encuentro: ${u.initial.hp} → ${Math.max(0,u.final.hp)}`,
  `AP al entrar y al cerrar: ${u.initial.ap} → ${u.final.ap}`,
  `Posición: (${u.initial.x+1},${u.initial.y+1}) → (${u.final.x+1},${u.final.y+1})`,
  `Habilidad equipada en ese encuentro: ${u.ability?.replace(/^(Filo|Placa|Orbe)/,'')||'No registrada'}`,
 ]}));
}
export function addLastMatchReceipt(container:HTMLElement,report:Report):void{
 const rows=lastMatchRows(report);if(!rows.length)return;
 const details=document.createElement('details');details.id='club-last-match-comparison';
 const summary=document.createElement('summary');summary.textContent='Tu equipo: entrada y cierre del último encuentro';summary.style.minHeight='44px';details.append(summary);
 const note=document.createElement('p');note.textContent='Estado guardado de quienes jugaron, no daño causado ni combos. Los HP de entrada al próximo encuentro se calculan aparte; no son los HP de este cierre. La habilidad equipada no demuestra que se haya usado.';details.append(note);
 for(const row of rows){const section=document.createElement('section');section.dataset.receiptUnit=String(row.id);const h=document.createElement('h4');h.textContent=`#${row.id} · ${row.status}`;section.append(h);for(const text of row.facts){const p=document.createElement('p');p.textContent=text;section.append(p);}details.append(section);}
 container.append(details);
 const lines=skillEventLines(report);
 const log=document.createElement('details');log.id='club-last-match-skill-log';
 const logSummary=document.createElement('summary');logSummary.textContent='Habilidades usadas en el último encuentro';logSummary.style.minHeight='44px';log.append(logSummary);
 const logNote=document.createElement('p');
 logNote.textContent=lines.length?'Registro del servidor: quién usó qué habilidad y sobre quién, con el HP y la posición de cada unidad afectada antes y después de ese uso, y la defensa que ganó. Solo hechos medidos.':'No hay usos de habilidad registrados para este encuentro.';log.append(logNote);
 for(const line of lines){const p=document.createElement('p');p.textContent=line;log.append(p);}
 container.append(log);
}
