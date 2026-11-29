//! Explicit router composition only. Ordinary startup never calls this function.
use std::{sync::{Arc,Mutex},collections::VecDeque,time::{Duration,Instant}};
use axum::{extract::{State,Request},response::{Response,IntoResponse},http::StatusCode};
struct Gate{pool:sqlx::PgPool,origin:String,attempts:Mutex<VecDeque<Instant>>,concurrent:tokio::sync::Semaphore}
pub(crate) fn configure(service:&crate::experimental_hosted_service::HostedService,pool:sqlx::PgPool,origin:&str)->Result<axum::Router,String>{
 if !origin.starts_with("https://")||origin.ends_with('/')||origin.contains(['\r','\n','?','#']){return Err("Explicit HTTPS origin required".into());}
 let verifier=Arc::new(crate::pg_session_verifier::PgSessionVerifier::new(pool.clone()));
 let sessions=crate::web_identity::SessionRegistry::with_verifier(origin,verifier);
 let gate=Arc::new(Gate{pool,origin:origin.into(),attempts:Default::default(),concurrent:tokio::sync::Semaphore::new(4)});
 let exchange=axum::Router::new().route("/session/exchange",axum::routing::any(handle));
 #[cfg(feature="private-hosted")]
 let exchange=exchange.route("/session/login",axum::routing::any(handle_login));
 let exchange=exchange.with_state(gate);
 Ok(service.router(sessions).merge(exchange))
}
#[cfg(feature="private-hosted")]
async fn handle_login(State(gate):State<Arc<Gate>>,request:Request)->Response{
 let allowed={let now=Instant::now();let mut attempts=gate.attempts.lock().unwrap();while attempts.front().is_some_and(|t|now.duration_since(*t)>=Duration::from_secs(60)){attempts.pop_front();}if attempts.len()>=10{false}else{attempts.push_back(now);true}};
 let mut response=if !allowed{StatusCode::TOO_MANY_REQUESTS.into_response()}else if let Ok(_permit)=gate.concurrent.try_acquire(){
 let(method,headers,body)={let(parts,body)=request.into_parts();(parts.method,parts.headers,body)};
 match tokio::time::timeout(Duration::from_secs(2),axum::body::to_bytes(body,768)).await{Ok(Ok(bytes))=>crate::private_password::handle(&gate.pool,&gate.origin,method,headers,&bytes).await,Ok(Err(_))=>StatusCode::PAYLOAD_TOO_LARGE.into_response(),Err(_)=>StatusCode::REQUEST_TIMEOUT.into_response()}
 }else{StatusCode::TOO_MANY_REQUESTS.into_response()};
 response.headers_mut().insert("Cache-Control","no-store".parse().unwrap());response.headers_mut().insert("Referrer-Policy","no-referrer".parse().unwrap());response
}
async fn handle(State(gate):State<Arc<Gate>>,request:Request)->Response{
 let allowed={let now=Instant::now();let mut attempts=gate.attempts.lock().unwrap();while attempts.front().is_some_and(|t|now.duration_since(*t)>=Duration::from_secs(60)){attempts.pop_front();}if attempts.len()>=10{false}else{attempts.push_back(now);true}};
 let mut response=if !allowed{StatusCode::TOO_MANY_REQUESTS.into_response()}else if let Ok(_permit)=gate.concurrent.try_acquire(){
 let(method,headers,body)={let(parts,body)=request.into_parts();(parts.method,parts.headers,body)};
 match tokio::time::timeout(Duration::from_secs(2),axum::body::to_bytes(body,256)).await{Ok(Ok(bytes))=>crate::private_session_exchange::handle(&gate.pool,&gate.origin,method,headers,&bytes).await,Ok(Err(_))=>StatusCode::PAYLOAD_TOO_LARGE.into_response(),Err(_)=>StatusCode::REQUEST_TIMEOUT.into_response()}
 }else{StatusCode::TOO_MANY_REQUESTS.into_response()};
 response.headers_mut().insert("Cache-Control","no-store".parse().unwrap());response.headers_mut().insert("Referrer-Policy","no-referrer".parse().unwrap());response
}

