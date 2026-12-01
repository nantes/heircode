import {addLastMatchReceipt} from './lastMatchReceipt';
import{addCycleDecision,breedReadyCount,plural}from"./clubDecision";
import type {GameMessage} from './messages';
type Report=Extract<GameMessage,{type:'LabReport'}>['payload'];
export function clubModeLabel(report:Report,hosted=false):string{
 if(hosted)return 'Tu plantel';
 const c=report.club?.competition;if(!c)return 'Práctica local';
 return c.mode==='league'?(c.table?`Liga ${c.table.tier} · jornada ${Math.min(c.table.round+1,7)}/7${c.table.next?` · rival: ${c.table.next}`:''}`:`Liga · fecha ${c.played+1}/6 · división ${c.division}`):c.mode==='championship'?'Campeonato':c.mode==='cup'?`Copa · ${c.cup_round?'final':'semifinal'}`:'Amistoso local';
}
export function arrangeClubWorkspace(panel:HTMLElement,report:Report,hosted=false):void{
 if(!report.club)return;
 panel.classList.add('club-workspace');
 const style=document.createElement('style');style.textContent=`
 #saved-trial-editor.club-workspace{inset:12px!important;max-width:1100px!important;margin:auto;max-height:calc(100dvh - 24px)!important;box-sizing:border-box;font:16px/1.45 system-ui!important;background:#eee9e1!important}
 .club-workspace p{margin:8px 0}.club-workspace button,.club-workspace select{font:inherit;border-radius:6px;border:1px solid #81786c;padding:8px;cursor:pointer}.club-workspace button:disabled{cursor:default;opacity:.55}
 .club-workspace button:focus-visible,.club-workspace summary:focus-visible{outline:3px solid #245f47;outline-offset:2px}
 .club-workspace h2{font-size:26px}.club-workspace h3{font-size:19px;margin:10px 0}
 .club-workspace #practice-purpose{border-bottom:1px solid #bcb3a6;margin-bottom:12px;padding-bottom:8px}
 .club-workspace .club-lineup{background:#fffaf1;border:1px solid #bcb3a6;border-radius:10px;padding:12px;margin:12px 0}
 .club-workspace .club-roster{display:grid;grid-template-columns:repeat(auto-fit,minmax(280px,1fr));gap:12px;align-items:start}
 .club-workspace fieldset{margin:0;border:1px solid #bcb3a6;border-radius:10px;background:#fffaf1;padding:12px}
 .club-workspace legend{font-weight:700;padding:0 6px}.club-workspace .club-unit-overview{font-size:14px;line-height:1.5}
 .club-workspace details:not([open])>:not(summary){display:none!important}.club-workspace details>summary{cursor:pointer;min-height:36px;padding:5px 0;font-weight:600}
 .club-workspace #club-calendar{border:1px solid #bcb3a6;border-radius:10px;padding:12px;margin:12px 0}
 .club-workspace .club-latest{background:#e2ebdf;border-radius:8px;padding:12px;margin:12px 0}
 @media(max-width:600px){#saved-trial-editor.club-workspace{padding:14px!important;inset:6px!important;max-height:calc(100dvh - 12px)!important}.club-workspace .club-roster{grid-template-columns:1fr}}
 `;panel.prepend(style);
 panel.setAttribute("role","dialog");panel.setAttribute("aria-label","Tu club de Meow");const mode=clubModeLabel(report,hosted);
 const latest=document.createElement('section');latest.className='club-latest';latest.id='club-session-summary';
 const title=document.createElement('h3');title.textContent=mode;latest.append(title);
 const line=document.createElement('p');const alive=(report.units||[]).filter(u=>u.life==='alive'&&!u.retired).length;
 line.textContent=`Día ${report.club.day} · ${plural(alive,"vivo","vivos")} en el plantel. ${hosted?'Un encuentro de ranking cerrado también avanza un día para todos.':'Un encuentro cerrado avanza un día para todos.'}`;latest.append(line);const choice=document.createElement('div');choice.id='club-entry-choice';choice.style.cssText='display:flex;gap:8px;flex-wrap:wrap;margin:8px 0';const goPlay=document.createElement('button');goPlay.textContent=hosted?'Armar alineación':'Competir: elegí quién entra';goPlay.style.minHeight='44px';goPlay.onclick=()=>{const t=document.querySelector('[data-club-play]');(t as HTMLElement|null)?.scrollIntoView({block:'center'})};choice.append(goPlay);if(breedReadyCount(report)>=2){const goBreed=document.createElement('button');goBreed.textContent='Criar una nueva generación (los padres quedan 2 días de baja)';goBreed.style.minHeight='44px';goBreed.onclick=()=>{const d=document.getElementById('club-breed-details') as HTMLDetailsElement|null;if(d){d.open=true;d.scrollIntoView({block:'center'})}};choice.append(goBreed)}latest.append(choice);const decision=document.createElement('details');decision.id='club-cycle-decision';const decisionTitle=document.createElement('summary');decisionTitle.textContent='Antes de criar o competir';const decisionBody=document.createElement('div');addCycleDecision(decisionBody,report);decision.append(decisionTitle,decisionBody);latest.append(decision);if((report.units||[]).filter(u=>u.life==='alive').length>0&&report.club.units.some(l=>report.club!.day<l.unavailable_until))decision.open=true;
 if(report.last){const result=document.createElement('p');const msg=report.last.outcome.message;result.textContent=`Último encuentro: ${msg.type==='MatchDraw'?'empate':msg.payload.winner_id===report.player?'victoria':'derrota'}. Consultá equipo conservado y bajas debajo. No se inicia otro encuentro automáticamente.`;latest.append(result);}
 addLastMatchReceipt(latest,report);
 const purpose=panel.querySelector('#practice-purpose');purpose?.after(latest);if(purpose){const lines=purpose.querySelectorAll(':scope > p');if(lines[0])lines[0].textContent="Elegí quién entra, formá la siguiente generación y asumí las consecuencias de cada encuentro.";if(lines[1])lines[1].remove();}
 const calendar=panel.querySelector('#club-calendar');
 if(calendar){const clock=calendar.querySelectorAll(':scope > p')[1];if(clock){const details=document.createElement('details');const summary=document.createElement('summary');summary.textContent='Cómo avanza la vida del plantel';clock.before(details);details.append(summary,clock);}}
 const roster=document.createElement('section');roster.className='club-roster';roster.setAttribute('aria-label','Individuos del plantel');
 const fields=[...panel.querySelectorAll<HTMLFieldSetElement>(':scope > fieldset')];
 for(const field of fields){
  const legend=field.querySelector('legend');const id=legend?.textContent?.match(/^#(\d+)/)?.[1];if(!id)continue;
  const unit=report.units?.find(u=>u.id===Number(id));const life=report.club.units.find(u=>u.id===Number(id));
  const overview=document.createElement('p');overview.className='club-unit-overview';
  const unavailable=unit?.life!=='alive'?'Baja permanente':life&&report.club.day<life.adult_at?'Infante':life&&report.club.day<life.unavailable_until?'De baja':life?.training?'Entrenando':life&&report.club.day<life.fatigue_until?'Disponible, cansado':'Disponible';
  overview.textContent=`${unavailable} · edad ${life?report.club.day-life.born:'?'}/40\n${unit?.life==='alive'?`${unit.combat_hp??'?'} HP · ${unit.combat_ap??'?'} AP · potencia ${unit.power_percent??'?'}% · paso ${unit.move_range??'?'}`:'No puede volver al combate'}`;overview.style.whiteSpace='pre-line';
  const detail=document.createElement('details');detail.id=`club-unit-${id}`;const summary=document.createElement('summary');summary.textContent='Ver genes, formación y equipo';detail.append(summary);
  const include=[...field.querySelectorAll<HTMLLabelElement>(':scope > label')].find(l=>l.querySelector('input[type=checkbox]'));
  const all=[...field.childNodes].filter(n=>n!==legend&&n!==include&&!(n instanceof HTMLElement&&n.classList.contains('meow-synth-avatar')));detail.append(...all);
  if(include)field.append(include);field.append(overview,detail);roster.append(field);
 }
 const order=panel.querySelector('#saved-order');if(order)order.before(roster);else panel.append(roster);
 const practice=panel.querySelector<HTMLButtonElement>('[data-club-play]');const status=panel.querySelector<HTMLElement>('[role=status]');
 if(practice&&order){
  const count=panel.querySelectorAll('input[type=checkbox]:checked').length;practice.disabled=count<1||count>3;if(status)status.textContent=count?`${count} ${count===1?"individuo elegido":"individuos elegidos"}. Revisá habilidades y orden.`:'Elegí de uno a tres adultos equipados en el plantel.';
  practice.textContent=`Jugar ${mode}`;practice.dataset.readyLabel=practice.textContent;
  const lineup=document.createElement('section');lineup.className='club-lineup';lineup.id='club-lineup';
  const h=document.createElement('h3');h.textContent='Tu próximo encuentro';lineup.append(h,order);const save=panel.querySelector("#club-save-lineup");if(save)lineup.append(save);if(status)lineup.append(status);lineup.append(practice);
  latest.after(roster);roster.after(lineup);if(calendar)lineup.after(calendar);
 }
 const equipment=panel.querySelector('#equipment-consequences');if(equipment){const details=document.createElement('details');const summary=document.createElement('summary');summary.textContent='Equipo tras el último encuentro';equipment.before(details);details.append(summary,equipment);latest.after(details);}
}
