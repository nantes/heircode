//! Pure preparation boundary. Trial ability choice is not DNA, inheritance, or a class chip.
//! No roster writes or fabricated ownership. Callers must supply a trusted roster snapshot.
use crate::skills::{ShapeType,SkillType};
use serde::{Deserialize,Serialize};
use std::collections::{HashMap,HashSet};

#[derive(Debug,Clone)]
pub struct AvailableIndividual {
    pub id:String,
    pub owner:String,
    pub shape:ShapeType,
    pub alive:bool,
    pub retired:bool,
    pub locked:bool,
}
#[derive(Debug,Clone,Serialize,Deserialize)]
pub struct TrialChoice {pub individual_id:String,pub ability:SkillType}
#[derive(Debug,PartialEq)]
pub enum PreparationError {Empty,Duplicate,Unknown,NotOwned,Unavailable,WrongShape}
#[derive(Debug,Clone,Serialize)]
pub struct PreparedSquad {pub player_id:String,pub individuals:Vec<TrialChoice>}
impl PreparedSquad {
    pub fn equipment(&self)->HashMap<String,SkillType>{self.individuals.iter().map(|choice|(choice.individual_id.clone(),choice.ability)).collect()}
}
pub fn options(shape:ShapeType)->[SkillType;2]{match shape{
 ShapeType::Triangle=>[SkillType::FiloEstocada,SkillType::FiloTorbellino],
 ShapeType::Square=>[SkillType::PlacaFortaleza,SkillType::PlacaPulso],
 ShapeType::Circle=>[SkillType::OrbeSingularidad,SkillType::OrbeTeleport],
}}
pub fn prepare(player:&str,roster:&[AvailableIndividual],choices:Vec<TrialChoice>)->Result<PreparedSquad,PreparationError>{
 if choices.is_empty(){return Err(PreparationError::Empty)}
 let mut seen=HashSet::new();
 for choice in &choices {
  if !seen.insert(&choice.individual_id){return Err(PreparationError::Duplicate)}
  let unit=roster.iter().find(|unit|unit.id==choice.individual_id).ok_or(PreparationError::Unknown)?;
  if unit.owner!=player{return Err(PreparationError::NotOwned)}
  if !unit.alive||unit.retired||unit.locked{return Err(PreparationError::Unavailable)}
  if !options(unit.shape).contains(&choice.ability){return Err(PreparationError::WrongShape)}
 }
 Ok(PreparedSquad{player_id:player.into(),individuals:choices})
}
#[cfg(test)]mod tests{
 use super::*;
 fn unit(id:&str,shape:ShapeType)->AvailableIndividual{AvailableIndividual{id:id.into(),owner:"owner".into(),shape,alive:true,retired:false,locked:false}}
 fn choice(id:&str,ability:SkillType)->TrialChoice{TrialChoice{individual_id:id.into(),ability}}
 #[test]fn same_shape_individuals_keep_different_choices_across_reordering(){let roster=vec![unit("real-42",ShapeType::Triangle),unit("real-7",ShapeType::Triangle)];let prepared=prepare("owner",&roster,vec![choice("real-7",SkillType::FiloTorbellino),choice("real-42",SkillType::FiloEstocada)]).unwrap();let mut reversed=roster.clone();reversed.reverse();let again=prepare("owner",&reversed,prepared.individuals.clone()).unwrap();assert_eq!(prepared.equipment(),again.equipment());assert_eq!(again.individuals[0].individual_id,"real-7");}
 #[test]fn rejects_unavailable_or_foreign_without_mutating_roster(){for n in 0..4{let mut roster=vec![unit("u",ShapeType::Triangle)];match n{0=>roster[0].owner="foreign".into(),1=>roster[0].alive=false,2=>roster[0].retired=true,_=>roster[0].locked=true};assert!(prepare("owner",&roster,vec![choice("u",SkillType::FiloEstocada)]).is_err());}}
 #[test]fn rejects_empty_duplicate_unknown_or_incompatible(){let roster=vec![unit("u",ShapeType::Triangle)];for choices in [vec![],vec![choice("u",SkillType::FiloEstocada),choice("u",SkillType::FiloTorbellino)],vec![choice("missing",SkillType::FiloEstocada)],vec![choice("u",SkillType::OrbeTeleport)]]{assert!(prepare("owner",&roster,choices).is_err())}}
}

