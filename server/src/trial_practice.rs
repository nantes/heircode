//! Conservative practice opponent. No extra stats, hidden bonuses or alternate combat engine.
use crate::{messages::ActionType,skills::{GameState,SkillType}};
use std::collections::{VecDeque,HashSet};
pub fn choose(state:&GameState,player:&str)->Option<(String,ActionType)>{
 let team=state.teams.iter().find(|t|t.player_id==player)?;let actor=state.entities.iter().find(|e|e.id==state.current_turn&&e.hp>0&&team.entities.iter().any(|u|u.id==e.id))?;
 let enemies=state.entities.iter().filter(|e|e.hp>0&&!team.entities.iter().any(|u|u.id==e.id)).collect::<Vec<_>>();let distance=|x:i32,y:i32|enemies.iter().map(|e|(e.x-x).abs()+(e.y-y).abs()).min().unwrap_or(999);
 let target=enemies.iter().min_by_key(|e|((e.x-actor.x).abs()+(e.y-actor.y).abs(),e.hp))?;
 let skill=state.equipped_skills.get(&actor.id).copied();let ready=skill.is_some_and(|s|actor.skill_cooldowns.get(&s).copied().unwrap_or(0)==0);
 if ready{let s=skill.unwrap();let dist=(actor.x-target.x).abs()+(actor.y-target.y).abs();let(cost,range,alternate)=match s{SkillType::FiloEstocada=>(2,1,false),SkillType::FiloTorbellino=>(3,1,true),SkillType::PlacaFortaleza=>(2,0,false),SkillType::PlacaPulso=>(3,2,true),SkillType::OrbeSingularidad=>(3,3,false),SkillType::OrbeTeleport=>(2,4,true)};
  let safe_area=!matches!(s,SkillType::FiloTorbellino|SkillType::PlacaPulso)||!state.entities.iter().any(|e|e.hp>0&&e.id!=actor.id&&team.entities.iter().any(|u|u.id==e.id)&&{let center=if s==SkillType::FiloTorbellino{actor}else{*target};(e.x-center.x).abs()+(e.y-center.y).abs()<=1});
  if actor.ap>=cost&&safe_area&&(dist<=range||s==SkillType::PlacaFortaleza&&dist<=3&&actor.buffs.is_empty()){
   let action=if alternate{ActionType::SkillE{target_id:target.id.clone()}}else{ActionType::SkillQ{target_id:target.id.clone()}};return Some((actor.id.clone(),action));
  }
 }
 if actor.ap>=2&&distance(actor.x,actor.y)==1{return Some((actor.id.clone(),ActionType::Attack{target_id:target.id.clone()}))}
 if actor.ap>0{
  let blocked=|x,y|!(0..12).contains(&x)||!(0..10).contains(&y)||state.trial_pits.contains(&(x,y))||crate::trial_terrain::blocked(state,x,y)||state.entities.iter().any(|e|e.hp>0&&e.id!=actor.id&&e.x==x&&e.y==y);
  let mut queue=VecDeque::from([(actor.x,actor.y,None)]);let mut seen=HashSet::from([(actor.x,actor.y)]);
  while let Some((x,y,first))=queue.pop_front(){if distance(x,y)==1{if let Some((x,y))=first{let range=crate::genetics::movement(state,&actor.id);let(nx,ny)=(x+(x-actor.x),y+(y-actor.y));let(x,y)=if range>=2&&!blocked(nx,ny)&&distance(nx,ny)<distance(x,y){(nx,ny)}else{(x,y)};return Some((actor.id.clone(),ActionType::Move{x,y}))}break}
   for(nx,ny)in[(x+1,y),(x,y+1),(x-1,y),(x,y-1)]{if !blocked(nx,ny)&&seen.insert((nx,ny)){queue.push_back((nx,ny,first.or(Some((nx,ny)))));}}
  }
 }
 Some((actor.id.clone(),ActionType::EndTurn))
}
