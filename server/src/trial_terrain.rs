//! Optional experiment fixture, not the separate legacy terrain simulation.
use crate::skills::GameState;
use serde::{Serialize,Deserialize};
#[derive(Debug,Clone,Serialize,Deserialize)]pub struct TrialWall{pub x:i32,pub y:i32,pub hp:i32}
pub fn blocked(state:&GameState,x:i32,y:i32)->bool{state.trial_walls.iter().any(|w|w.x==x&&w.y==y&&w.hp>0)}
pub fn strike(state:&mut GameState,actor:usize,x:i32,y:i32)->Result<(),&'static str>{
 if state.equipped_skills.is_empty(){return Err("InvalidTarget")}
 let a=&state.entities[actor];if a.ap<2{return Err("InsufficientAP")}
 if (a.x-x).abs()+(a.y-y).abs()!=1{return Err("OutOfRange")}
 let damage=crate::genetics::damage(state,&a.id,20);
 let wall=state.trial_walls.iter_mut().find(|w|w.x==x&&w.y==y&&w.hp>0).ok_or("InvalidTarget")?;
 wall.hp=(wall.hp-damage).max(0);if wall.hp==0{state.trial_debris.push((x,y));}state.entities[actor].ap-=2;Ok(())
}
/// Cover applies to direct damage once, not pit death. Does not change displacement.
pub fn cover(state:&mut GameState,before:&[(String,i32,i32,i32)]){
 for e in &mut state.entities{if let Some((_,x,y,hp))=before.iter().find(|(id,_,_,_)|id==&e.id){let damage=hp.saturating_sub(e.hp);if damage>0&&state.trial_debris.contains(&(*x,*y)){e.hp=hp-((damage*70+99)/100);}}}
}
