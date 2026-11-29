use super::*;
fn validate_checkpoint_update(old:&Match,new:&Match)->Result<(),String>{
 if new.state.tick<old.state.tick{return Err("Checkpoint tick regression".into());}
 if new.state.tick==old.state.tick&&serde_json::to_value(old).map_err(|e|e.to_string())?!=serde_json::to_value(new).map_err(|e|e.to_string())?{return Err("Checkpoint same-tick conflict".into());}
 Ok(())
}
fn validate_terminal_update(old:&GameMessage,new:Option<&GameMessage>)->Result<(),String>{
 if Some(serde_json::to_value(old).map_err(|e|e.to_string())?)!=new.map(serde_json::to_value).transpose().map_err(|e|e.to_string())?{return Err("Checkpoint terminal conflict".into());}Ok(())
}
// Checkpoint destination and failure latch belong to one running application.
// Engine fixtures explicitly opt into memory; production has no memory constructor.
#[derive(Debug)]
pub enum CheckpointError { OwnershipLost, Unavailable(String), NotCommitted(String) }
impl std::fmt::Display for CheckpointError {fn fmt(&self,f:&mut std::fmt::Formatter<'_>)->std::fmt::Result{match self{Self::OwnershipLost=>f.write_str("Match ownership lost"),Self::Unavailable(message)=>f.write_str(message),Self::NotCommitted(message)=>f.write_str(message)}}}
impl From<String> for CheckpointError {fn from(message:String)->Self{Self::Unavailable(message)}}
impl From<&str> for CheckpointError {fn from(message:&str)->Self{Self::Unavailable(message.into())}}
/// One checkpoint attempt (connect, lease guard, row lock, write, commit). Far below the 30 s writer lease.
const CHECKPOINT_DEADLINE:std::time::Duration=std::time::Duration::from_secs(5);
/// After the deadline: if COMMIT was never issued the transaction rolled back, so the database is unchanged.
/// Only then may the caller reject this one action and keep serving; once COMMIT started the outcome is unknown.
fn deadline_error(commit_started:bool)->CheckpointError{if commit_started{CheckpointError::Unavailable("Checkpoint deadline exceeded during commit".into())}else{CheckpointError::NotCommitted("Checkpoint deadline exceeded before commit".into())}}
pub struct CheckpointStore{backend:CheckpointBackend,failed:std::sync::atomic::AtomicBool}
enum CheckpointBackend{Database(String),#[cfg(any(test,feature="local-hosted"))]HostedDatabase(String,Arc<crate::experimental_match_lease::WriterRegistry>),#[cfg(any(test,feature="local-hosted"))]LeasedDatabase(String,crate::experimental_match_lease::MatchLease),#[cfg(test)]Memory(Mutex<HashMap<String,(Match,Option<GameMessage>)>>),#[cfg(test)]Unavailable,#[cfg(test)]NotCommitted}
impl CheckpointStore{
 #[cfg(any(test,feature="local-hosted"))]pub fn hosted_database(url:String,registry:Arc<crate::experimental_match_lease::WriterRegistry>)->Self{Self{backend:CheckpointBackend::HostedDatabase(url,registry),failed:std::sync::atomic::AtomicBool::new(false)}}
 #[cfg(any(test,feature="local-hosted"))]pub fn leased_database(url:String,lease:crate::experimental_match_lease::MatchLease)->Self{Self{backend:CheckpointBackend::LeasedDatabase(url,lease),failed:std::sync::atomic::AtomicBool::new(false)}}
 pub fn database(url:String)->Self{Self{backend:CheckpointBackend::Database(url),failed:std::sync::atomic::AtomicBool::new(false)}}
 #[cfg(test)]pub fn memory_fixture()->Self{Self{backend:CheckpointBackend::Memory(Mutex::new(HashMap::new())),failed:std::sync::atomic::AtomicBool::new(false)}}
 #[cfg(test)]pub(crate) fn not_committed_fixture()->Self{Self{backend:CheckpointBackend::NotCommitted,failed:std::sync::atomic::AtomicBool::new(false)}}
 #[cfg(test)]fn unavailable_fixture()->Self{Self{backend:CheckpointBackend::Unavailable,failed:std::sync::atomic::AtomicBool::new(false)}}
 #[cfg(any(test,feature="local-hosted"))]pub fn hosted_player_epoch(&self,player:&str)->u64{if let CheckpointBackend::HostedDatabase(_,registry)=&self.backend{return registry.player_epoch(player);}0}
 #[cfg(any(test,feature="local-hosted"))]pub fn hosted_player_revoked(&self,player:&str)->bool{matches!(&self.backend,CheckpointBackend::HostedDatabase(_,registry) if registry.player_revoked(player))}
 #[cfg(any(test,feature="local-hosted"))]pub fn hosted_revoke_players(&self,players:&[String]){if let CheckpointBackend::HostedDatabase(_,registry)=&self.backend{registry.revoke_players(players);}}
 #[cfg(any(test,feature="local-hosted"))]pub fn hosted_forget_match(&self,id:&str){if let CheckpointBackend::HostedDatabase(_,registry)=&self.backend{registry.forget(id);}}
 #[cfg(any(test,feature="local-hosted"))]pub async fn hosted_route(&self,pool:&sqlx::PgPool,id:&str)->bool{if let CheckpointBackend::HostedDatabase(_,registry)=&self.backend{return tokio::time::timeout(std::time::Duration::from_secs(2),registry.route(pool,id)).await.ok().and_then(Result::ok).flatten().is_some();}true}
 #[cfg(any(test,feature="local-hosted"))]pub fn is_hosted_writer(&self)->bool{matches!(&self.backend,CheckpointBackend::HostedDatabase(..))}
 #[cfg(any(test,feature="local-hosted"))]pub fn hosted_writer_registry(&self)->Option<Arc<crate::experimental_match_lease::WriterRegistry>>{if let CheckpointBackend::HostedDatabase(_,registry)=&self.backend{return Some(registry.clone());}None}
 pub fn writes_blocked(&self)->bool{self.failed.load(std::sync::atomic::Ordering::SeqCst)}
 pub fn block_writes(&self){self.failed.store(true,std::sync::atomic::Ordering::SeqCst);}
 pub fn ownership_lost(&self,error:&CheckpointError)->bool{#[cfg(any(test,feature="local-hosted"))]if self.is_hosted_writer(){return matches!(error,CheckpointError::OwnershipLost);}let _=error;false}
 pub fn checkpoint(&self,sid:&str,game:&Match,terminal:Option<&GameMessage>)->Result<(),String>{self.checkpoint_typed(sid,game,terminal).map_err(|e|e.to_string())}
 pub fn checkpoint_typed(&self,sid:&str,game:&Match,terminal:Option<&GameMessage>)->Result<(),CheckpointError>{
 #[cfg(any(test,feature="local-hosted"))]let lease=match &self.backend{CheckpointBackend::LeasedDatabase(_,lease)=>Some(lease.clone()),CheckpointBackend::HostedDatabase(_,registry)=>Some(registry.token(sid).ok_or(CheckpointError::OwnershipLost)?),_=>None};
 let sid=sid.to_string();let game=game.clone();let terminal=terminal.cloned();let url=match &self.backend{CheckpointBackend::Database(url)=>url.clone(),#[cfg(any(test,feature="local-hosted"))]CheckpointBackend::HostedDatabase(url,_)=>url.clone(),#[cfg(any(test,feature="local-hosted"))]CheckpointBackend::LeasedDatabase(url,_)=>url.clone(),#[cfg(test)]CheckpointBackend::Memory(rows)=>{let mut rows=rows.lock().map_err(|_|"Fixture checkpoint lock poisoned")?;if let Some((old,old_terminal))=rows.get(&sid){validate_checkpoint_update(old,&game)?;if let Some(old_terminal)=old_terminal{if old.state.tick!=game.state.tick{return Err("Checkpoint already terminal".into());}validate_terminal_update(old_terminal,terminal.as_ref())?;}}rows.insert(sid,(game,terminal));return Ok(())},#[cfg(test)]CheckpointBackend::Unavailable=>return Err("Injected checkpoint failure".into()),#[cfg(test)]CheckpointBackend::NotCommitted=>return Err(CheckpointError::NotCommitted("Injected deadline before commit".into()))};
 let committing=Arc::new(std::sync::atomic::AtomicBool::new(false));let committing_inner=committing.clone();
 std::thread::spawn(move||{tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e|e.to_string())?.block_on(async move{let pool=tokio::time::timeout(CHECKPOINT_DEADLINE,async move{
 use sqlx::Row;
 let pool=sqlx::PgPool::connect(&url).await.map_err(|e|e.to_string())?;let mut tx=pool.begin().await.map_err(|e|e.to_string())?;
 #[cfg(any(test,feature="local-hosted"))]if let Some(lease)=lease{if lease.match_id!=sid||!crate::experimental_match_lease::guard(&mut tx,&lease).await.map_err(|e|e.to_string())?{return Err(CheckpointError::OwnershipLost);}}
 let prior=sqlx::query("SELECT payload FROM lab_checkpoints WHERE match_id=$1 FOR UPDATE").bind(&sid).fetch_optional(&mut *tx).await.map_err(|e|e.to_string())?.ok_or("Missing checkpoint row")?;
 let prior:Match=serde_json::from_value(prior.get("payload")).map_err(|e|e.to_string())?;validate_checkpoint_update(&prior,&game)?;
 let saved=sqlx::query("SELECT message FROM lab_pending_results WHERE match_id=$1").bind(&sid).fetch_optional(&mut *tx).await.map_err(|e|e.to_string())?;
 if let Some(saved)=saved{if prior.state.tick!=game.state.tick{return Err("Checkpoint already terminal".into());}let saved:GameMessage=serde_json::from_value(saved.get("message")).map_err(|e|e.to_string())?;validate_terminal_update(&saved,terminal.as_ref())?;}
 sqlx::query("UPDATE lab_checkpoints SET payload=$2 WHERE match_id=$1").bind(&sid).bind(serde_json::to_value(&game).unwrap()).execute(&mut *tx).await.map_err(|e|e.to_string()).and_then(|r|if r.rows_affected()==1{Ok(())}else{Err("Missing checkpoint row".into())})?;
 if let Some(message)=terminal{sqlx::query("INSERT INTO lab_pending_results(match_id,final_state,message)VALUES($1,$2,$3) ON CONFLICT(match_id) DO NOTHING").bind(&sid).bind(serde_json::to_value(&game.state).unwrap()).bind(serde_json::to_value(message).unwrap()).execute(&mut *tx).await.map_err(|e|e.to_string())?;}
 committing_inner.store(true,std::sync::atomic::Ordering::SeqCst);tx.commit().await.map_err(|e|e.to_string())?;Ok::<sqlx::PgPool,CheckpointError>(pool)}).await.map_err(|_|deadline_error(committing.load(std::sync::atomic::Ordering::SeqCst)))??;let _=tokio::time::timeout(std::time::Duration::from_millis(500),pool.close()).await;Ok(())})}).join().map_err(|_|CheckpointError::Unavailable("Checkpoint worker failed".to_string()))?
}

}

#[cfg(test)]mod checkpoint_scope_tests{
 use super::*;
 fn fixture(store:CheckpointStore)->(AppState,tokio::sync::broadcast::Receiver<Envelope>){
  let(a,ea)=create_player_team("checkpoint-a",2,2);let(b,eb)=create_player_team("checkpoint-b",9,7);
  let state=GameState{skill_log:Default::default(),rules_version:Default::default(),combat_genes:Default::default(),tick:0,entities:[ea,eb].concat(),current_turn:a.active_entity_id.clone(),current_team_id:a.id.clone(),teams:vec![a,b],trial_walls:vec![],trial_debris:vec![],trial_pits:vec![],equipped_skills:Default::default()};
  let mut games=HashMap::new();games.insert("checkpoint-scope".into(),Match{state,players:vec!["checkpoint-a".into(),"checkpoint-b".into()],practice_player:None});
  let(tx,rx)=tokio::sync::broadcast::channel(32);(AppState{connections:Mutex::new(HashMap::new()),tx,matches:Mutex::new(games),bot_matches:Mutex::new(HashMap::new()),matchmaker:Mutex::new(Matchmaker{enrolling:Default::default(),saved_choices:Default::default(),orders:Default::default(),loadouts:Default::default(),queue:Default::default()}),pool:None,checkpoint:store},rx)
 }
 fn move_once(app:&AppState){app.process_action(Envelope{sender_id:"checkpoint-a".into(),message:GameMessage::Action(crate::messages::Action{entity_id:"checkpoint-a_unit1".into(),action_type:ActionType::Move{x:1,y:2}})},"checkpoint-scope")}
 #[test]fn failed_checkpoint_rolls_back_rejects_and_blocks_only_its_application(){
  let(app,mut rx)=fixture(CheckpointStore::unavailable_fixture());let before=serde_json::to_value(&app.matches.lock().unwrap()["checkpoint-scope"]).unwrap();move_once(&app);
  assert_eq!(before,serde_json::to_value(&app.matches.lock().unwrap()["checkpoint-scope"]).unwrap());assert!(app.checkpoint.writes_blocked());let events=std::iter::from_fn(||rx.try_recv().ok()).collect::<Vec<_>>();assert_eq!(events.len(),1);assert!(matches!(&events[0].message,GameMessage::ActionRejected{code,..}if code=="CheckpointUnavailable"));
  move_once(&app);assert_eq!(app.matches.lock().unwrap()["checkpoint-scope"].state.tick,0);
  let(other,mut events)=fixture(CheckpointStore::memory_fixture());move_once(&other);assert!(!other.checkpoint.writes_blocked());if let CheckpointBackend::Memory(rows)=&other.checkpoint.backend{let rows=rows.lock().unwrap();assert_eq!(rows["checkpoint-scope"].0.state.tick,1);assert!(rows["checkpoint-scope"].1.is_none());}else{panic!("Expected memory fixture")};assert_eq!(other.matches.lock().unwrap()["checkpoint-scope"].state.tick,1);assert!(matches!(events.try_recv().unwrap().message,GameMessage::GameState(_)));
 }
 #[test]fn not_committed_checkpoint_rolls_back_rejects_and_keeps_writes_open(){
  let(app,mut rx)=fixture(CheckpointStore::not_committed_fixture());let before=serde_json::to_value(&app.matches.lock().unwrap()["checkpoint-scope"]).unwrap();move_once(&app);
  assert_eq!(before,serde_json::to_value(&app.matches.lock().unwrap()["checkpoint-scope"]).unwrap());assert!(!app.checkpoint.writes_blocked(),"a deadline before COMMIT must not block writes");
  let events=std::iter::from_fn(||rx.try_recv().ok()).collect::<Vec<_>>();assert_eq!(events.len(),1);assert!(matches!(&events[0].message,GameMessage::ActionRejected{code,..}if code=="CheckpointUnavailable"));
  move_once(&app);assert_eq!(app.matches.lock().unwrap()["checkpoint-scope"].state.tick,0);assert!(!app.checkpoint.writes_blocked());
 }
 #[test]fn failed_surrender_keeps_match_and_never_announces_result(){
  let(app,mut rx)=fixture(CheckpointStore::unavailable_fixture());app.process_surrender(Envelope{sender_id:"checkpoint-a".into(),message:GameMessage::Surrender},"checkpoint-scope");assert!(app.matches.lock().unwrap().contains_key("checkpoint-scope"));assert!(app.checkpoint.writes_blocked());assert!(matches!(rx.try_recv().unwrap().message,GameMessage::ActionRejected{..}));assert!(rx.try_recv().is_err());
 }
 #[test]fn database_backend_is_explicit_not_a_memory_fallback(){
  let(app,_)=fixture(CheckpointStore::database("postgres://meow@127.0.0.1:1/postgres?connect_timeout=1".into()));assert!(matches!(app.checkpoint.backend,CheckpointBackend::Database(_)));assert!(!app.checkpoint.writes_blocked());
 }
}