/// Read-only adapter for the explicit local persistence laboratory.
/// Never use a client-supplied owner/shape/availability flag as proof.
pub async fn prepare_saved_trial(pool:&sqlx::PgPool,player:&str,choices:Vec<TrialChoice>)->Result<PreparedSquad,String>{
 use sqlx::Row;
 crate::club::validate(pool,player,&choices).await?;
 let rows=sqlx::query("SELECT e.id,e.shape_type,o.player_id,o.life_state,e.is_retired,EXISTS(SELECT 1 FROM lab_unit_locks l WHERE l.entity_id=e.id) AS locked FROM lab_owned_units o JOIN entities e ON e.id=o.entity_id WHERE o.player_id=$1 ORDER BY e.id")
 .bind(player).fetch_all(pool).await.map_err(|error|error.to_string())?;
 let mut roster=Vec::new();
 for row in rows {
  let shape:String=row.get("shape_type");let shape=match shape.as_str(){"triangle"=>ShapeType::Triangle,"square"=>ShapeType::Square,"circle"=>ShapeType::Circle,_=>return Err("Unsupported stored shape".into())};
  let id:i32=row.get("id");let life:String=row.get("life_state");
  roster.push(AvailableIndividual{id:id.to_string(),owner:row.get("player_id"),shape,alive:life=="alive",retired:row.get("is_retired"),locked:row.get("locked")});
 }
 prepare(player,&roster,choices).map_err(|error|format!("{:?}",error))
}
#[cfg(test)]mod saved_tests{
 use super::*;
 #[tokio::test]
 #[ignore="requires isolated local PostgreSQL with laboratory tables"]
 async fn saved_trial_uses_real_individuals_and_writes_nothing(){
  let pool=sqlx::PgPool::connect(&std::env::var("DATABASE_URL").unwrap()).await.unwrap();
  let player=format!("prep_fixture_{}",rand::random::<u64>());sqlx::query("INSERT INTO lab_players(id) VALUES($1)").bind(&player).execute(&pool).await.unwrap();
  let mut ids=Vec::new();for _ in 0..2{let id:i32=sqlx::query_scalar("INSERT INTO entities(shape_type,hp_gen,speed_gen,power_gen,energy_gen)VALUES('triangle',100,10,20,30)RETURNING id").fetch_one(&pool).await.unwrap();sqlx::query("INSERT INTO lab_owned_units(entity_id,player_id)VALUES($1,$2)").bind(id).bind(&player).execute(&pool).await.unwrap();ids.push(id);}
  let choices=vec![TrialChoice{individual_id:ids[1].to_string(),ability:SkillType::FiloTorbellino},TrialChoice{individual_id:ids[0].to_string(),ability:SkillType::FiloEstocada}];
  let before:serde_json::Value=sqlx::query_scalar("SELECT jsonb_agg(to_jsonb(o))FROM lab_owned_units o WHERE player_id=$1").bind(&player).fetch_one(&pool).await.unwrap();
  let p=prepare_saved_trial(&pool,&player,choices.clone()).await.unwrap();assert_eq!(p.equipment()[&ids[1].to_string()],SkillType::FiloTorbellino);assert_eq!(p.individuals[0].individual_id,ids[1].to_string());
  let after:serde_json::Value=sqlx::query_scalar("SELECT jsonb_agg(to_jsonb(o))FROM lab_owned_units o WHERE player_id=$1").bind(&player).fetch_one(&pool).await.unwrap();assert_eq!(before,after);
  assert!(prepare_saved_trial(&pool,"other-owner",choices.clone()).await.is_err());
  sqlx::query("UPDATE lab_owned_units SET life_state='dead'WHERE entity_id=$1").bind(ids[0]).execute(&pool).await.unwrap();assert!(prepare_saved_trial(&pool,&player,choices.clone()).await.is_err());
  sqlx::query("UPDATE lab_owned_units SET life_state='alive'WHERE entity_id=$1").bind(ids[0]).execute(&pool).await.unwrap();sqlx::query("UPDATE entities SET is_retired=TRUE WHERE id=$1").bind(ids[0]).execute(&pool).await.unwrap();assert!(prepare_saved_trial(&pool,&player,choices).await.is_err());
  sqlx::query("DELETE FROM lab_owned_units WHERE player_id=$1").bind(&player).execute(&pool).await.unwrap();for id in ids{sqlx::query("DELETE FROM entities WHERE id=$1").bind(id).execute(&pool).await.unwrap();}sqlx::query("DELETE FROM lab_players WHERE id=$1").bind(&player).execute(&pool).await.unwrap();
 }
}
