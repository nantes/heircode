//! Isolated in-memory extraction experiment. No socket route, pool, saved lives,
//! score, inventory or approved production rules. Combat uses the existing engine.
use super::*;
use crate::messages::{Action,ActionType};
use serde::Serialize;

#[derive(Clone,Copy,Debug)]
pub struct Config{
 /// Whole initial-roster activation cycles, not action ticks. Both source values
 /// remain test variants because the design texts disagree about turn 5 vs 8.
 pub opening_round:u32,
 pub portal:(i32,i32),
 pub extraction_ap:i32,
 pub camping_base:Option<i32>,
}
impl Config{
 pub fn variant(opening_round:u32)->Self{Self{opening_round,portal:(5,4),extraction_ap:1,camping_base:None}}
 fn valid(&self)->bool{matches!(self.opening_round,5|8)&&(0..12).contains(&self.portal.0)&&(0..10).contains(&self.portal.1)&&self.extraction_ap>0&&self.extraction_ap<=4&&self.camping_base.is_none_or(|n|n>0)}
}
#[derive(Clone,Debug,Serialize,PartialEq)]
pub struct UnitReceipt{pub id:String,pub player:String,pub classification:String,pub final_hp:i32,pub equipped_skill:Option<SkillType>}
#[derive(Clone,Debug,Serialize,PartialEq)]
pub struct Receipt{pub reason:String,pub units:Vec<UnitReceipt>}