pub(crate) fn validate_restored_match(game:&Match)->Result<(),String>{
 let s=&game.state;
 if game.players.len()!=2||game.players[0]==game.players[1]||game.players.iter().any(|p|p.trim().is_empty())||s.teams.len()!=2{return Err("Invalid checkpoint participants".into());}
 let mut ids=std::collections::HashSet::new();for u in &s.entities{if u.id.trim().is_empty()||!ids.insert(u.id.as_str())||u.hp<0||u.ap<0||u.x<0||u.x>=12||u.y<0||u.y>=10{return Err("Invalid checkpoint entity".into());}}
 let mut represented=std::collections::HashSet::new();let mut owners=std::collections::HashSet::new();let mut teams=std::collections::HashSet::new();
 for team in &s.teams{if !game.players.contains(&team.player_id)||!owners.insert(team.player_id.as_str())||team.id.is_empty()||!teams.insert(team.id.as_str())||team.entities.is_empty()||!team.entities.iter().any(|u|u.id==team.active_entity_id){return Err("Invalid checkpoint team".into());}for u in &team.entities{let canonical=s.entities.iter().find(|e|e.id==u.id).ok_or("Missing checkpoint entity")?;if !represented.insert(u.id.as_str())||serde_json::to_value(canonical).map_err(|e|e.to_string())?!=serde_json::to_value(u).map_err(|e|e.to_string())?{return Err("Checkpoint team/entity mismatch".into());}}}
 if represented.len()!=s.entities.len()||!s.teams.iter().any(|t|t.id==s.current_team_id&&t.entities.iter().any(|u|u.id==s.current_turn))||s.equipped_skills.keys().any(|id|!ids.contains(id.as_str()))||s.combat_genes.keys().any(|id|!ids.contains(id.as_str())){return Err("Invalid checkpoint turn or equipment".into());}Ok(())
}

