use super::*;
pub(crate) fn app()->AppState {AppState{connections:Mutex::new(HashMap::new()),tx:tokio::sync::broadcast::channel(32).0,matches:Mutex::new(HashMap::new()),bot_matches:Mutex::new(HashMap::new()),matchmaker:Mutex::new(Matchmaker{enrolling:Default::default(),saved_choices:Default::default(),orders:Default::default(),loadouts:Default::default(),queue:Default::default()}),pool:None,#[cfg(any(feature="durable-matches",feature="portable-lab"))]checkpoint:crate::match_checkpoint::CheckpointStore::memory_fixture()}}
fn join(app:&AppState,p:&str){app.process_matchmaking(Envelope{sender_id:p.into(),message:GameMessage::MatchmakingJoin{mode:"season".into(),loadout:None,order:None,tier:None}});}
#[test]fn adversarial_names_create_distinct_matches_without_overwrite(){let a=app();for p in ["a","b_c","a_b","c"]{join(&a,p);}let games=a.matches.lock().unwrap();assert_eq!(games.len(),2);let mut pairs=games.values().map(|g|g.players.clone()).collect::<Vec<_>>();pairs.sort();assert_eq!(pairs,vec![vec!["a".to_string(),"b_c".to_string()],vec!["a_b".to_string(),"c".to_string()]]);}
#[test]fn missing_equipped_actor_rejects_without_poisoning(){let a=app();join(&a,"alice");join(&a,"bob");let(sid,id)={let mut games=a.matches.lock().unwrap();let(sid,g)=games.iter_mut().next().unwrap();let id=g.state.current_turn.clone();g.state.equipped_skills.insert(id.clone(),crate::skills::SkillType::FiloEstocada);g.state.entities.retain(|u|u.id!=id);(sid.clone(),id)};let mut rx=a.tx.subscribe();a.process_action_at(Envelope{sender_id:"alice".into(),message:GameMessage::Action(crate::messages::Action{entity_id:id,action_type:ActionType::SkillQ{target_id:"bob_unit1".into()}})},&sid,Some(0));assert!(!a.matches.is_poisoned());assert!(matches!(rx.try_recv().unwrap().message,GameMessage::ActionRejected{code,..} if code=="InvalidStoredState"));assert_eq!(a.matches.lock().unwrap()[&sid].state.tick,0);}

#[cfg(feature="durable-matches")]
#[test]fn checkpoint_refuses_regression_same_tick_conflict_and_terminal_conflict(){
 let a=app();join(&a,"alice");join(&a,"bob");let mut g=a.matches.lock().unwrap().values().next().unwrap().clone();let store=crate::match_checkpoint::CheckpointStore::memory_fixture();g.state.tick=5;store.checkpoint("guard",&g,None).unwrap();
 g.state.tick=4;assert!(store.checkpoint("guard",&g,None).is_err());g.state.tick=5;let hp=g.state.entities[0].hp;g.state.entities[0].hp-=1;assert!(store.checkpoint("guard",&g,None).is_err());g.state.entities[0].hp=hp;
 let win=GameMessage::GameOver{winner_id:"alice".into(),score:0,surrender:None};let lose=GameMessage::GameOver{winner_id:"bob".into(),score:0,surrender:None};store.checkpoint("guard",&g,Some(&win)).unwrap();assert!(store.checkpoint("guard",&g,Some(&lose)).is_err());assert!(store.checkpoint("guard",&g,None).is_err());store.checkpoint("guard",&g,Some(&win)).unwrap();g.state.tick=6;assert!(store.checkpoint("guard",&g,Some(&win)).is_err());
}

#[cfg(feature="durable-matches")]
#[tokio::test]
#[ignore="new isolated PostgreSQL only"]
async fn own_checkpoint_restores_recorded_skill_events(){
 let url=std::env::var("DATABASE_URL").unwrap();let pool=sqlx::PgPool::connect(&url).await.unwrap();crate::match_checkpoint::migrate(&pool).await.unwrap();crate::club::migrate(&pool).await.unwrap();let mut a=app();a.pool=Some(pool.clone());a.checkpoint=crate::match_checkpoint::CheckpointStore::database(url);let a=Arc::new(a);
 for player in ["equipment_demo_a","equipment_demo_b"]{let id:i32=sqlx::query_scalar("SELECT entity_id FROM lab_owned_units WHERE player_id=$1 ORDER BY entity_id LIMIT 1").bind(player).fetch_one(&pool).await.unwrap();crate::lab_equipment::edit(&pool,player,id,Some(&format!("{player}_filo_1")),Some(crate::skills::SkillType::FiloEstocada)).await.unwrap();crate::lab::join_selected(&a,player,vec![crate::preparation::TrialChoice{individual_id:id.to_string(),ability:crate::skills::SkillType::FiloEstocada}]).await.unwrap();}
 let(sid,mut g)={let games=a.matches.lock().unwrap();let(sid,g)=games.iter().next().unwrap();(sid.clone(),g.clone())};assert_eq!(g.state.rules_version,crate::skills::ORIGINAL_RULES,"a newly created encounter starts on the original rules");g.state.rules_version=1;
 let caster=g.state.teams[0].entities[0].id.clone();let target=g.state.teams[1].entities[0].id.clone();
 let event=crate::skills::SkillEvent{tick:g.state.tick+1,caster_id:caster,skill:crate::skills::SkillType::FiloEstocada,target_id:target.clone(),changes:vec![crate::skills::SkillChange{entity_id:target,hp_before:10,hp_after:7,from:(4,4),to:(4,4),..Default::default()}]};
 g.state.tick+=1;g.state.skill_log.push(event.clone());a.checkpoint.checkpoint(&sid,&g,None).unwrap();
 let restored=Arc::new(app());assert_eq!(crate::match_checkpoint::restore(&pool,&restored).await.unwrap(),1);
 let games=restored.matches.lock().unwrap();let back=&games[&sid];assert_eq!(back.state.skill_log,vec![event]);assert_eq!(back.state.rules_version,1);assert_eq!(back.state.tick,g.state.tick);
 }
#[tokio::test]
#[ignore="new isolated PostgreSQL only"]
async fn own_database_checkpoint_guards(){
 use sqlx::Row;
 let url=std::env::var("DATABASE_URL").unwrap();let pool=sqlx::PgPool::connect(&url).await.unwrap();crate::match_checkpoint::migrate(&pool).await.unwrap();crate::club::migrate(&pool).await.unwrap();let mut a=app();a.pool=Some(pool.clone());a.checkpoint=crate::match_checkpoint::CheckpointStore::database(url);let a=Arc::new(a);
 for player in ["equipment_demo_a","equipment_demo_b"]{let id:i32=sqlx::query_scalar("SELECT entity_id FROM lab_owned_units WHERE player_id=$1 ORDER BY entity_id LIMIT 1").bind(player).fetch_one(&pool).await.unwrap();crate::lab_equipment::edit(&pool,player,id,Some(&format!("{player}_filo_1")),Some(crate::skills::SkillType::FiloEstocada)).await.unwrap();crate::lab::join_selected(&a,player,vec![crate::preparation::TrialChoice{individual_id:id.to_string(),ability:crate::skills::SkillType::FiloEstocada}]).await.unwrap();}
 let restored=Arc::new(app());assert_eq!(crate::match_checkpoint::restore(&pool,&restored).await.unwrap(),1);
 let (restore_id,restore_payload)={let games=a.matches.lock().unwrap();let(id,g)=games.iter().next().unwrap();(id.clone(),serde_json::to_value(g).unwrap())};let mut corrupt=restore_payload.clone();corrupt["state"]["entities"].as_array_mut().unwrap().remove(0);sqlx::query("UPDATE lab_checkpoints SET payload=$2 WHERE match_id=$1").bind(&restore_id).bind(corrupt).execute(&pool).await.unwrap();let rejected=Arc::new(app());assert!(crate::match_checkpoint::restore(&pool,&rejected).await.is_err());assert!(rejected.matches.lock().unwrap().is_empty());sqlx::query("UPDATE lab_checkpoints SET payload=$2 WHERE match_id=$1").bind(&restore_id).bind(&restore_payload).execute(&pool).await.unwrap();
 let mut impersonated=restore_payload.clone();impersonated["players"][0]="foreign-owner".into();impersonated["state"]["teams"][0]["player_id"]="foreign-owner".into();sqlx::query("UPDATE lab_checkpoints SET payload=$2 WHERE match_id=$1").bind(&restore_id).bind(impersonated).execute(&pool).await.unwrap();let rejected=Arc::new(app());assert!(crate::match_checkpoint::restore(&pool,&rejected).await.unwrap_err().contains("enrollment"));assert!(rejected.matches.lock().unwrap().is_empty());sqlx::query("UPDATE lab_checkpoints SET payload=$2 WHERE match_id=$1").bind(&restore_id).bind(&restore_payload).execute(&pool).await.unwrap();
 let(sid,mut g)={let games=a.matches.lock().unwrap();let(sid,g)=games.iter().next().unwrap();(sid.clone(),g.clone())};g.state.tick=5;a.checkpoint.checkpoint(&sid,&g,None).unwrap();g.state.tick=4;assert!(a.checkpoint.checkpoint(&sid,&g,None).is_err());g.state.tick=5;g.state.entities[0].hp-=1;assert!(a.checkpoint.checkpoint(&sid,&g,None).is_err());g.state.entities[0].hp+=1;
 let winner=GameMessage::GameOver{winner_id:"equipment_demo_a".into(),score:0,surrender:None};let other=GameMessage::GameOver{winner_id:"equipment_demo_b".into(),score:0,surrender:None};a.checkpoint.checkpoint(&sid,&g,Some(&winner)).unwrap();assert!(a.checkpoint.checkpoint(&sid,&g,Some(&other)).is_err());a.checkpoint.checkpoint(&sid,&g,Some(&winner)).unwrap();
 let row=sqlx::query("SELECT c.payload,r.message FROM lab_checkpoints c JOIN lab_pending_results r ON r.match_id=c.match_id WHERE c.match_id=$1").bind(&sid).fetch_one(&pool).await.unwrap();let saved:serde_json::Value=row.get("payload");let result:serde_json::Value=row.get("message");assert_eq!(saved["state"]["tick"],5);assert_eq!(result["payload"]["winner_id"],"equipment_demo_a");let fork_sid="own-fork-checkpoint";sqlx::query("INSERT INTO lab_matches(id,state)VALUES($1,'active')").bind(fork_sid).execute(&pool).await.unwrap();sqlx::query("INSERT INTO lab_checkpoints(match_id,payload)VALUES($1,$2)").bind(fork_sid).bind(serde_json::to_value(&g).unwrap()).execute(&pool).await.unwrap();let mut left=g.clone();left.state.tick=6;left.state.entities[0].x=1;let mut right=g.clone();right.state.tick=6;right.state.entities[0].x=3;let url=std::env::var("DATABASE_URL").unwrap();let url2=url.clone();let one=tokio::task::spawn_blocking(move||crate::match_checkpoint::CheckpointStore::database(url).checkpoint(fork_sid,&left,None));let two=tokio::task::spawn_blocking(move||crate::match_checkpoint::CheckpointStore::database(url2).checkpoint(fork_sid,&right,None));let(one,two)=tokio::join!(one,two);let(one,two)=(one.unwrap(),two.unwrap());assert_ne!(one.is_ok(),two.is_ok(),"exactly one conflicting writer must commit");let payload:serde_json::Value=sqlx::query_scalar("SELECT payload FROM lab_checkpoints WHERE match_id=$1").bind(fork_sid).fetch_one(&pool).await.unwrap();assert_eq!(payload["state"]["tick"],6);println!("OWN FORK PASS: two independent database stores submit different tick6 successors; exactly one commits. Not a lease/ownership guarantee.");
pool.close().await;println!("OWN PG GUARDS PASS: stale/same-tick/conflicting terminal rejected; exact terminal retry accepted; stored tick/winner unchanged.");
}

#[cfg(feature="durable-matches")]
#[test]fn failure_latch_prevents_queue_and_practice_entry(){let a=app();a.checkpoint.block_writes();let mut rx=a.tx.subscribe();join(&a,"alice");a.start_practice("alice",[crate::skills::SkillType::FiloEstocada,crate::skills::SkillType::PlacaFortaleza,crate::skills::SkillType::OrbeSingularidad],None);assert!(a.matches.lock().unwrap().is_empty());assert!(a.matchmaker.lock().unwrap().queue.is_empty());for _ in 0..2{assert!(matches!(rx.try_recv().unwrap().message,GameMessage::ActionRejected{code,..} if code=="CheckpointUnavailable"));}}

#[cfg(feature="durable-matches")]
#[test]fn restore_rejects_missing_duplicate_and_inconsistent_entities(){let a=app();join(&a,"alice");join(&a,"bob");let g=a.matches.lock().unwrap().values().next().unwrap().clone();assert!(crate::match_checkpoint::validate_restored_match(&g).is_ok());let mut bad=g.clone();bad.state.entities.remove(0);assert!(crate::match_checkpoint::validate_restored_match(&bad).is_err());let mut bad=g.clone();bad.state.entities.push(bad.state.entities[0].clone());assert!(crate::match_checkpoint::validate_restored_match(&bad).is_err());let mut bad=g.clone();bad.state.teams[0].entities[0].hp-=1;assert!(crate::match_checkpoint::validate_restored_match(&bad).is_err());let mut bad=g.clone();bad.state.current_turn="absent".into();assert!(crate::match_checkpoint::validate_restored_match(&bad).is_err());let mut bad=g.clone();bad.state.current_team_id=g.state.teams[1].id.clone();assert!(crate::match_checkpoint::validate_restored_match(&bad).is_err());}

#[cfg(feature="durable-matches")]
#[tokio::test]
#[ignore="new isolated PostgreSQL with MEOW_LAB unset"]
async fn own_failed_checkpoint_never_writes_ranking(){
 assert!(!crate::lab::enabled());let url=std::env::var("DATABASE_URL").unwrap();let pool=sqlx::PgPool::connect(&url).await.unwrap();crate::match_checkpoint::migrate(&pool).await.unwrap();let mut a=app();a.pool=Some(pool.clone());a.checkpoint=crate::match_checkpoint::CheckpointStore::database(url);join(&a,"score-a");join(&a,"score-b");let(sid,actor,target)={let mut games=a.matches.lock().unwrap();let(sid,g)=games.iter_mut().next().unwrap();for unit in &mut g.state.entities{if unit.id==g.state.current_turn{unit.x=3;unit.y=3;}else{unit.hp=0;unit.ap=0;}}g.state.entities[3].hp=1;g.state.entities[3].x=4;g.state.entities[3].y=3;for team in &mut g.state.teams{for unit in &mut team.entities{*unit=g.state.entities.iter().find(|e|e.id==unit.id).unwrap().clone();}}(sid.clone(),g.state.current_turn.clone(),g.state.entities[3].id.clone())};let mut rx=a.tx.subscribe();a.process_action_at(Envelope{sender_id:"score-a".into(),message:GameMessage::Action(crate::messages::Action{entity_id:actor,action_type:ActionType::Attack{target_id:target}})},&sid,Some(0));assert!(a.checkpoint.writes_blocked());assert!(matches!(rx.try_recv().unwrap().message,GameMessage::ActionRejected{code,..}if code=="CheckpointUnavailable"));tokio::time::sleep(std::time::Duration::from_millis(100)).await;let ranks:i64=sqlx::query_scalar("SELECT count(*) FROM rankings").fetch_one(&pool).await.unwrap();assert_eq!(ranks,0);assert_eq!(a.matches.lock().unwrap()[&sid].state.tick,0);pool.close().await;println!("OWN RANKING PASS: lethal action checkpoint failed; no ranking or terminal broadcast; original tick preserved.");
}

// Diagnostic (Meow AP feedback): basic Attack with 1 AP, with and without equipped skills.
fn attack_low_ap_outcome(with_skills:bool)->(Option<String>,i32){
 let a=app();join(&a,"alice");join(&a,"bob");
 let (sid,id,target)={let mut games=a.matches.lock().unwrap();let(sid,g)=games.iter_mut().next().unwrap();
  let id=g.state.current_turn.clone();
  let tid=g.state.entities.iter().find(|u|!g.state.teams.iter().any(|t|t.entities.iter().any(|e|e.id==id)&&t.entities.iter().any(|e|e.id==u.id))).unwrap().id.clone();
  let (ax,ay)=g.state.entities.iter().find(|u|u.id==id).map(|u|(u.x,u.y)).unwrap();
  for u in g.state.entities.iter_mut(){if u.id==id{u.ap=1;}if u.id==tid{u.x=ax+1;u.y=ay;}}
  if with_skills{g.state.equipped_skills.insert(id.clone(),crate::skills::SkillType::FiloEstocada);}
  (sid.clone(),id,tid)};
 let hp0=a.matches.lock().unwrap()[&sid].state.entities.iter().find(|u|u.id==target).unwrap().hp;
 let mut rx=a.tx.subscribe();
 a.process_action_at(Envelope{sender_id:"alice".into(),message:GameMessage::Action(crate::messages::Action{entity_id:id,action_type:ActionType::Attack{target_id:target.clone()}})},&sid,None);
 let code=match rx.try_recv(){Ok(Envelope{message:GameMessage::ActionRejected{code,..},..})=>Some(code),_=>None};
 let hp1=a.matches.lock().unwrap()[&sid].state.entities.iter().find(|u|u.id==target).unwrap().hp;
 (code,hp0-hp1)
}
#[test]fn attack_one_ap_feedback_with_skills_is_rejected(){let(c,d)=attack_low_ap_outcome(true);assert_eq!(c.as_deref(),Some("InsufficientAP"));assert_eq!(d,0);}
#[test]fn attack_one_ap_feedback_without_skills_diagnostic(){let(c,d)=attack_low_ap_outcome(false);eprintln!("NOSKILLS code={:?} dmg={}",c,d);assert_eq!(d,0);}

// ---- Synergy reconciliation (Meow): composition bonuses are authoritative, per team, for units with a combat snapshot ----
fn syn_state(shapes:[ShapeType;3],pos:[(i32,i32);3],speed:f64)->(crate::skills::GameState,Vec<String>){
 let a=app();join(&a,"alice");join(&a,"bob");
 let mut s=a.matches.lock().unwrap().values().next().unwrap().state.clone();
 let team_ids:Vec<String>=s.teams[0].entities.iter().map(|e|e.id.clone()).collect();
 assert_eq!(team_ids.len(),3);
 for (i,id) in team_ids.iter().enumerate(){
  for e in s.entities.iter_mut().filter(|e|&e.id==id){e.shape=shapes[i];e.x=pos[i].0;e.y=pos[i].1;e.hp=100;}
  for e in s.teams[0].entities.iter_mut().filter(|e|&e.id==id){e.shape=shapes[i];e.x=pos[i].0;e.y=pos[i].1;e.hp=100;}
  s.combat_genes.insert(id.clone(),crate::genetics::CombatGenes::new(100,speed,20.,30.,100.));
 }
 (s,team_ids)
}
use crate::messages::ShapeType as ST;
#[test]fn synergy_pure_values_and_units(){
 use crate::skills::synergy_from_members as f;
 let b=f(&[(ST::Triangle,0,0),(ST::Triangle,5,5),(ST::Triangle,9,9)]);assert_eq!((b.damage_bonus,b.defense_bonus,b.speed_bonus,b.ap_bonus),(15,0,0,0));
 let b=f(&[(ST::Square,0,0),(ST::Square,5,5),(ST::Square,9,9)]);assert_eq!((b.damage_bonus,b.defense_bonus,b.ap_bonus),(0,20,0));
 let b=f(&[(ST::Circle,0,0),(ST::Circle,5,5),(ST::Circle,9,9)]);assert_eq!(b.ap_bonus,1);
 let b=f(&[(ST::Triangle,0,0),(ST::Square,5,5),(ST::Circle,9,9)]);assert_eq!((b.damage_bonus,b.defense_bonus,b.speed_bonus,b.ap_bonus),(0,10,5,0));
 // one adjacent pair counts once (+2), a diagonal does not count
 let b=f(&[(ST::Triangle,0,0),(ST::Triangle,1,0),(ST::Triangle,2,2)]);assert_eq!(b.speed_bonus,2+0);
 let b=f(&[(ST::Triangle,0,0),(ST::Triangle,1,1)]);assert_eq!(b.speed_bonus,0);
}
#[test]fn synergy_ap_damage_defense_apply_authoritatively_and_follow_deaths(){
 let (mut s,ids)=syn_state([ST::Triangle,ST::Square,ST::Circle],[(0,0),(4,4),(8,8)],10.);
 // mixed team: triangle+square +5 defense, square+circle +5 defense, triangle+circle +5 speed. No cross-shape damage or AP.
 assert_eq!(crate::genetics::max_ap(&s,&ids[0]),4);
 assert_eq!(crate::genetics::damage(&s,&ids[0],20),20);
 assert_eq!(crate::genetics::defend(&s,&ids[1],40),36);
 assert_eq!(crate::genetics::movement(&s,&ids[0]),1);
 // when the circle dies the square+circle defense disappears (dynamic, living members only)
 for e in s.entities.iter_mut().filter(|e|e.id==ids[2]){e.hp=0;}
 assert_eq!(crate::genetics::defend(&s,&ids[1],40),38);
 // defense from three squares: 20% less, never below 1
 let (s,ids)=syn_state([ST::Square,ST::Square,ST::Square],[(0,0),(4,4),(8,8)],10.);
 assert_eq!(crate::genetics::defend(&s,&ids[0],40),32);assert_eq!(crate::genetics::defend(&s,&ids[0],1),1);
 // rival team is not affected by this team's bonuses
 let rival=s.teams[1].entities[0].id.clone();assert_eq!(crate::genetics::defend(&s,&rival,40),40);
}
#[test]fn synergy_speed_can_unlock_second_step_and_old_fixtures_keep_rules(){
 let (s,ids)=syn_state([ST::Triangle,ST::Triangle,ST::Circle],[(0,0),(1,0),(8,8)],24.);
 // speed 24 + 5 (triangle+circle) + 2 (adjacent pair) = 31 >= 28
 assert_eq!(crate::genetics::movement(&s,&ids[0]),2);
 let (mut s,ids)=syn_state([ST::Triangle,ST::Square,ST::Circle],[(0,0),(4,4),(8,8)],10.);
 s.combat_genes.clear(); // no snapshot: previous fixture rules
 assert_eq!((crate::genetics::max_ap(&s,&ids[0]),crate::genetics::damage(&s,&ids[0],20),crate::genetics::defend(&s,&ids[0],40)),(4,20,40));
}
#[test]fn synergy_applies_through_real_skill_damage_and_initial_ap(){
 let (mut s,ids)=syn_state([ST::Triangle,ST::Square,ST::Square],[(0,0),(4,4),(8,8)],10.);
 // Real hit with Estocada: base 35, no attacker damage bonus; the rival team is mixed (+10% defense) -> 31.
 s.equipped_skills.insert(ids[0].clone(),crate::skills::SkillType::FiloEstocada);
 let foe=s.teams[1].entities[0].id.clone();
 for e in s.entities.iter_mut(){if e.id==ids[0]{e.x=3;e.y=3;e.ap=4;}if e.id==foe{e.x=4;e.y=3;e.hp=100;}}
 s.combat_genes.insert(foe.clone(),crate::genetics::CombatGenes::new(100,10.,20.,30.,100.));
 crate::skills::execute_skill(&mut s,&ids[0],&foe,crate::skills::SkillType::FiloEstocada).unwrap();
 let hp=s.entities.iter().find(|e|e.id==foe).unwrap().hp;assert_eq!(hp,100-31);
 crate::genetics::init_ap(&mut s);
 assert_eq!(s.entities.iter().find(|e|e.id==ids[0]).unwrap().ap,4);
 // three circles: +1 AP at init and at each activation
 let (mut s3,ids3)=syn_state([ST::Circle,ST::Circle,ST::Circle],[(0,0),(4,4),(8,8)],10.);
 crate::genetics::init_ap(&mut s3);
 assert_eq!(s3.entities.iter().find(|e|e.id==ids3[1]).unwrap().ap,5);
 assert_eq!(crate::genetics::max_ap(&s3,&ids3[1]),5);
}


// Real checkpoint payload written by the previous build (synthetic practice match, no
// rules_version field). It must load on the original rules and save back identically.
#[test]
fn checkpoint_written_by_previous_build_loads_on_original_rules_and_resaves_identically(){
 let raw:serde_json::Value=serde_json::from_str(include_str!("test_fixtures/previous_build_checkpoint.json")).unwrap();
 assert!(!raw.to_string().contains("rules_version"));
 let m:crate::Match=serde_json::from_value(raw.clone()).unwrap();
 assert_eq!(m.state.rules_version,crate::skills::ORIGINAL_RULES);
 assert_eq!(serde_json::to_value(&m).unwrap(),raw,"re-saved checkpoint must be identical");
}
