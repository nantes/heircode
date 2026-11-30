use super::*;
use sqlx::Row;

/// A club created before the league table existed: no table and the old 3-division ladder from division 3.
async fn make_legacy(pool:&sqlx::PgPool,player:&str){let mut c=club::load(pool,player).await.unwrap().unwrap();c.competition.table=None;c.competition.division=3;sqlx::query("UPDATE meow_clubs SET payload=$2 WHERE player_id=$1").bind(player).bind(serde_json::to_value(&c).unwrap()).execute(pool).await.unwrap();}
#[tokio::test]
#[ignore="isolated club PostgreSQL fixture"]
async fn club_transactions_reject_stale_and_parallel_abuse(){
 let pool=sqlx::PgPool::connect(&std::env::var("DATABASE_URL").unwrap()).await.unwrap();
 club::migrate(&pool).await.unwrap();
 let player=format!("clubtest_{}",rand::random::<u64>());sqlx::query("INSERT INTO lab_players(id)VALUES($1)").bind(&player).execute(&pool).await.unwrap();let mut ids=vec![];
 for _ in 0..3{let id:i32=sqlx::query_scalar("INSERT INTO entities(shape_type,hp_gen,speed_gen,power_gen,energy_gen)VALUES('triangle',100,10,20,30)RETURNING id").fetch_one(&pool).await.unwrap();ids.push(id);sqlx::query("INSERT INTO lab_owned_units(entity_id,player_id)VALUES($1,$2)").bind(id).bind(&player).execute(&pool).await.unwrap();let chip=format!("{player}_{id}");sqlx::query("INSERT INTO lab_class_chips(id,player_id,class)VALUES($1,$2,'triangle')").bind(&chip).bind(&player).execute(&pool).await.unwrap();}
 club::ensure(&pool,&player).await.unwrap();make_legacy(&pool,&player).await;let (a,b)=tokio::join!(club::act(&pool,&player,"breed",Some(ids[0]),Some(ids[1]),None,0),club::act(&pool,&player,"breed",Some(ids[0]),Some(ids[1]),None,0));assert_ne!(a.is_ok(),b.is_ok());assert_eq!(club::load(&pool,&player).await.unwrap().unwrap().units.len(),4);
 let(a,b)=tokio::join!(club::act(&pool,&player,"advance",None,None,None,0),club::act(&pool,&player,"advance",None,None,None,0));assert_ne!(a.is_ok(),b.is_ok());assert_eq!(club::load(&pool,&player).await.unwrap().unwrap().day,1);assert!(club::act(&pool,&player,"train",Some(ids[2]),None,None,0).await.is_err());
 let chip=format!("{player}_{}",ids[2]);lab_equipment::edit(&pool,&player,ids[2],Some(&chip),Some(SkillType::FiloEstocada)).await.unwrap();club::act(&pool,&player,"train",Some(ids[2]),None,None,1).await.unwrap();assert!(lab_equipment::edit(&pool,&player,ids[2],Some(&chip),Some(SkillType::FiloTorbellino)).await.is_err());club::act(&pool,&player,"advance",None,None,None,1).await.unwrap();
 club::act(&pool,&player,"rival",None,None,None,2).await.unwrap();club::act(&pool,&player,"league",None,None,None,2).await.unwrap();std::env::set_var("MEOW_LAB","1");std::env::set_var("MEOW_LOADOUT_EXPERIMENT","1");std::env::set_var("MEOW_LAB_EQUIPMENT","1");std::env::set_var("MEOW_LAB_PRACTICE_PLAYER","unused");
 let scheduled=club::scheduled_opponent(&pool,&player).await.unwrap().unwrap();assert_eq!(club::scheduled_opponent(&pool,&player).await.unwrap(),Some(scheduled.clone()));club::act(&pool,&player,"rival",None,None,None,2).await.unwrap();assert_eq!(club::scheduled_opponent(&pool,&player).await.unwrap(),Some(scheduled.clone()));let roster=sqlx::query("SELECT e.hp_gen,e.power_gen FROM entities e JOIN lab_owned_units o ON e.id=o.entity_id WHERE o.player_id=$1").bind(&scheduled).fetch_all(&pool).await.unwrap();assert_eq!(roster.len(),3);for r in roster{assert_eq!(r.get::<f64,_>("hp_gen"),100.);assert_eq!(r.get::<f64,_>("power_gen"),20.);}
 let(tx,_)=broadcast::channel(100);let app=AppState{connections:Mutex::new(HashMap::new()),tx,matches:Mutex::new(HashMap::new()),bot_matches:Mutex::new(HashMap::new()),matchmaker:Mutex::new(Matchmaker{enrolling:Default::default(),queue:VecDeque::new(),orders:HashMap::new(),loadouts:HashMap::new(),saved_choices:HashMap::new()}),#[cfg(any(feature="portable-lab",feature="durable-matches"))]checkpoint:crate::match_checkpoint::CheckpointStore::database(std::env::var("DATABASE_URL").expect("DB fixture requires DATABASE_URL")),pool:Some(pool.clone())};let choice=vec![preparation::TrialChoice{individual_id:ids[2].to_string(),ability:SkillType::FiloEstocada}];lab::practice(&app,&player,choice.clone()).await.unwrap();let(sid,state)={let games=app.matches.lock().unwrap();let(sid,g)=games.iter().next().unwrap();(sid.clone(),g.state.clone())};assert_eq!(state.current_turn,ids[2].to_string());assert!(club::act(&pool,&player,"advance",None,None,None,2).await.is_err());assert!(club::act(&pool,&player,"friendly",None,None,None,2).await.is_err());assert!(club::act(&pool,&player,"rival",None,None,None,2).await.is_err());
 let mut final_state=state.clone();final_state.tick=600;let result=GameMessage::MatchDraw{score:0};let mut too_soon=final_state.clone();too_soon.tick=599;assert!(lab::finalize(&pool,&sid,&too_soon,&result,false).await.is_err());assert!(lab::finalize(&pool,&sid,&final_state,&result,true).await.is_err());assert_eq!(club::load(&pool,&player).await.unwrap().unwrap().day,2);lab::stage(&pool,&sid,&final_state,&result).await.unwrap();lab::recover(&pool).await.unwrap();let receipt=lab::finalize(&pool,&sid,&final_state,&result,false).await.unwrap();assert!(matches!(receipt,GameMessage::MatchDraw{..}));let c=club::load(&pool,&player).await.unwrap().unwrap();assert_eq!(c.day,3);assert_eq!(c.competition.points,1);assert_eq!(c.competition.played,1);lab::finalize(&pool,&sid,&final_state,&result,false).await.unwrap();assert_eq!(club::load(&pool,&player).await.unwrap().unwrap().day,3);
 let next=club::scheduled_opponent(&pool,&player).await.unwrap().unwrap();assert_ne!(next,scheduled);let old_alive:i64=sqlx::query_scalar("SELECT count(*) FROM lab_owned_units WHERE player_id=$1 AND life_state='alive'").bind(&scheduled).fetch_one(&pool).await.unwrap();assert_eq!(old_alive,3);
 {let mut c=club::load(&pool,&player).await.unwrap().unwrap();c.units.iter_mut().find(|u|u.id==ids[2]).unwrap().mutation=Some(models::Mutation::AristasDeDiamante);sqlx::query("UPDATE meow_clubs SET payload=$2 WHERE player_id=$1").bind(&player).bind(serde_json::to_value(&c).unwrap()).execute(&pool).await.unwrap();}
 app.matches.lock().unwrap().clear();lab::practice(&app,&player,choice).await.unwrap();let games=app.matches.lock().unwrap();let second=games.values().next().unwrap();
 for(id,g) in &second.state.combat_genes{assert_eq!(g.mutation.is_some(),*id==ids[2].to_string(),"only the unit whose club record carries the mutation gets it in the encounter (unit {id})");}
 assert_eq!(serde_json::to_value(&second.state).unwrap()["combat_genes"][ids[2].to_string()]["mutation"],"AristasDeDiamante");
assert_ne!(second.state.current_turn,ids[2].to_string());assert!(second.state.teams[1].entities.iter().any(|u|u.id==second.state.current_turn));
 println!("CLUB DB: parallel birth/cooldowns, stale-day/double advance, training/equipment lock, active-mode/rival/day lock, timeout-draw gate, injected rollback, recovery/idempotency, exact league point and alternating opener PASS");
}

#[tokio::test]#[ignore="isolated club PostgreSQL fixture"]async fn scheduled_rival_cannot_be_rerolled_by_calendar_or_friendlies(){let pool=sqlx::PgPool::connect(&std::env::var("DATABASE_URL").unwrap()).await.unwrap();club::migrate(&pool).await.unwrap();let player=format!("scheduletest_{}",rand::random::<u64>());sqlx::query("INSERT INTO lab_players(id)VALUES($1)").bind(&player).execute(&pool).await.unwrap();club::ensure(&pool,&player).await.unwrap();make_legacy(&pool,&player).await;club::act(&pool,&player,"league",None,None,None,0).await.unwrap();let first=club::scheduled_opponent(&pool,&player).await.unwrap();for day in 0..4{club::act(&pool,&player,"advance",None,None,None,day).await.unwrap();assert_eq!(club::scheduled_opponent(&pool,&player).await.unwrap(),first);}club::act(&pool,&player,"friendly",None,None,None,4).await.unwrap();club::act(&pool,&player,"advance",None,None,None,4).await.unwrap();club::act(&pool,&player,"league",None,None,None,5).await.unwrap();assert_eq!(club::scheduled_opponent(&pool,&player).await.unwrap(),first);let mut c=club::load(&pool,&player).await.unwrap().unwrap();c.competition.division=1;sqlx::query("UPDATE meow_clubs SET payload=$2 WHERE player_id=$1").bind(&player).bind(serde_json::to_value(&c).unwrap()).execute(&pool).await.unwrap();let top=club::scheduled_opponent(&pool,&player).await.unwrap().unwrap();assert_ne!(Some(top.clone()),first);let genes=sqlx::query("SELECT e.hp_gen,e.power_gen,e.energy_gen,e.speed_gen FROM entities e JOIN lab_owned_units o ON o.entity_id=e.id WHERE o.player_id=$1").bind(&top).fetch_all(&pool).await.unwrap();assert_eq!(genes.len(),3);for row in genes{assert_eq!(row.get::<f64,_>("hp_gen"),110.);assert_eq!(row.get::<f64,_>("power_gen"),30.);assert_eq!(row.get::<f64,_>("energy_gen"),30.);assert_eq!(row.get::<f64,_>("speed_gen"),10.);}println!("SCHEDULE: calendar skips and friendly mode do not reroll league opponent; division1 uses declared110HP,power30,energy30,speed10 PASS");}

#[tokio::test]#[ignore="isolated club PostgreSQL fixture"]
async fn new_club_plays_a_full_league_season_through_settle_and_report_carries_the_table(){
 let pool=sqlx::PgPool::connect(&std::env::var("DATABASE_URL").unwrap()).await.unwrap();club::migrate(&pool).await.unwrap();
 let player=format!("seasontest_{}",rand::random::<u64>());sqlx::query("INSERT INTO lab_players(id)VALUES($1)").bind(&player).execute(&pool).await.unwrap();
 for _ in 0..3{let id:i32=sqlx::query_scalar("INSERT INTO entities(shape_type,hp_gen,speed_gen,power_gen,energy_gen)VALUES('triangle',100,10,20,30)RETURNING id").fetch_one(&pool).await.unwrap();sqlx::query("INSERT INTO lab_owned_units(entity_id,player_id)VALUES($1,$2)").bind(id).bind(&player).execute(&pool).await.unwrap();}
 club::ensure(&pool,&player).await.unwrap();club::act(&pool,&player,"league",None,None,None,0).await.unwrap();
 let c=club::load(&pool,&player).await.unwrap().unwrap();let t=c.competition.table.as_ref().expect("new club starts with a table");assert_eq!(t.tier,"B");assert_eq!(c.competition.division,2);
 let report=lab::inspect(&pool,&player).await.unwrap();assert_eq!(report["club"]["competition"]["table"]["tier"],"B");assert_eq!(report["club"]["competition"]["table"]["standing"].as_array().unwrap().len(),8);
 let mut seasons_seen=vec![];
 for r in 0..14{let before=club::load(&pool,&player).await.unwrap().unwrap();let nm=before.competition.table.as_ref().unwrap().next.clone();assert!(!nm.is_empty(),"table names the next rival");
  let key=club::scheduled_opponent(&pool,&player).await.unwrap().unwrap();assert!(key.ends_with(&league::name_key(&nm)),"scheduled rival {key} is the table's rival {nm}");assert_eq!(club::scheduled_opponent(&pool,&player).await.unwrap().unwrap(),key,"stable until the result");
  let mut tx=pool.begin().await.unwrap();let me=player.clone();let(winner,draw)=match r%3{0=>("someone_else".to_string(),false),1=>(me.clone(),true),_=>(me.clone(),false)};club::settle(&mut tx,&[me.clone()],&winner,draw).await.unwrap();tx.commit().await.unwrap();
  let c=club::load(&pool,&player).await.unwrap().unwrap();let t=c.competition.table.as_ref().unwrap();
  let mut names:Vec<&str>=t.rows.iter().chain(t.other_rows.iter()).map(|x|x.name.as_str()).collect();names.sort();names.dedup();assert_eq!(names.len(),16,"16 distinct clubs after round {r}");assert_eq!(t.rows.len(),8);assert_eq!(t.other_rows.len(),8);assert_eq!(t.rows.iter().filter(|x|x.name=="Tu club").count(),1);
  seasons_seen.push((t.season,t.tier.clone(),t.round,c.competition.division));}
 let c=club::load(&pool,&player).await.unwrap().unwrap();let t=c.competition.table.unwrap();
 assert_eq!(t.season,3,"two seasons of 7 rounds closed");assert_eq!(t.history.len(),2);assert_eq!(t.history.iter().filter(|h|h.outcome!="Permanencia").count()+t.history.iter().filter(|h|h.outcome=="Permanencia").count(),2);
 println!("SEASON via settle: {:?} history {:?}",seasons_seen,t.history);
}

#[tokio::test]#[ignore="isolated club PostgreSQL fixture"]
async fn league_table_club_plays_a_staged_match_against_the_table_rival_and_the_result_lands_in_the_table(){
 let pool=sqlx::PgPool::connect(&std::env::var("DATABASE_URL").unwrap()).await.unwrap();club::migrate(&pool).await.unwrap();
 let player=format!("tablematch_{}",rand::random::<u64>());sqlx::query("INSERT INTO lab_players(id)VALUES($1)").bind(&player).execute(&pool).await.unwrap();let mut ids=vec![];
 for _ in 0..3{let id:i32=sqlx::query_scalar("INSERT INTO entities(shape_type,hp_gen,speed_gen,power_gen,energy_gen)VALUES('triangle',100,10,20,30)RETURNING id").fetch_one(&pool).await.unwrap();ids.push(id);sqlx::query("INSERT INTO lab_owned_units(entity_id,player_id)VALUES($1,$2)").bind(id).bind(&player).execute(&pool).await.unwrap();let chip=format!("{player}_{id}");sqlx::query("INSERT INTO lab_class_chips(id,player_id,class)VALUES($1,$2,'triangle')").bind(&chip).bind(&player).execute(&pool).await.unwrap();}
 club::ensure(&pool,&player).await.unwrap();let chip=format!("{player}_{}",ids[0]);lab_equipment::edit(&pool,&player,ids[0],Some(&chip),Some(SkillType::FiloEstocada)).await.unwrap();
 club::act(&pool,&player,"league",None,None,None,0).await.unwrap();std::env::set_var("MEOW_LAB","1");std::env::set_var("MEOW_LOADOUT_EXPERIMENT","1");std::env::set_var("MEOW_LAB_EQUIPMENT","1");std::env::set_var("MEOW_LAB_PRACTICE_PLAYER","unused");
 let c=club::load(&pool,&player).await.unwrap().unwrap();let rival_name=c.competition.table.as_ref().unwrap().next.clone();let scheduled=club::scheduled_opponent(&pool,&player).await.unwrap().unwrap();assert!(scheduled.ends_with(&league::name_key(&rival_name)));
 let(tx,_)=broadcast::channel(100);let app=AppState{connections:Mutex::new(HashMap::new()),tx,matches:Mutex::new(HashMap::new()),bot_matches:Mutex::new(HashMap::new()),matchmaker:Mutex::new(Matchmaker{enrolling:Default::default(),queue:VecDeque::new(),orders:HashMap::new(),loadouts:HashMap::new(),saved_choices:HashMap::new()}),#[cfg(any(feature="portable-lab",feature="durable-matches"))]checkpoint:crate::match_checkpoint::CheckpointStore::database(std::env::var("DATABASE_URL").expect("DB fixture requires DATABASE_URL")),pool:Some(pool.clone())};
 let choice=vec![preparation::TrialChoice{individual_id:ids[0].to_string(),ability:SkillType::FiloEstocada}];lab::practice(&app,&player,choice).await.unwrap();
 let(sid,state,players)={let games=app.matches.lock().unwrap();let(sid,g)=games.iter().next().unwrap();(sid.clone(),g.state.clone(),g.players.clone())};
 assert!(players.iter().any(|p|*p==scheduled),"the encounter is played against the table's rival {scheduled}: {players:?}");
 let mut fin=state.clone();fin.tick=600;let result=GameMessage::MatchDraw{score:0};lab::stage(&pool,&sid,&fin,&result).await.unwrap();lab::finalize(&pool,&sid,&fin,&result,false).await.unwrap();
 let c=club::load(&pool,&player).await.unwrap().unwrap();let t=c.competition.table.as_ref().unwrap();assert_eq!(t.round,1);assert_eq!(t.rows[0].draws,1);assert_eq!(t.rows[0].points,1);assert_eq!(c.competition.points,1);assert_eq!(c.competition.played,1);assert_ne!(t.next,rival_name,"next round names another rival");
 println!("TABLE MATCH: rival {rival_name} -> next {} ; table row {:?}",t.next,t.rows[0]);
}

#[tokio::test]#[ignore="scratch: gives the local practice_demo_a fixture a club row so the hosted UI shows the club panel"]
async fn scratch_ensure_demo_club(){let pool=sqlx::PgPool::connect(&std::env::var("DATABASE_URL").unwrap()).await.unwrap();club::migrate(&pool).await.unwrap();club::ensure(&pool,"practice_demo_a").await.unwrap();club::act(&pool,"practice_demo_a","league",None,None,None,0).await.unwrap();let c=club::load(&pool,"practice_demo_a").await.unwrap().unwrap();assert!(c.competition.table.is_some());}

#[tokio::test]
#[ignore="isolated club PostgreSQL fixture"]
async fn a_legacy_club_joins_the_new_league_only_between_seasons_and_keeps_its_roster(){
 let pool=sqlx::PgPool::connect(&std::env::var("DATABASE_URL").unwrap()).await.unwrap();club::migrate(&pool).await.unwrap();
 let player=format!("joinleague_{}",rand::random::<u64>());sqlx::query("INSERT INTO lab_players(id)VALUES($1)").bind(&player).execute(&pool).await.unwrap();
 club::ensure(&pool,&player).await.unwrap();make_legacy(&pool,&player).await;
 let before=club::load(&pool,&player).await.unwrap().unwrap();assert!(before.competition.table.is_none());
 let mut mid=before.clone();mid.competition.played=2;mid.competition.points=4;sqlx::query("UPDATE meow_clubs SET payload=$2 WHERE player_id=$1").bind(&player).bind(serde_json::to_value(&mid).unwrap()).execute(&pool).await.unwrap();
 assert!(club::act(&pool,&player,"join_league",None,None,None,0).await.is_err());let still=club::load(&pool,&player).await.unwrap().unwrap();assert!(still.competition.table.is_none());assert_eq!((still.competition.played,still.competition.points),(2,4));
 sqlx::query("UPDATE meow_clubs SET payload=$2 WHERE player_id=$1").bind(&player).bind(serde_json::to_value(&before).unwrap()).execute(&pool).await.unwrap();
 club::act(&pool,&player,"join_league",None,None,None,0).await.unwrap();
 let after=club::load(&pool,&player).await.unwrap().unwrap();let t=after.competition.table.as_ref().expect("table after joining");
 assert_eq!((t.tier.as_str(),after.competition.division,t.rows.len()),("B",2,8));
 assert_eq!(after.units.iter().map(|u|u.id).collect::<Vec<_>>(),before.units.iter().map(|u|u.id).collect::<Vec<_>>());assert_eq!(after.competition.cups,before.competition.cups);
 assert!(club::act(&pool,&player,"join_league",None,None,None,0).await.is_err());
 println!("JOIN: legacy club refused mid-season, joined Liga B between seasons with the same units, second join refused PASS");
}


#[tokio::test]
#[ignore="isolated club PostgreSQL fixture"]
async fn an_account_without_a_club_can_opt_in_once_and_existing_clubs_are_never_touched(){
 let pool=sqlx::PgPool::connect(&std::env::var("DATABASE_URL").unwrap()).await.unwrap();club::migrate(&pool).await.unwrap();
 let empty=format!("noclub_empty_{}",rand::random::<u64>());sqlx::query("INSERT INTO lab_players(id)VALUES($1)").bind(&empty).execute(&pool).await.unwrap();
 assert!(club::act(&pool,&empty,"create_club",None,None,None,0).await.is_err());assert!(club::load(&pool,&empty).await.unwrap().is_none());
 let player=format!("noclub_{}",rand::random::<u64>());sqlx::query("INSERT INTO lab_players(id)VALUES($1)").bind(&player).execute(&pool).await.unwrap();
 let mut ids=vec![];for kind in["triangle","square","circle"]{let id:i32=sqlx::query_scalar("INSERT INTO entities(shape_type,hp_gen,speed_gen,power_gen,energy_gen)VALUES($1,100,10,20,30)RETURNING id").bind(kind).fetch_one(&pool).await.unwrap();sqlx::query("INSERT INTO lab_owned_units(entity_id,player_id)VALUES($1,$2)").bind(id).bind(&player).execute(&pool).await.unwrap();ids.push(id);}
 assert!(club::load(&pool,&player).await.unwrap().is_none());
 club::act(&pool,&player,"create_club",None,None,None,0).await.unwrap();
 let c=club::load(&pool,&player).await.unwrap().unwrap();let t=c.competition.table.as_ref().expect("table");
 assert_eq!((t.tier.as_str(),c.competition.division,t.rows.len(),c.competition.played),("B",2,8,0));
 assert_eq!(c.competition.mode,"league");let mut got=c.units.iter().map(|u|u.id).collect::<Vec<_>>();got.sort();assert_eq!(got,ids);
 let before=serde_json::to_value(&c).unwrap();
 assert!(club::act(&pool,&player,"create_club",None,None,None,0).await.is_err());
 let again=serde_json::to_value(club::load(&pool,&player).await.unwrap().unwrap()).unwrap();assert_eq!(before,again);
 println!("CREATE: no-club account got Liga B with its 3 units; second call refused and the club JSON is unchanged; empty account refused PASS");
}

/// Birth through the real `breed` action: a child of two carriers can only get one of their mutations.
#[tokio::test]
#[ignore="isolated club PostgreSQL fixture"]
async fn born_from_carrier_parents_inherits_only_a_parent_mutation(){
 let pool=sqlx::PgPool::connect(&std::env::var("DATABASE_URL").unwrap()).await.unwrap();
 club::migrate(&pool).await.unwrap();
 let(mut some,mut none)=(0,0);
 for _ in 0..24{
  let player=format!("clubtest_{}",rand::random::<u64>());sqlx::query("INSERT INTO lab_players(id)VALUES($1)").bind(&player).execute(&pool).await.unwrap();let mut ids=vec![];
  for _ in 0..2{let id:i32=sqlx::query_scalar("INSERT INTO entities(shape_type,hp_gen,speed_gen,power_gen,energy_gen)VALUES('triangle',100,10,20,30)RETURNING id").fetch_one(&pool).await.unwrap();ids.push(id);sqlx::query("INSERT INTO lab_owned_units(entity_id,player_id)VALUES($1,$2)").bind(id).bind(&player).execute(&pool).await.unwrap();let chip=format!("{player}_{id}");sqlx::query("INSERT INTO lab_class_chips(id,player_id,class)VALUES($1,$2,'triangle')").bind(&chip).bind(&player).execute(&pool).await.unwrap();}
  club::ensure(&pool,&player).await.unwrap();
  let mut c=club::load(&pool,&player).await.unwrap().unwrap();
  c.units.iter_mut().find(|u|u.id==ids[0]).unwrap().mutation=Some(models::Mutation::Superconductor);
  c.units.iter_mut().find(|u|u.id==ids[1]).unwrap().mutation=Some(models::Mutation::AristasDeDiamante);
  sqlx::query("UPDATE meow_clubs SET payload=$2 WHERE player_id=$1").bind(&player).bind(serde_json::to_value(&c).unwrap()).execute(&pool).await.unwrap();
  club::act(&pool,&player,"breed",Some(ids[0]),Some(ids[1]),None,0).await.unwrap();
  let c=club::load(&pool,&player).await.unwrap().unwrap();
  let child=c.units.iter().find(|u|u.id!=ids[0]&&u.id!=ids[1]).unwrap();
  match child.mutation{Some(m)=>{assert!(matches!(m,models::Mutation::Superconductor|models::Mutation::AristasDeDiamante));some+=1}None=>none+=1}
 }
 assert!(some>0&&none>0,"about half should carry: {some} carry, {none} do not");
}

/// Cycle closure after losses, through the real club actions: second and third generation from survivors, and the
/// rebuild rule that only opens with fewer than two living units and never revives anyone.
#[tokio::test]
#[ignore="isolated club PostgreSQL fixture"]
async fn breeding_continues_after_losses_and_rebuild_only_below_two_living(){
 let pool=sqlx::PgPool::connect(&std::env::var("DATABASE_URL").unwrap()).await.unwrap();
 club::migrate(&pool).await.unwrap();
 let player=format!("clubtest_{}",rand::random::<u64>());sqlx::query("INSERT INTO lab_players(id)VALUES($1)").bind(&player).execute(&pool).await.unwrap();let mut ids=vec![];
 for k in["triangle","square","circle"]{let id:i32=sqlx::query_scalar("INSERT INTO entities(shape_type,hp_gen,speed_gen,power_gen,energy_gen)VALUES($1,100,10,20,30)RETURNING id").bind(k).fetch_one(&pool).await.unwrap();ids.push(id);sqlx::query("INSERT INTO lab_owned_units(entity_id,player_id)VALUES($1,$2)").bind(id).bind(&player).execute(&pool).await.unwrap();}
 club::ensure(&pool,&player).await.unwrap();
 let adv=|n:usize|{let pool=pool.clone();let player=player.clone();async move{for _ in 0..n{let d=club::load(&pool,&player).await.unwrap().unwrap().day;club::act(&pool,&player,"advance",None,None,None,d).await.unwrap();}}};
 let day=||{let pool=pool.clone();let player=player.clone();async move{club::load(&pool,&player).await.unwrap().unwrap().day}};
 let kill=|id:i32|{let pool=pool.clone();async move{sqlx::query("UPDATE lab_owned_units SET life_state='dead' WHERE entity_id=$1").bind(id).execute(&pool).await.unwrap();}};
 let gen=|id:i32|{let pool=pool.clone();async move{sqlx::query_scalar::<_,i32>("SELECT generation FROM entities WHERE id=$1").bind(id).fetch_one(&pool).await.unwrap()}};
 let alive=|| {let pool=pool.clone();let player=player.clone();async move{sqlx::query_scalar::<_,i32>("SELECT entity_id FROM lab_owned_units WHERE player_id=$1 AND life_state='alive' ORDER BY entity_id").bind(player).fetch_all(&pool).await.unwrap()}};
 // founders are born at day 0 with adult_at 4 in a fresh club? make them adult and rested first
 adv(6).await;
 // generation 2 from two founders
 let d=day().await;club::act(&pool,&player,"breed",Some(ids[0]),Some(ids[1]),None,d).await.unwrap();
 let child2=*alive().await.iter().find(|i|!ids.contains(i)).unwrap();assert_eq!(gen(child2).await,2);
 // losses: two founders die permanently; survivors = founder 3 and the infant child
 kill(ids[0]).await;kill(ids[1]).await;
 let d=day().await;
 assert!(club::act(&pool,&player,"rebuild",None,None,None,d).await.is_err(),"rebuild refused with two living");
 assert!(club::act(&pool,&player,"breed",Some(ids[2]),Some(child2),None,d).await.is_err(),"infant child cannot breed yet");
 adv(6).await;let d=day().await;
 club::act(&pool,&player,"breed",Some(ids[2]),Some(child2),None,d).await.unwrap();
 let child3=*alive().await.iter().find(|i|!ids.contains(i)&&**i!=child2).unwrap();assert_eq!(gen(child3).await,3);
 let parents:(Option<i32>,Option<i32>)=sqlx::query_as("SELECT parent_a_id,parent_b_id FROM entities WHERE id=$1").bind(child3).fetch_one(&pool).await.unwrap();assert_eq!({let mut p=vec![parents.0.unwrap(),parents.1.unwrap()];p.sort();p},{let mut p=vec![ids[2],child2];p.sort();p});
 // lose everyone except the newborn: rebuild opens, gives three generation-1 units, revives nobody
 kill(ids[2]).await;kill(child2).await;
 let d=day().await;club::act(&pool,&player,"rebuild",None,None,None,d).await.unwrap();
 let now=alive().await;assert_eq!(now.len(),4);let dead:i64=sqlx::query_scalar("SELECT count(*) FROM lab_owned_units WHERE player_id=$1 AND life_state='dead'").bind(&player).fetch_one(&pool).await.unwrap();assert_eq!(dead,4);
 let fresh:Vec<i32>=now.iter().copied().filter(|i|*i!=child3).collect();for f in &fresh{assert_eq!(gen(*f).await,1);}
 println!("CYCLE: gen2 from founders; after 2 deaths gen3 from survivor+child; rebuild refused with 2 living, allowed with 1, 4 dead stay dead, 3 fresh gen-1 added PASS");
}

/// Operator provisioning replaces fixtures: a new participant gets the same starting set `rebuild` creates, one club, an
/// account mapping and no rating row; an existing participant is never touched.
#[tokio::test]
#[ignore="isolated club PostgreSQL fixture"]
async fn provisioning_creates_the_starting_set_equal_to_rebuild_and_refuses_existing(){
 let pool=sqlx::PgPool::connect(&std::env::var("DATABASE_URL").unwrap()).await.unwrap();
 club::migrate(&pool).await.unwrap();crate::pg_session_verifier::migrate(&pool).await.unwrap();crate::rating_store::migrate(&pool).await.unwrap();
 let tag=rand::random::<u32>();let (acct,owner)=(format!("acc-{tag}"),format!("own-{tag}"));
 crate::provisioning::provision_player(&pool,&acct,&owner).await.unwrap();
 let units:Vec<(String,f64,f64,f64,f64,i32)>=sqlx::query_as("SELECT e.shape_type,e.hp_gen,e.speed_gen,e.power_gen,e.energy_gen,e.generation FROM lab_owned_units o JOIN entities e ON e.id=o.entity_id WHERE o.player_id=$1 ORDER BY e.id").bind(&owner).fetch_all(&pool).await.unwrap();
 assert_eq!(units.iter().map(|u|u.0.as_str()).collect::<Vec<_>>(),vec!["triangle","square","circle"]);
 assert!(units.iter().all(|u|(u.1,u.2,u.3,u.4,u.5)==(100.,10.,20.,30.,1)));
 let chips:Vec<String>=sqlx::query_scalar("SELECT class FROM lab_class_chips WHERE player_id=$1 AND NOT destroyed ORDER BY class").bind(&owner).fetch_all(&pool).await.unwrap();assert_eq!(chips,vec!["circle","square","triangle"]);
 let mapped:i64=sqlx::query_scalar("SELECT count(*) FROM meow_private_accounts WHERE account_id=$1 AND owner_id=$2 AND NOT disabled").bind(&acct).bind(&owner).fetch_one(&pool).await.unwrap();assert_eq!(mapped,1);
 let c=club::load(&pool,&owner).await.unwrap().unwrap();assert_eq!(c.units.len(),3);
 let rated:bool=sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM user_ratings WHERE user_id=$1)").bind(&owner).fetch_one(&pool).await.unwrap();assert!(!rated,"no rating row: unrated start");
 // parity with rebuild: a player with no units that rebuilds gets the same units, chips and life values
 let other=format!("own-rb-{tag}");sqlx::query("INSERT INTO lab_players(id)VALUES($1)").bind(&other).execute(&pool).await.unwrap();club::ensure(&pool,&other).await.unwrap();
 let d=club::load(&pool,&other).await.unwrap().unwrap().day;club::act(&pool,&other,"rebuild",None,None,None,d).await.unwrap();
 let ru:Vec<(String,f64,f64,f64,f64,i32)>=sqlx::query_as("SELECT e.shape_type,e.hp_gen,e.speed_gen,e.power_gen,e.energy_gen,e.generation FROM lab_owned_units o JOIN entities e ON e.id=o.entity_id WHERE o.player_id=$1 ORDER BY e.id").bind(&other).fetch_all(&pool).await.unwrap();assert_eq!(ru,units);
 let rc:Vec<String>=sqlx::query_scalar("SELECT class FROM lab_class_chips WHERE player_id=$1 AND NOT destroyed ORDER BY class").bind(&other).fetch_all(&pool).await.unwrap();assert_eq!(rc,chips);
 let life=|c:&club::Club|c.units.iter().map(|u|(u.adult_at-u.born,u.dies_at-u.adult_at,u.formation,u.learned.len())).collect::<Vec<_>>();
 let c2=club::load(&pool,&other).await.unwrap().unwrap();assert_eq!(life(&c),life(&c2),"same life values as rebuild");
 // refusals leave everything as it was
 let before=serde_json::to_value(club::load(&pool,&owner).await.unwrap().unwrap()).unwrap();
 assert!(crate::provisioning::provision_player(&pool,&acct,&owner).await.is_err());
 assert!(crate::provisioning::provision_player(&pool,&format!("{acct}x"),&owner).await.is_err());
 assert!(crate::provisioning::provision_player(&pool,&acct,&format!("{owner}x")).await.is_err());
 assert!(crate::provisioning::provision_player(&pool,"a b","ok-owner").await.is_err());
 assert_eq!(before,serde_json::to_value(club::load(&pool,&owner).await.unwrap().unwrap()).unwrap());
 let n:i64=sqlx::query_scalar("SELECT count(*) FROM lab_players WHERE id IN($1,$2)").bind(format!("{owner}x")).bind("ok-owner").fetch_one(&pool).await.unwrap();assert_eq!(n,0,"refused calls create nothing");
 println!("PROVISION: 3 base units, 3 chips, club, mapping, no rating row; equal to rebuild; existing/invalid refused with no partial rows PASS");
}