/// Missing/corrupt active checkpoints stop restoration. Never fabricate a result.
pub(crate) async fn migrate(pool:&sqlx::PgPool)->Result<(),String>{
 sqlx::query("CREATE TABLE IF NOT EXISTS lab_checkpoints(match_id TEXT PRIMARY KEY REFERENCES lab_matches(id),payload JSONB NOT NULL)").execute(pool).await.map_err(|e|e.to_string())?;Ok(())
}
pub(crate) async fn read_restored(pool:&sqlx::PgPool,state:&AppState,only:Option<&str>)->Result<HashMap<String,Match>,String>{
 use sqlx::Row;
 let has_pending:bool=sqlx::query_scalar("SELECT to_regclass('public.lab_pending_results') IS NOT NULL").fetch_one(pool).await.map_err(|e|e.to_string())?;
 let sql=if has_pending{
  "SELECT m.id,c.payload FROM lab_matches m LEFT JOIN lab_checkpoints c ON c.match_id=m.id WHERE m.state='active' AND NOT EXISTS(SELECT 1 FROM lab_pending_results p WHERE p.match_id=m.id) AND ($1::text IS NULL OR m.id=$1)"
 }else{
  "SELECT m.id,c.payload FROM lab_matches m LEFT JOIN lab_checkpoints c ON c.match_id=m.id WHERE m.state='active' AND ($1::text IS NULL OR m.id=$1)"
 };
 let rows=sqlx::query(sql).bind(only).fetch_all(pool).await.map_err(|e|e.to_string())?;
 let mut restored=HashMap::new();
 for row in rows{let sid:String=row.get("id");#[cfg(any(test,feature="local-hosted"))]if let CheckpointBackend::HostedDatabase(_,registry)=&state.checkpoint.backend{if registry.route(pool,&sid).await.map_err(|e|e.to_string())?.is_none(){continue;}}let payload:Option<serde_json::Value>=row.get("payload");let saved:Match=serde_json::from_value(payload.ok_or("Active match has no checkpoint; data preserved")?).map_err(|e|e.to_string())?;
 validate_restored_match(&saved)?;
 let enrolled=sqlx::query("SELECT entity_id,player_id FROM lab_match_units WHERE match_id=$1").bind(&sid).fetch_all(pool).await.map_err(|e|e.to_string())?;
 let expected=saved.state.teams.iter().flat_map(|team|team.entities.iter().map(move|unit|(unit.id.clone(),team.player_id.clone()))).collect::<std::collections::HashSet<_>>();
 let enrolled=enrolled.into_iter().map(|r|(r.get::<i32,_>("entity_id").to_string(),r.get::<String,_>("player_id"))).collect::<std::collections::HashSet<_>>();
 if enrolled!=expected{return Err("Checkpoint enrollment mismatch".into());}
 restored.insert(sid,saved);}
 Ok(restored)
}
pub(crate) async fn restore(pool:&sqlx::PgPool,state:&Arc<AppState>)->Result<usize,String>{
 let restored=read_restored(pool,state,None).await?;let count=restored.len();let mut games=state.matches.lock().map_err(|_|"Match lock poisoned")?;
 if !games.is_empty(){return Err("Restoration requires an empty match registry".into());}*games=restored;Ok(count)
}
#[cfg(test)]mod deadline_classification_tests{use super::*;#[test]fn only_a_deadline_before_commit_is_known_not_committed(){assert!(matches!(deadline_error(false),CheckpointError::NotCommitted(_)));assert!(matches!(deadline_error(true),CheckpointError::Unavailable(_)));}}