pub struct Experiment{
 app:AppState,
 events:broadcast::Receiver<Envelope>,
 initial:Vec<(String,String)>,
 extracted:HashMap<String,EntityState>,
 initial_equipment:HashMap<String,SkillType>,
 camping:HashMap<String,i32>,
 pub state:GameState,
 pub config:Config,
 completed_activations:u32,
 initial_size:u32,
 pub receipt:Option<Receipt>,
}
impl Experiment{
 pub fn new(state:GameState,config:Config)->Result<Self,&'static str>{
  if !config.valid()||state.teams.len()!=2||state.equipped_skills.is_empty()||state.entities.is_empty()||trial_terrain::blocked(&state,config.portal.0,config.portal.1)||state.trial_pits.contains(&config.portal){return Err("Invalid experiment configuration");}
  let mut initial=Vec::new();let mut seen=std::collections::HashSet::new();
  for t in &state.teams{for e in &t.entities{if !seen.insert(e.id.clone())||!state.entities.iter().any(|u|u.id==e.id)||e.hp<=0{return Err("Invalid initial roster");}initial.push((e.id.clone(),t.player_id.clone()));}}
  if initial.len()!=state.entities.len()||!state.entities.iter().any(|e|e.id==state.current_turn){return Err("Invalid initial roster");}
  let(tx,events)=broadcast::channel(100);let mut games=HashMap::new();games.insert("extraction".into(),Match{practice_player:None,state:state.clone(),players:state.teams.iter().map(|t|t.player_id.clone()).collect()});
  let app=AppState{connections:Mutex::new(HashMap::new()),tx,matches:Mutex::new(games),bot_matches:Mutex::new(HashMap::new()),matchmaker:Mutex::new(Matchmaker{enrolling:Default::default(),queue:VecDeque::new(),loadouts:HashMap::new(),orders:HashMap::new(),saved_choices:HashMap::new()}),#[cfg(any(feature="portable-lab",feature="durable-matches"))]checkpoint:crate::match_checkpoint::CheckpointStore::memory_fixture(),pool:None};
  Ok(Self{app,events,initial,extracted:HashMap::new(),initial_size:state.entities.len()as u32,initial_equipment:state.equipped_skills.clone(),camping:HashMap::new(),state,config,completed_activations:0,receipt:None})
 }
 pub fn round(&self)->u32{self.completed_activations/self.initial_size+1}
 pub fn portal_open(&self)->bool{self.round()>=self.config.opening_round}
 pub fn combat(&mut self,player:&str,entity:&str,kind:ActionType)->Result<(),&'static str>{
  if self.receipt.is_some(){return Err("Experiment finished");}
  if self.extracted.contains_key(entity){return Err("Individual already extracted");}
  let before=self.state.clone();let portal_was_open=self.portal_open();
  self.app.process_action(Envelope{sender_id:player.into(),message:GameMessage::Action(Action{entity_id:entity.into(),action_type:kind.clone()})},"extraction");
  let mut accepted=None;while let Ok(event)=self.events.try_recv(){if let GameMessage::GameState(state)=event.message{accepted=Some(state);}}
  let Some(state)=accepted else{return Err("Combat action rejected");};
  if state.tick<=before.tick{return Err("Combat action rejected");}
  let ended=state.current_turn!=before.current_turn||matches!(kind,ActionType::EndTurn)||state.entities.iter().all(|e|e.hp<=0);
  if ended{self.completed_activations+=1;}
  self.state=state;
  if ended&&portal_was_open{if let Some(base)=self.config.camping_base{
   if let Some(unit)=self.state.entities.iter_mut().find(|u|u.id==entity&&u.hp>0){
    if(unit.x,unit.y)==self.config.portal{let count=self.camping.entry(entity.into()).or_default();*count+=1;unit.hp=(unit.hp-base.saturating_mul(*count)).max(0);if unit.hp==0{unit.ap=0;}}
    else{self.camping.remove(entity);}
   }
   for t in &mut self.state.teams{for u in &mut t.entities{*u=self.state.entities.iter().find(|e|e.id==u.id).unwrap().clone();}}
  }}
  self.finish_if_needed("combat");
  if self.receipt.is_none(){self.app.matches.lock().unwrap().get_mut("extraction").unwrap().state=self.state.clone();}
  Ok(())
 }
 pub fn extract(&mut self,player:&str,entity:&str)->Result<(),&'static str>{
  if self.receipt.is_some(){return Err("Experiment finished");}
  if !self.portal_open(){return Err("Portal not open");}
  let index=self.state.entities.iter().position(|e|e.id==entity&&e.hp>0).ok_or("Unavailable individual")?;
  if self.state.current_turn!=entity||!self.initial.iter().any(|(id,p)|id==entity&&p==player){return Err("Not owner or turn");}
  let unit=&self.state.entities[index];if(unit.x,unit.y)!=self.config.portal{return Err("Not on portal");}if unit.ap<self.config.extraction_ap{return Err("Insufficient AP");}
  let mut removed=unit.clone();removed.ap-=self.config.extraction_ap;self.extracted.insert(entity.into(),removed);
  // Preserve stable ID and HP in the extraction ledger, remove only board presence.
  let next=(1..self.state.entities.len()).map(|offset|(index+offset)%self.state.entities.len()).find(|i|self.state.entities[*i].hp>0).map(|i|self.state.entities[i].id.clone());
  self.state.entities.remove(index);self.state.equipped_skills.remove(entity);
  for team in &mut self.state.teams{team.entities.retain(|e|e.id!=entity);if team.active_entity_id==entity{team.active_entity_id=team.entities.iter().find(|e|e.hp>0).map(|e|e.id.clone()).unwrap_or_default();}}
  self.completed_activations+=1;self.state.tick+=1;
  if let Some(next)=next{self.state.current_turn=next.clone();let actor=self.state.entities.iter_mut().find(|e|e.id==next).unwrap();actor.ap=4;skills::advance_approved_clocks(actor);for t in &mut self.state.teams{if let Some(e)=t.entities.iter_mut().find(|e|e.id==next){*e=actor.clone();t.active_entity_id=next.clone();self.state.current_team_id=t.id.clone();}}}
  self.finish_if_needed("extraction");
  if self.receipt.is_none(){self.app.matches.lock().unwrap().get_mut("extraction").unwrap().state=self.state.clone();}
  Ok(())
 }
 fn finish_if_needed(&mut self,reason:&str){
  if !self.state.teams.iter().any(|t|!t.entities.iter().any(|e|e.hp>0)){return;}
  // A team with no living board units ends this encounter. An extraction is not
  // a kill and receives no automatic winner/score/reward interpretation.
  let units=self.initial.iter().map(|(id,player)|{let saved=self.extracted.get(id);let unit=saved.or_else(||self.state.entities.iter().find(|e|&e.id==id)).unwrap();UnitReceipt{id:id.clone(),player:player.clone(),classification:if saved.is_some(){"extracted"}else if unit.hp<=0{"casualty"}else{"survivor"}.into(),final_hp:unit.hp,equipped_skill:self.initial_equipment.get(id).copied()}}).collect();
  self.receipt=Some(Receipt{reason:reason.into(),units});self.app.matches.lock().unwrap().remove("extraction");
 }
}

pub fn experiment(open:u32)->Experiment{
  let(a,mut entities)=create_player_team("a",2,2);let(b,other)=create_player_team("b",9,7);entities.extend(other);let mut state=GameState{skill_log:Default::default(),rules_version:Default::default(),combat_genes:Default::default(),tick:0,current_turn:entities[0].id.clone(),current_team_id:a.id.clone(),teams:vec![a,b],entities,equipped_skills:HashMap::new(),trial_walls:vec![],trial_debris:vec![],trial_pits:vec![]};for t in &state.teams{for e in &t.entities{state.equipped_skills.insert(e.id.clone(),skill_for_key(e.shape,false));}}
  Experiment::new(state,Config::variant(open)).unwrap()
 }

