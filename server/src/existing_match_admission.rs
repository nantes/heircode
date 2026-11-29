//! Read-only admission. Never enrolls, creates a match or trusts an owner parameter.
use crate::{AppState,web_identity::VerifiedPlayer};
use serde::Serialize;
use std::time::Duration;
#[derive(Debug,Serialize,PartialEq)]
#[serde(tag="state",rename_all="snake_case")]
pub(crate) enum Admission{Waiting,Ready{match_id:String},OtherInstance,Unavailable}
/// Why admission answered "unavailable". Fixed codes only: no ids, no error text.
#[derive(Debug,Clone,Copy,PartialEq,Eq,Serialize)]
#[serde(rename_all="snake_case")]
pub(crate) enum UnavailableReason{SessionInactive,WritesBlocked,NoDatabase,LookupFailed,NotLoaded,MultipleActive}
pub(crate) async fn inspect(state:&AppState,player:&VerifiedPlayer)->Admission{inspect_with_reason(state,player).await.0}
pub(crate) async fn inspect_with_reason(state:&AppState,player:&VerifiedPlayer)->(Admission,Option<UnavailableReason>){
 use UnavailableReason as R;
 if !player.is_active(){tracing::warn!("admission unavailable: player session not active");return (Admission::Unavailable,Some(R::SessionInactive));}
 if state.checkpoint.writes_blocked(){tracing::warn!("admission unavailable: writes blocked");return (Admission::Unavailable,Some(R::WritesBlocked));}
 let Some(pool)=&state.pool else{return (Admission::Unavailable,Some(R::NoDatabase))};
 let query=sqlx::query_scalar::<_,String>("SELECT DISTINCT m.id FROM lab_matches m JOIN lab_match_units u ON u.match_id=m.id WHERE m.state='active' AND u.player_id=$1").bind(player.id()).fetch_all(pool);
 let ids=match tokio::time::timeout(Duration::from_secs(2),query).await{Ok(Ok(ids))=>ids,_=>{tracing::warn!("admission unavailable: active-match query failed or exceeded 2s");return (Admission::Unavailable,Some(R::LookupFailed))}};
 if !player.is_active(){tracing::warn!("admission unavailable: session became inactive");return (Admission::Unavailable,Some(R::SessionInactive));}
 match ids.as_slice(){[]=>(Admission::Waiting,None),[id]=>{
  if !state.checkpoint.hosted_route(pool,id).await{return (Admission::OtherInstance,None);}
  if !state.matches.lock().unwrap().get(id).is_some_and(|game|game.players.iter().any(|owner|owner==player.id())){tracing::warn!("admission unavailable: active match {} not in memory for this player",id);return (Admission::Unavailable,Some(R::NotLoaded));}
  (Admission::Ready{match_id:id.clone()},None)
 },_=>(Admission::Unavailable,Some(R::MultipleActive))}
}
#[cfg(test)]mod tests{
use super::*;
#[tokio::test]#[ignore="isolated PG existing-match read-only admission"]async fn own_existing_match_admission(){
 let pool=sqlx::PgPool::connect(&std::env::var("DATABASE_URL").unwrap()).await.unwrap();let mut app=crate::own_guard_regressions::app();app.pool=Some(pool.clone());let player=VerifiedPlayer::from_verified_account("equipment_demo_a".into(),Duration::from_secs(30)).unwrap();assert_eq!(inspect(&app,&player).await,Admission::Waiting);
 let entity:i32=sqlx::query_scalar("SELECT entity_id FROM lab_owned_units WHERE player_id='equipment_demo_a' LIMIT 1").fetch_one(&pool).await.unwrap();sqlx::query("INSERT INTO lab_matches(id,state)VALUES('synthetic-admission','active')").execute(&pool).await.unwrap();sqlx::query("INSERT INTO lab_match_units(match_id,entity_id,player_id,snapshot)VALUES('synthetic-admission',$1,'equipment_demo_a','{}')").bind(entity).execute(&pool).await.unwrap();
 crate::experimental_match_lease::migrate(&pool).await.unwrap();let registry=std::sync::Arc::new(crate::experimental_match_lease::WriterRegistry::new("admission-instance".into()));app.checkpoint=crate::match_checkpoint::CheckpointStore::hosted_database(std::env::var("DATABASE_URL").unwrap(),registry.clone());assert_eq!(inspect(&app,&player).await,Admission::OtherInstance);
 assert!(registry.claim(&pool,"synthetic-admission").await.unwrap());assert_eq!(inspect(&app,&player).await,Admission::Unavailable);assert_eq!(inspect_with_reason(&app,&player).await,(Admission::Unavailable,Some(UnavailableReason::NotLoaded)));assert_eq!(serde_json::to_string(&UnavailableReason::NotLoaded).unwrap(),"\"not_loaded\"");
 let other=VerifiedPlayer::from_verified_account("equipment_demo_b".into(),Duration::from_secs(30)).unwrap();assert_eq!(inspect(&app,&other).await,Admission::Waiting);let count:i64=sqlx::query_scalar("SELECT count(*) FROM lab_matches").fetch_one(&pool).await.unwrap();assert_eq!(count,1);sqlx::query("DELETE FROM lab_match_units WHERE match_id='synthetic-admission'").execute(&pool).await.unwrap();sqlx::query("DELETE FROM lab_matches WHERE id='synthetic-admission'").execute(&pool).await.unwrap();crate::match_checkpoint::migrate(&pool).await.unwrap();crate::club::migrate(&pool).await.unwrap();let app=std::sync::Arc::new(app);
 for owner in ["equipment_demo_a","equipment_demo_b"]{let entity:i32=sqlx::query_scalar("SELECT entity_id FROM lab_owned_units WHERE player_id=$1 ORDER BY entity_id LIMIT 1").bind(owner).fetch_one(&pool).await.unwrap();crate::lab_equipment::edit(&pool,owner,entity,Some(&format!("{owner}_filo_1")),Some(crate::skills::SkillType::FiloEstocada)).await.unwrap();crate::lab::join_selected(&app,owner,vec![crate::preparation::TrialChoice{individual_id:entity.to_string(),ability:crate::skills::SkillType::FiloEstocada}]).await.unwrap();}
 let id=app.matches.lock().unwrap().keys().next().unwrap().clone();assert!(registry.claim(&pool,&id).await.unwrap());assert_eq!(inspect(&app,&player).await,Admission::Ready{match_id:id.clone()});{let mut holder=pool.begin().await.unwrap();sqlx::query("SELECT owner FROM meow_writer_leases WHERE match_id=$1 FOR UPDATE").bind(&id).fetch_one(&mut *holder).await.unwrap();
 let started=std::time::Instant::now();let during=inspect(&app,&player).await;let waited=started.elapsed();
 assert_eq!(during,Admission::Ready{match_id:id.clone()},"/me/match must stay ready while the lease row is locked by a checkpoint");assert!(waited<Duration::from_millis(500),"admission must not queue behind the lease row lock: {waited:?}");
 holder.rollback().await.unwrap();assert_eq!(inspect(&app,&player).await,Admission::Ready{match_id:id.clone()},"/me/match must be ready after release, no restart");println!("FAULT PATH PASS: ready during lock ({waited:?}) and after release, no restart");}
 pool.close().await;assert_eq!(inspect_with_reason(&app,&player).await,(Admission::Unavailable,Some(UnavailableReason::LookupFailed)));println!("ADMISSION PASS: waiting without creation, owner-scoped active query, wrong instance, unrestored state refused, unrelated owner learns no match ID, DB loss refused.");
}
}