#[cfg(test)]mod checkpoint_fault_injection_tests{
 use super::*;
 /// Isolated PG: a row lock held past the deadline must give NotCommitted (DB unchanged), and the next checkpoint must succeed.
 #[tokio::test]#[ignore="isolated PG fault injection: row lock held past the checkpoint deadline"]
 async fn lock_held_past_deadline_is_not_committed_and_recovers(){
  let url=std::env::var("DATABASE_URL").unwrap();let pool=sqlx::PgPool::connect(&url).await.unwrap();
  let(a,ea)=create_player_team("fault-a",2,2);let(b,eb)=create_player_team("fault-b",9,7);
  let state=GameState{skill_log:Default::default(),rules_version:Default::default(),combat_genes:Default::default(),tick:0,entities:[ea,eb].concat(),current_turn:a.active_entity_id.clone(),current_team_id:a.id.clone(),teams:vec![a,b],trial_walls:vec![],trial_debris:vec![],trial_pits:vec![],equipped_skills:Default::default()};
  let game=Match{state,players:vec!["fault-a".into(),"fault-b".into()],practice_player:None};
  sqlx::query("DELETE FROM lab_matches WHERE id='fault-injection'").execute(&pool).await.unwrap();
  sqlx::query("INSERT INTO lab_matches(id,state)VALUES('fault-injection','active')").execute(&pool).await.unwrap();
  sqlx::query("INSERT INTO lab_checkpoints(match_id,payload)VALUES('fault-injection',$1)").bind(serde_json::to_value(&game).unwrap()).execute(&pool).await.unwrap();
  let mut holder=pool.begin().await.unwrap();sqlx::query("SELECT payload FROM lab_checkpoints WHERE match_id='fault-injection' FOR UPDATE").fetch_one(&mut *holder).await.unwrap();
  let store=CheckpointStore::database(url.clone());let mut g2=game.clone();g2.state.tick=5;let started=std::time::Instant::now();
  let first=tokio::task::spawn_blocking(move||store.checkpoint_typed("fault-injection",&g2,None).map(|_|store)).await.unwrap();
  assert!(started.elapsed()>=std::time::Duration::from_secs(5),"must wait the full deadline");
  assert!(matches!(first,Err(CheckpointError::NotCommitted(_))),"deadline before commit must be NotCommitted");
  let persisted:serde_json::Value=sqlx::query_scalar("SELECT payload FROM lab_checkpoints WHERE match_id='fault-injection'").fetch_one(&pool).await.unwrap();assert_eq!(persisted["state"]["tick"],0,"rejected checkpoint must leave persisted state untouched");
  holder.rollback().await.unwrap();
  let store=CheckpointStore::database(url.clone());let mut g3=game.clone();g3.state.tick=6;
  tokio::task::spawn_blocking(move||store.checkpoint_typed("fault-injection",&g3,None)).await.unwrap().expect("checkpoint after the lock is released");
  let persisted:serde_json::Value=sqlx::query_scalar("SELECT payload FROM lab_checkpoints WHERE match_id='fault-injection'").fetch_one(&pool).await.unwrap();assert_eq!(persisted["state"]["tick"],6,"recovered checkpoint must persist the new tick");
  sqlx::query("DELETE FROM lab_checkpoints WHERE match_id='fault-injection'").execute(&pool).await.unwrap();sqlx::query("DELETE FROM lab_matches WHERE id='fault-injection'").execute(&pool).await.unwrap();
  println!("FAULT INJECTION PASS: lock held past deadline -> NotCommitted, then recovery");
 }
}