pub fn local_router()->axum::Router{
  use axum::{extract::State,routing::{get,post},response::Html,Json,Router};
  type Shared=Arc<Mutex<Experiment>>;
  fn output(e:&Experiment,error:Option<&str>)->serde_json::Value{serde_json::json!({"state":e.state,"round":e.round(),"open":e.portal_open(),"receipt":e.receipt,"extracted":e.extracted,"error":error})}
  async fn reset(State(state):State<Shared>,Json(body):Json<serde_json::Value>)->Json<serde_json::Value>{let mut e=state.lock().unwrap();let opening=body["opening"].as_u64().unwrap_or(5)as u32;if !matches!(opening,5|8){return Json(output(&e,Some("Invalid opening")));}let mut next=experiment(opening);
   if let Some(choices)=body.get("choices"){
    let Ok(choices)=serde_json::from_value::<Vec<preparation::TrialChoice>>(choices.clone())else{return Json(output(&e,Some("Invalid choices")));};
    if choices.len()!=6{return Json(output(&e,Some("Choose one ability per individual")));}
    for team in &next.state.teams{let roster=team.entities.iter().map(|u|preparation::AvailableIndividual{id:u.id.clone(),owner:team.player_id.clone(),shape:u.shape,alive:true,retired:false,locked:false}).collect::<Vec<_>>();let own=choices.iter().filter(|c|team.entities.iter().any(|u|u.id==c.individual_id)).cloned().collect::<Vec<_>>();
     if own.len()!=3{return Json(output(&e,Some("Incomplete roster")));}let Ok(prepared)=preparation::prepare(&team.player_id,&roster,own)else{return Json(output(&e,Some("Incompatible choice")));};next.state.equipped_skills.extend(prepared.equipment());
    }
    next.initial_equipment=next.state.equipped_skills.clone();next.app.matches.lock().unwrap().get_mut("extraction").unwrap().state=next.state.clone();
   }
   if let Some(orders)=body.get("orders"){
    let Ok(orders)=serde_json::from_value::<[[u8;3];2]>(orders.clone())else{return Json(output(&e,Some("Invalid activation order")));};
    if !orders.iter().all(|o|valid_trial_order(Some(*o))){return Json(output(&e,Some("Invalid activation order")));}
    for(i,order)in orders.into_iter().enumerate(){apply_trial_order(&mut next.state.teams[i],&mut next.state.entities,order);}
    next.state.current_turn=next.state.teams[0].active_entity_id.clone();next.app.matches.lock().unwrap().get_mut("extraction").unwrap().state=next.state.clone();
   }
   *e=next;Json(output(&e,None))}
  async fn action(State(state):State<Shared>,Json(body):Json<serde_json::Value>)->Json<serde_json::Value>{let mut e=state.lock().unwrap();let actor=e.state.current_turn.clone();let player=e.initial.iter().find(|(id,_)|id==&actor).map(|(_,p)|p.clone()).unwrap_or_default();if body.get("player").and_then(|p|p.as_str()).is_some_and(|p|p!=player){return Json(output(&e,Some("Not your turn")));}let result=serde_json::from_value::<ActionType>(body).map_err(|_|"Invalid action").and_then(|kind|e.combat(&player,&actor,kind));Json(output(&e,result.err()))}
  async fn extract(State(state):State<Shared>,Json(body):Json<serde_json::Value>)->Json<serde_json::Value>{let mut e=state.lock().unwrap();let actor=e.state.current_turn.clone();let player=e.initial.iter().find(|(id,_)|id==&actor).map(|(_,p)|p.clone()).unwrap_or_default();if body.get("player").and_then(|p|p.as_str()).is_some_and(|p|p!=player){return Json(output(&e,Some("Not your turn")));}let result=e.extract(&player,&actor);Json(output(&e,result.err()))}
  async fn rival(State(state):State<Shared>)->Json<serde_json::Value>{let mut e=state.lock().unwrap();if e.receipt.is_some(){return Json(output(&e,Some("Experiment finished")));}let Some((actor,action))=trial_practice::choose(&e.state,"b")else{return Json(output(&e,Some("Not rival turn")));};let result=e.combat("b",&actor,action);Json(output(&e,result.err()))}
  let state=Arc::new(Mutex::new(experiment(5)));let app=Router::new().route("/reset",post(reset)).route("/action",post(action)).route("/extract",post(extract)).route("/rival",post(rival)).layer(tower_http::cors::CorsLayer::new().allow_origin(["http://127.0.0.1:5173".parse::<axum::http::HeaderValue>().unwrap()]).allow_methods([axum::http::Method::POST]).allow_headers([axum::http::header::CONTENT_TYPE,axum::http::HeaderName::from_static("x-meow-token")])).with_state(state);
 {
 #[cfg(feature="portable-extraction")]{app}
 #[cfg(all(not(feature="portable-extraction"),feature="extraction-experiment-page"))]{app.route("/",get(||async{Html(include_str!("../../experiments/extraction/index.html"))}))}
 #[cfg(all(not(feature="portable-extraction"),not(feature="extraction-experiment-page")))]{app.route("/",get(||async{Html("<!doctype html><title>Extraction experiment</title><p>Experiment page is not packaged in this source archive.")}))}
 }
}
#[cfg(test)]mod tests{
 use super::*;
 fn pass_until_open(e:&mut Experiment){while !e.portal_open(){let id=e.state.current_turn.clone();let p=e.initial.iter().find(|(i,_)|i==&id).unwrap().1.clone();e.combat(&p,&id,ActionType::EndTurn).unwrap();}}
 #[test]fn both_source_windows_use_activations_not_action_ticks(){for open in[5,8]{let mut e=experiment(open);assert!(!e.portal_open());assert!(e.extract("a","a_unit1").is_err());pass_until_open(&mut e);assert_eq!(e.round(),open);assert_eq!(e.completed_activations,(open-1)*6);assert!(e.portal_open());}}
 #[test]fn portal_configuration_rejects_wall_or_pit(){let e=experiment(5);let mut state=e.state.clone();state.trial_pits.push((5,4));assert!(Experiment::new(state,Config::variant(5)).is_err());}
 #[test]fn legal_walk_extract_preserves_life_and_removes_target_and_turn(){
  let mut e=experiment(5);pass_until_open(&mut e);
  // Unit1 starts2,2. Spend a whole activation approaching, then one more move.
  for(x,y)in[(2,1),(3,1),(4,1),(5,1)]{e.combat("a","a_unit1",ActionType::Move{x,y}).unwrap();}
  while e.state.current_turn!="a_unit1"{let id=e.state.current_turn.clone();let p=e.initial.iter().find(|(i,_)|i==&id).unwrap().1.clone();e.combat(&p,&id,ActionType::EndTurn).unwrap();}
  for y in 2..=4{e.combat("a","a_unit1",ActionType::Move{x:5,y}).unwrap();}let hp=e.state.entities.iter().find(|u|u.id=="a_unit1").unwrap().hp;
  let before=serde_json::to_value(&e.state).unwrap();assert!(e.extract("b","a_unit1").is_err());assert_eq!(before,serde_json::to_value(&e.state).unwrap());
  e.extract("a","a_unit1").unwrap();assert_eq!(e.extracted["a_unit1"].hp,hp);assert_eq!(e.extracted["a_unit1"].ap,0);assert_eq!(e.state.current_turn,"a_unit2");assert!(!e.state.entities.iter().any(|u|u.id=="a_unit1"));
  assert!(e.extract("a","a_unit1").is_err());assert!(e.combat("a","a_unit1",ActionType::Move{x:5,y:5}).is_err());assert!(e.combat("a","a_unit2",ActionType::Attack{target_id:"a_unit1".into()}).is_err());
 }
 #[test]fn mixed_receipt_preserves_extracted_individual_after_team_elimination(){
  let seed=experiment(5);let mut state=seed.state.clone();
  state.entities.retain(|e|!e.id.ends_with('3'));for t in &mut state.teams{t.entities.retain(|e|!e.id.ends_with('3'));}
  for e in &mut state.entities{match e.id.as_str(){"a_unit1"=>{e.x=5;e.y=4;},"a_unit2"=>{e.x=7;e.y=5;e.hp=20;},"b_unit1"=>{e.x=8;e.y=5;},_=>{e.x=10;e.y=8;}}}
  state.equipped_skills.retain(|id,_|!id.ends_with('3'));for t in &mut state.teams{for e in &mut t.entities{*e=state.entities.iter().find(|u|u.id==e.id).unwrap().clone();}}
  let mut e=Experiment::new(state,Config::variant(5)).unwrap();pass_until_open(&mut e);e.extract("a","a_unit1").unwrap();assert!(e.receipt.is_none());
  e.combat("a","a_unit2",ActionType::EndTurn).unwrap();e.combat("b","b_unit1",ActionType::Attack{target_id:"a_unit2".into()}).unwrap();
  let receipt=e.receipt.as_ref().unwrap();assert_eq!(receipt.units.len(),4);
  assert_eq!(receipt.units.iter().find(|u|u.id=="a_unit1").unwrap().classification,"extracted");assert_eq!(receipt.units.iter().find(|u|u.id=="a_unit1").unwrap().final_hp,100);assert_eq!(receipt.units.iter().find(|u|u.id=="a_unit1").unwrap().equipped_skill,Some(SkillType::FiloEstocada));
  assert_eq!(receipt.units.iter().filter(|u|u.classification=="casualty").count(),1);assert_eq!(receipt.units.iter().filter(|u|u.classification=="survivor").count(),2);
  assert!(e.combat("b","b_unit1",ActionType::EndTurn).is_err());
 }
 #[test]fn last_board_unit_extracts_without_inventing_kill_or_winner(){
  let seed=experiment(8);let mut state=seed.state.clone();state.entities.retain(|e|e.id.ends_with('1'));state.equipped_skills.retain(|id,_|id.ends_with('1'));
  state.entities[0].x=5;state.entities[0].y=4;for t in &mut state.teams{t.entities.retain(|e|e.id.ends_with('1'));for e in &mut t.entities{*e=state.entities.iter().find(|u|u.id==e.id).unwrap().clone();}}
  let mut e=Experiment::new(state,Config::variant(8)).unwrap();pass_until_open(&mut e);e.extract("a","a_unit1").unwrap();let receipt=e.receipt.as_ref().unwrap();assert_eq!(receipt.reason,"extraction");assert_eq!(receipt.units.iter().filter(|u|u.classification=="extracted").count(),1);assert_eq!(receipt.units.iter().filter(|u|u.classification=="casualty").count(),0);
 }

 #[test]fn teleport_changes_portal_access_but_never_extracts_the_other_individual(){
  let seed=experiment(5);let mut state=seed.state.clone();
  state.entities.iter_mut().find(|e|e.id=="a_unit3").map(|e|{e.x=4;e.y=4;});state.entities.iter_mut().find(|e|e.id=="b_unit1").map(|e|{e.x=5;e.y=4;});
  state.equipped_skills.insert("a_unit3".into(),SkillType::OrbeTeleport);state.current_turn="a_unit3".into();
  for t in &mut state.teams{for e in &mut t.entities{*e=state.entities.iter().find(|u|u.id==e.id).unwrap().clone();}if t.player_id=="a"{t.active_entity_id="a_unit3".into();}}
  let mut e=Experiment::new(state,Config::variant(5)).unwrap();pass_until_open(&mut e);assert_eq!(e.state.current_turn,"a_unit3");assert!(e.extract("a","a_unit3").is_err());
  e.combat("a","a_unit3",ActionType::SkillE{target_id:"b_unit1".into()}).unwrap();e.extract("a","a_unit3").unwrap();assert_eq!(e.extracted["a_unit3"].hp,100);assert_eq!(e.extracted["a_unit3"].ap,1);
  let rival=e.state.entities.iter().find(|u|u.id=="b_unit1").unwrap();assert_eq!((rival.x,rival.y,rival.hp),(4,4,100));assert!(!e.extracted.contains_key("b_unit1"));
 }

 #[test]fn ally_push_opens_portal_for_threatened_companion_not_an_automatic_escape(){
  for help in[false,true]{
   let seed=experiment(5);let mut state=seed.state.clone();
   for e in &mut state.entities{match e.id.as_str(){"a_unit1"=>{e.x=4;e.y=4;},"a_unit2"=>{e.x=5;e.y=3;e.hp=20;},"a_unit3"=>{e.x=2;e.y=2;},"b_unit1"=>{e.x=5;e.y=4;},"b_unit2"=>{e.x=9;e.y=8;},_=>{e.x=10;e.y=8;}}}
   for t in &mut state.teams{for e in &mut t.entities{*e=state.entities.iter().find(|u|u.id==e.id).unwrap().clone();}}
   let mut e=Experiment::new(state,Config::variant(5)).unwrap();pass_until_open(&mut e);
   if help{e.combat("a","a_unit1",ActionType::SkillQ{target_id:"b_unit1".into()}).unwrap();}
   e.combat("a","a_unit1",ActionType::EndTurn).unwrap();
   let movement=e.combat("a","a_unit2",ActionType::Move{x:5,y:4});
   if help{
    movement.unwrap();assert!(!e.extracted.contains_key("a_unit2"));e.extract("a","a_unit2").unwrap();assert_eq!(e.extracted["a_unit2"].hp,20);assert!(e.receipt.is_none());
   }else{assert!(movement.is_err());e.combat("a","a_unit2",ActionType::EndTurn).unwrap();}
   e.combat("a","a_unit3",ActionType::EndTurn).unwrap();
   if help{let before=serde_json::to_value(&e.state).unwrap();assert!(e.combat("b","b_unit1",ActionType::Attack{target_id:"a_unit2".into()}).is_err());assert_eq!(before,serde_json::to_value(&e.state).unwrap());}
   else{let(actor,action)=trial_practice::choose(&e.state,"b").unwrap();e.combat("b",&actor,action).unwrap();assert_eq!(e.state.entities.iter().find(|u|u.id=="a_unit2").unwrap().hp,0);}
   if help{let(actor,action)=trial_practice::choose(&e.state,"b").unwrap();e.combat("b",&actor,action).unwrap();assert_eq!(e.extracted["a_unit2"].hp,20);}
  }
 }

 #[test]fn casualty_skips_activation_without_accelerating_either_opening_variant(){
  for open in[5,8]{let seed=experiment(open);let mut state=seed.state.clone();
   // One opponent dies before its first activation; surviving team remains active.
   state.entities.iter_mut().find(|e|e.id=="a_unit1").map(|e|{e.x=4;e.y=4;});state.entities.iter_mut().find(|e|e.id=="b_unit1").map(|e|{e.x=5;e.y=4;e.hp=20;});
   for t in &mut state.teams{for e in &mut t.entities{*e=state.entities.iter().find(|u|u.id==e.id).unwrap().clone();}}
   let mut e=Experiment::new(state,Config::variant(open)).unwrap();e.combat("a","a_unit1",ActionType::Attack{target_id:"b_unit1".into()}).unwrap();assert_eq!(e.completed_activations,0);assert!(!e.portal_open());
   pass_until_open(&mut e);assert_eq!(e.completed_activations,(open-1)*6);assert_eq!(e.round(),open);assert_eq!(e.state.entities.iter().find(|u|u.id=="b_unit1").unwrap().hp,0);assert_ne!(e.state.current_turn,"b_unit1");
   assert!(e.receipt.is_none());assert!(e.extracted.is_empty());
  }
 }
 #[test]fn exit_with_insufficient_ap_is_atomic(){
  let seed=experiment(5);let mut state=seed.state.clone();state.entities[0].x=5;state.entities[0].y=4;for t in &mut state.teams{for e in &mut t.entities{*e=state.entities.iter().find(|u|u.id==e.id).unwrap().clone();}}
  let mut config=Config::variant(5);config.extraction_ap=3;let mut e=Experiment::new(state,config).unwrap();pass_until_open(&mut e);e.combat("a","a_unit1",ActionType::SkillQ{target_id:"b_unit1".into()}).unwrap_err();
  // A legal self skill on another fixture would change loadout. Instead use two
  // legal moves to leave and return, retaining the same individual and position.
  e.combat("a","a_unit1",ActionType::Move{x:6,y:4}).unwrap();e.combat("a","a_unit1",ActionType::Move{x:5,y:4}).unwrap();let before=serde_json::to_value(&e.state).unwrap();let rounds=e.completed_activations;
  assert_eq!(e.extract("a","a_unit1"),Err("Insufficient AP"));assert_eq!(serde_json::to_value(&e.state).unwrap(),before);assert_eq!(e.completed_activations,rounds);assert!(e.extracted.is_empty());
 }

 #[tokio::test]
 #[ignore="manual loopback extraction harness; runs until stopped"]
 async fn extraction_playable_local_harness(){
  let app=local_router();
  let listener=tokio::net::TcpListener::bind("127.0.0.1:3012").await.unwrap();println!("Local isolated extraction experiment: http://127.0.0.1:3012");axum::serve(listener,app).await.unwrap();
 }

 #[test]fn rescue_depends_on_activation_order_not_a_team_bonus(){
  for opening in[5,8]{for threatened_first in[false,true]{
   let seed=experiment(opening);let mut state=seed.state.clone();
   for e in &mut state.entities{match e.id.as_str(){"a_unit1"=>{e.x=4;e.y=4;},"a_unit2"=>{e.x=5;e.y=3;e.hp=20;},"a_unit3"=>{e.x=2;e.y=2;},"b_unit1"=>{e.x=5;e.y=4;},"b_unit2"=>{e.x=9;e.y=8;},_=>{e.x=10;e.y=8;}}}
   if threatened_first{state.entities.swap(0,1);state.teams[0].entities.swap(0,1);state.current_turn="a_unit2".into();state.teams[0].active_entity_id="a_unit2".into();}
   for t in &mut state.teams{for e in &mut t.entities{*e=state.entities.iter().find(|u|u.id==e.id).unwrap().clone();}}
   let mut e=Experiment::new(state,Config::variant(opening)).unwrap();pass_until_open(&mut e);
   if threatened_first{assert!(e.combat("a","a_unit2",ActionType::Move{x:5,y:4}).is_err());e.combat("a","a_unit2",ActionType::EndTurn).unwrap();}
   e.combat("a","a_unit1",ActionType::SkillQ{target_id:"b_unit1".into()}).unwrap();e.combat("a","a_unit1",ActionType::EndTurn).unwrap();
   if !threatened_first{e.combat("a","a_unit2",ActionType::Move{x:5,y:4}).unwrap();e.extract("a","a_unit2").unwrap();}
   e.combat("a","a_unit3",ActionType::EndTurn).unwrap();
   for _ in 0..8{if !e.state.current_turn.starts_with("b_"){break;}let(actor,action)=trial_practice::choose(&e.state,"b").unwrap();e.combat("b",&actor,action).unwrap();if e.receipt.is_some(){break;}}
   if threatened_first{assert!(!e.extracted.contains_key("a_unit2"));assert_eq!(e.state.entities.iter().find(|u|u.id=="a_unit2").unwrap().hp,0);}
   else{assert_eq!(e.extracted["a_unit2"].hp,20);assert!(!e.state.entities.iter().any(|u|u.id=="a_unit2"));}
  }}
 }

 #[test]fn threatened_square_equipment_changes_risk_without_hidden_synergy(){
  for skill in[SkillType::PlacaFortaleza,SkillType::PlacaPulso]{
   let seed=experiment(5);let mut state=seed.state.clone();state.entities.swap(0,1);state.teams[0].entities.swap(0,1);state.current_turn="a_unit2".into();state.equipped_skills.insert("a_unit2".into(),skill);
   for e in &mut state.entities{match e.id.as_str(){"a_unit1"=>{e.x=4;e.y=4;},"a_unit2"=>{e.x=5;e.y=3;e.hp=24;},"a_unit3"=>{e.x=2;e.y=2;},"b_unit1"=>{e.x=5;e.y=4;},"b_unit2"=>{e.x=9;e.y=8;},_=>{e.x=10;e.y=8;}}}
   for t in &mut state.teams{for e in &mut t.entities{*e=state.entities.iter().find(|u|u.id==e.id).unwrap().clone();}}
   let mut e=Experiment::new(state,Config::variant(5)).unwrap();pass_until_open(&mut e);
   let action=if skill==SkillType::PlacaFortaleza{ActionType::SkillQ{target_id:"a_unit2".into()}}else{ActionType::SkillE{target_id:"b_unit1".into()}};
   e.combat("a","a_unit2",action).unwrap();
   if skill==SkillType::PlacaPulso{assert_eq!(e.state.entities.iter().find(|u|u.id=="a_unit2").unwrap().hp,4);assert_eq!(e.state.entities.iter().find(|u|u.id=="b_unit1").unwrap().hp,80);e.combat("a","a_unit2",ActionType::Move{x:5,y:4}).unwrap();assert!(e.extract("a","a_unit2").is_err());assert!(!e.extracted.contains_key("a_unit2"));assert_eq!(e.state.current_turn,"a_unit1");}
   else{
    assert_eq!(e.state.entities.iter().find(|u|u.id=="a_unit2").unwrap().hp,24);e.combat("a","a_unit2",ActionType::EndTurn).unwrap();e.combat("a","a_unit1",ActionType::EndTurn).unwrap();e.combat("a","a_unit3",ActionType::EndTurn).unwrap();
    let(actor,action)=trial_practice::choose(&e.state,"b").unwrap();e.combat("b",&actor,action).unwrap();let saved=e.state.entities.iter().find(|u|u.id=="a_unit2").unwrap();assert_eq!(saved.hp,3);assert!(!e.extracted.contains_key("a_unit2"));
   }
  }
 }

 #[test]fn mixed_sequence_matrix_never_reintroduces_extracted_individuals(){
  let mut exits=0;let mut finished=0;
  for seed in 0..120u64{let opening=if seed%2==0{5}else{8};let mut e=experiment(opening);pass_until_open(&mut e);let mut rng=seed+1;
   for _ in 0..350{
    if e.receipt.is_some(){finished+=1;break;}rng=rng.wrapping_mul(6364136223846793005).wrapping_add(1);
    let actor=e.state.current_turn.clone();let player=e.initial.iter().find(|(id,_)|id==&actor).unwrap().1.clone();
    let unit=e.state.entities.iter().find(|u|u.id==actor).unwrap().clone();let before=e.extracted.clone();
    if (unit.x,unit.y)==e.config.portal&&unit.ap>=e.config.extraction_ap{e.extract(&player,&actor).unwrap();exits+=1;}
    else if rng%3==0{
     let dx=(e.config.portal.0-unit.x).signum();let dy=(e.config.portal.1-unit.y).signum();let(x,y)=if dx!=0{(unit.x+dx,unit.y)}else{(unit.x,unit.y+dy)};
     if e.combat(&player,&actor,ActionType::Move{x,y}).is_err(){e.combat(&player,&actor,ActionType::EndTurn).unwrap();}
    }else{let(id,action)=trial_practice::choose(&e.state,&player).unwrap();if e.combat(&player,&id,action).is_err(){e.combat(&player,&id,ActionType::EndTurn).unwrap();}}
    for(id,saved)in &before{let now=&e.extracted[id];assert_eq!(serde_json::to_value(saved).unwrap(),serde_json::to_value(now).unwrap());}
    for id in e.extracted.keys(){assert!(!e.state.entities.iter().any(|u|&u.id==id));assert!(!e.state.teams.iter().any(|t|t.entities.iter().any(|u|&u.id==id)||&t.active_entity_id==id));assert_ne!(&e.state.current_turn,id);}
    let mut occupied=std::collections::HashSet::new();for u in e.state.entities.iter().filter(|u|u.hp>0){assert!(occupied.insert((u.x,u.y)));assert!((0..12).contains(&u.x)&&(0..10).contains(&u.y));}
    if let Some(receipt)=&e.receipt{assert_eq!(receipt.units.len(),e.initial.len());for id in e.extracted.keys(){assert_eq!(receipt.units.iter().find(|u|&u.id==id).unwrap().classification,"extracted");}}
   }
  }
  println!("Extraction matrix:120 deterministic sequences, {exits} exits, {finished} finished before cap");assert!(exits>0);assert!(finished>0);
 }

 #[test]fn all_equipment_and_order_preparations_preserve_individual_identity(){
  let orders=[[0,1,2],[0,2,1],[1,0,2],[1,2,0],[2,0,1],[2,1,0]];let mut count=0;
  for mask in 0..64{for left in orders{for right in orders{
   let seed=experiment(5);let mut state=seed.state.clone();for(i,u)in state.entities.iter().enumerate(){state.equipped_skills.insert(u.id.clone(),skill_for_key(u.shape,mask&(1<<i)!=0));}
   let equipment=state.equipped_skills.clone();apply_trial_order(&mut state.teams[0],&mut state.entities,left);apply_trial_order(&mut state.teams[1],&mut state.entities,right);state.current_turn=state.teams[0].active_entity_id.clone();
   let e=Experiment::new(state,Config::variant(5)).unwrap();assert_eq!(e.state.equipped_skills,equipment);assert_eq!(e.state.current_turn,format!("a_unit{}",left[0]+1));
   for(team,order,positions)in[(&e.state.teams[0],left,[(2,2),(3,2),(2,3)]),(&e.state.teams[1],right,[(9,7),(10,7),(9,8)])]{for(slot,u)in team.entities.iter().enumerate(){assert_eq!(u.id,format!("{}_unit{}",team.player_id,order[slot]+1));assert_eq!((u.x,u.y),positions[slot]);assert_eq!(e.initial_equipment[&u.id],equipment[&u.id]);}}
   count+=1;
  }}}assert_eq!(count,2304);
 }

 #[test]fn optional_portal_drain_ignores_defense_escalates_and_never_extracts(){
  let seed=experiment(5);let mut state=seed.state.clone();state.entities.iter_mut().find(|u|u.id=="a_unit2").map(|u|{u.x=5;u.y=4;});state.current_turn="a_unit2".into();
  for t in &mut state.teams{for u in &mut t.entities{*u=state.entities.iter().find(|e|e.id==u.id).unwrap().clone();}}
  let mut config=Config::variant(5);config.camping_base=Some(20);let mut e=Experiment::new(state,config).unwrap();pass_until_open(&mut e);
  // Opening is tested independently. Begin this comparison with100HP at opening.
  let starting=e.state.entities.iter().find(|u|u.id=="a_unit2").unwrap().hp;
  e.combat("a","a_unit2",ActionType::SkillQ{target_id:"a_unit2".into()}).unwrap();e.combat("a","a_unit2",ActionType::EndTurn).unwrap();assert_eq!(e.state.entities.iter().find(|u|u.id=="a_unit2").unwrap().hp,starting-20);
  while e.state.current_turn!="a_unit2"{let id=e.state.current_turn.clone();let p=e.initial.iter().find(|(i,_)|i==&id).unwrap().1.clone();e.combat(&p,&id,ActionType::EndTurn).unwrap();}
  e.combat("a","a_unit2",ActionType::EndTurn).unwrap();assert_eq!(e.state.entities.iter().find(|u|u.id=="a_unit2").unwrap().hp,starting-60);assert!(e.extracted.is_empty());
 }

 #[test]fn optional_drain_can_kill_camper_but_exit_does_not_pay_damage(){
  for exit in[false,true]{let seed=experiment(5);let mut state=seed.state.clone();state.entities[0].x=5;state.entities[0].y=4;for t in &mut state.teams{for u in &mut t.entities{*u=state.entities.iter().find(|e|e.id==u.id).unwrap().clone();}}
   let mut config=Config::variant(5);config.camping_base=Some(100);let mut e=Experiment::new(state,config).unwrap();pass_until_open(&mut e);assert_eq!(e.state.entities[0].hp,100);
   if exit{e.extract("a","a_unit1").unwrap();assert_eq!(e.extracted["a_unit1"].hp,100);}
   else{e.combat("a","a_unit1",ActionType::EndTurn).unwrap();assert_eq!(e.state.entities.iter().find(|u|u.id=="a_unit1").unwrap().hp,0);assert_ne!(e.state.current_turn,"a_unit1");assert!(e.extracted.is_empty());assert!(e.receipt.is_none());}
  }
 }

}
