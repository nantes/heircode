import type{Envelope,GameState,SkillType}from'./messages';
/** Opt-in loopback-only adapter to isolated test harness. Never uses saved routes. */
export class ExtractionSocket{
 private listeners:((e:Envelope)=>void)[]=[];private connections:((ok:boolean)=>void)[]=[];private owner='';private queue=Promise.resolve();private finished=false;
 onMessage(f:(e:Envelope)=>void){this.listeners.push(f)}onConnection(f:(ok:boolean)=>void){this.connections.push(f)}
 private emit(message:Envelope['message']){this.listeners.forEach(f=>f({sender_id:'extraction',message}))}
 sendMessage(env:Envelope){this.owner=env.sender_id;
  if(env.message.type==='PracticeJoin'||env.message.type==='matchmaking_join'){
   const loadout=env.message.payload.loadout;if(!loadout)return;const order=env.message.payload.order||[0,1,2];
   const defaultSkills:SkillType[]=['FiloEstocada','PlacaFortaleza','OrbeSingularidad'];
   // Keep the isolated fixture's shapes, validate all choices at its preparation boundary.
   this.request('/reset',{opening:Number(new URLSearchParams(location.search).get('opening')||5),orders:[order,[0,1,2]],choices:[...loadout.map((ability,i)=>({individual_id:`a_unit${i+1}`,ability})),...defaultSkills.map((ability,i)=>({individual_id:`b_unit${i+1}`,ability}))]},true);
  }else if(env.message.type==='Action')this.request('/action',{...env.message.payload.action_type,player:'a'});
 }
 extract(){this.request('/extract',{player:'a'})}rival(){this.request('/rival',{})}
 private request(path:string,body:unknown,start=false){this.queue=this.queue.then(async()=>{
  if(this.finished&&!start)return;try{const r=await fetch((new URLSearchParams(location.search).get('portable')==='1'?location.origin:'http://127.0.0.1:3012')+path,{method:'POST',headers:{'Content-Type':'application/json','X-Meow-Token':new URLSearchParams(location.search).get('token')||''},body:JSON.stringify(body)});if(!r.ok)throw Error('No response');const v=await r.json();
   if(start&&v.error){this.emit({type:'ActionRejected',payload:{entity_id:'preparation',code:v.error}});return;}
   if(start){this.finished=false;}
   if(start)this.emit({type:'match_found',payload:{session_id:'extraction',opponent_name:'Extracción efímera local'}});
   const state:GameState=v.state;state.teams?.forEach(t=>{if(t.player_id==='a')t.player_id=this.owner});
   this.emit({type:'GameState',payload:state});this.emit({type:'ExtractionReport',payload:v});if(v.receipt)this.finished=true;
  }catch{this.connections.forEach(f=>f(false))}
 }).catch(()=>this.connections.forEach(f=>f(false)))}
}
