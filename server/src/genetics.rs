//! Bounded genetic combat snapshot. Missing snapshots retain the old fixture rules.
use serde::{Serialize,Deserialize};
#[derive(Clone,Debug,Serialize,Deserialize)]
pub struct CombatGenes{pub max_hp:i32,pub power_percent:i32,pub max_ap:i32,pub move_range:i32,pub hp_gen:f64,pub speed_gen:f64,pub power_gen:f64,pub energy_gen:f64,#[serde(default,skip_serializing_if="Option::is_none")]pub mutation:Option<crate::models::Mutation>}
impl CombatGenes{
 pub fn new(hp:i32,speed:f64,power:f64,energy:f64,raw_hp:f64)->Self{Self{max_hp:hp,power_percent:(100.0+(power-20.0)*0.75).round().clamp(85.0,115.0)as i32,max_ap:if energy<18.0{3}else{4},move_range:if speed>=28.0{2}else{1},hp_gen:raw_hp,speed_gen:speed,power_gen:power,energy_gen:energy,mutation:None}}
 pub fn with_mutation(mut self,m:Option<crate::models::Mutation>)->Self{self.mutation=m;self}
 pub fn damage(&self,base:i32)->i32{((base*self.power_percent+50)/100).max(1)}
}
/// Composition bonuses for the team of unit `id`. Only units with a combat snapshot (laboratory/hosted)
/// receive them; old fixtures without genes keep their previous rules.
pub fn synergy(state:&crate::skills::GameState,id:&str)->crate::skills::SynergyBonuses{
 #[cfg(test)]if SYN_OFF.with(|c|c.get())||std::env::var("MEOW_SYN_OFF").is_ok(){return Default::default();}
 if !state.combat_genes.contains_key(id){return Default::default();}
 let Some(team)=state.teams.iter().find(|t|t.entities.iter().any(|e|e.id==id))else{return Default::default()};
 let members:Vec<_>=state.entities.iter().filter(|e|e.hp>0&&team.entities.iter().any(|m|m.id==e.id)).map(|e|(e.shape,e.x,e.y)).collect();
 crate::skills::synergy_from_members(&members)
}
#[cfg(test)]thread_local!{
 /// Test-only, per thread: characterization tests written before composition bonuses can run without them.
 pub static SYN_OFF:std::cell::Cell<bool>=std::cell::Cell::new(false);
 pub static SYN_WANT:std::cell::Cell<bool>=std::cell::Cell::new(false);
}
pub const MAX_POWER_PERCENT:i32=130;
/// Aristas de diamante: hits land harder, and the unit takes more damage back.
pub const EDGE_POWER_BONUS:i32=10;
pub const EDGE_FRAGILITY_PERCENT:i32=10;
fn edges(g:&CombatGenes)->bool{g.mutation==Some(crate::models::Mutation::AristasDeDiamante)}
/// Superconductor: one extra square of movement per AP (never above 3), and the unit takes more damage back.
pub const SUPER_MOVE_BONUS:i32=1;
pub const SUPER_MOVE_CAP:i32=3;
pub const SUPER_FRAGILITY_PERCENT:i32=10;
fn superconductor(g:&CombatGenes)->bool{g.mutation==Some(crate::models::Mutation::Superconductor)}
pub fn damage(state:&crate::skills::GameState,id:&str,base:i32)->i32{state.combat_genes.get(id).map(|g|{let pct=(g.power_percent+synergy(state,id).damage_bonus+if edges(g){EDGE_POWER_BONUS}else{0}).min(MAX_POWER_PERCENT);((base*pct+50)/100).max(1)}).unwrap_or(base)}
pub fn defense_bonus(state:&crate::skills::GameState,id:&str)->i32{let fragile=state.combat_genes.get(id).map(|g|if edges(g){EDGE_FRAGILITY_PERCENT}else if superconductor(g){SUPER_FRAGILITY_PERCENT}else{0}).unwrap_or(0);(synergy(state,id).defense_bonus.clamp(0,50)-fragile).clamp(-EDGE_FRAGILITY_PERCENT,50)}
pub fn apply_defense(percent:i32,damage:i32)->i32{if percent==0||damage<=0{damage}else{(damage*(100-percent)/100).max(1)}}
pub fn init_ap(state:&mut crate::skills::GameState){let aps:Vec<(String,i32)>=state.entities.iter().map(|e|(e.id.clone(),max_ap(state,&e.id))).collect();for(id,ap) in aps{for e in state.entities.iter_mut().filter(|e|e.id==id){e.ap=ap;}for t in state.teams.iter_mut(){for e in t.entities.iter_mut().filter(|e|e.id==id){e.ap=ap;}}}}
pub fn defend(state:&crate::skills::GameState,id:&str,damage:i32)->i32{apply_defense(defense_bonus(state,id),damage)}
pub fn max_ap(state:&crate::skills::GameState,id:&str)->i32{state.combat_genes.get(id).map(|g|g.max_ap+synergy(state,id).ap_bonus).unwrap_or(4)}
pub fn movement(state:&crate::skills::GameState,id:&str)->i32{state.combat_genes.get(id).map(|g|{let base=if g.speed_gen+synergy(state,id).speed_bonus as f64>=28.0{g.move_range.max(2)}else{g.move_range};if superconductor(g){(base+SUPER_MOVE_BONUS).min(SUPER_MOVE_CAP)}else{base}}).unwrap_or(1)}
#[cfg(test)]mod tests{use super::*;#[test]fn baseline_preserves_fixture_and_extremes_are_bounded(){let b=CombatGenes::new(100,10.,20.,30.,100.);assert_eq!((b.damage(20),b.max_ap,b.move_range),(20,4,1));for p in[-1000.,1.,20.,40.,1000.]{for speed in[1.,10.,40.]{for energy in[1.,30.,40.]{let g=CombatGenes::new(100,speed,p,energy,100.);assert!((85..=115).contains(&g.power_percent));assert!((3..=4).contains(&g.max_ap));assert!((1..=2).contains(&g.move_range));assert!((17..=23).contains(&g.damage(20)));}}}}}