#[cfg(test)]
#[tokio::test]
#[ignore="synthetic local HTTPS browser private playable flow only"]
async fn private_playable_fixture(){
 use crate::*;
 let pool=sqlx::PgPool::connect(&std::env::var("DATABASE_URL").unwrap()).await.unwrap();crate::match_checkpoint::migrate(&pool).await.unwrap();crate::club::migrate(&pool).await.unwrap();crate::pg_session_verifier::migrate(&pool).await.unwrap();crate::private_session_exchange::migrate(&pool).await.unwrap();
 let mut app=crate::own_guard_regressions::app();app.pool=Some(pool.clone());app.checkpoint=crate::match_checkpoint::CheckpointStore::database(std::env::var("DATABASE_URL").unwrap());let app=Arc::new(app);
 for owner in ["equipment_demo_a","equipment_demo_b"]{let ids:Vec<i32>=sqlx::query_scalar("SELECT entity_id FROM lab_owned_units WHERE player_id=$1 ORDER BY entity_id").bind(owner).fetch_all(&pool).await.unwrap();let count=if owner=="equipment_demo_a"&&std::env::var("MEOW_TEST_AREA_ALLY").as_deref()==Ok("1"){2}else{1};let mut choices=vec![];for(n,entity)in ids.into_iter().take(count).enumerate(){let ability=if count==2&&n==0{crate::skills::SkillType::FiloTorbellino}else{crate::skills::SkillType::FiloEstocada};crate::lab_equipment::edit(&pool,owner,entity,Some(&format!("{owner}_filo_{}",n+1)),Some(ability)).await.unwrap();choices.push(crate::preparation::TrialChoice{individual_id:entity.to_string(),ability});}crate::lab::join_selected(&app,owner,choices).await.unwrap();}
 if std::env::var("MEOW_TEST_ADJACENT").as_deref()==Ok("1"){let(id,game)={let mut games=app.matches.lock().unwrap();let(id,game)=games.iter_mut().next().unwrap();for(index,unit)in game.state.entities.iter_mut().enumerate(){unit.x=3+index as i32;unit.y=3;}for team in &mut game.state.teams{for unit in &mut team.entities{*unit=game.state.entities.iter().find(|u|u.id==unit.id).unwrap().clone();}}(id.clone(),game.clone())};sqlx::query("UPDATE lab_checkpoints SET payload=$2 WHERE match_id=$1").bind(id).bind(serde_json::to_value(game).unwrap()).execute(&pool).await.unwrap();}
 if std::env::var("MEOW_TEST_AREA_ALLY").as_deref()==Ok("1"){let(id,game)={let mut games=app.matches.lock().unwrap();let(id,game)=games.iter_mut().next().unwrap();let state=&mut game.state;for(n,u)in state.entities.iter_mut().enumerate(){(u.x,u.y)=match n{0=>(3,3),1=>(3,4),_=>(4,3)};}for t in &mut state.teams{for u in &mut t.entities{*u=state.entities.iter().find(|e|e.id==u.id).unwrap().clone();}}(id.clone(),game.clone())};sqlx::query("UPDATE lab_checkpoints SET payload=$2 WHERE match_id=$1").bind(id).bind(serde_json::to_value(game).unwrap()).execute(&pool).await.unwrap();}
 let service=crate::experimental_hosted_service::HostedService::restore(std::env::var("DATABASE_URL").unwrap()).await.unwrap();let router=configure(&service,pool,"https://localhost:43230").unwrap();let router=crate::experimental_hosted_service::attach_client(router,std::path::Path::new("/downloads/meow-integration/client/dist")).unwrap();let listener=tokio::net::TcpListener::bind("127.0.0.1:43231").await.unwrap();println!("PRIVATE_PLAYABLE_READY");axum::serve(listener,router).await.unwrap();service.shutdown().await;
}
