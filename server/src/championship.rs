//! End-of-season championship: the 4 best clubs of League A and the 4 best of League B meet in a
//! knockout (quarterfinal, semifinal, final). Bots fill every slot the player does not hold.
//! Pure model: it does not touch matches, rosters or permadeath. The player's own tie is a real
//! encounter decided by the caller (Win or Loss); a draw is settled by a fixed, seeded shootout roll.
//! Prototype rules, numbers to be tuned. No prize, market or transfer is implied.
use crate::league::{hash,strength,LeagueTable,Outcome,PLAYER};
use serde::{Serialize,Deserialize};
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq)]
pub struct Entrant{pub name:String,pub tier:String}
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq)]
pub struct Tie{pub a:Entrant,pub b:Entrant,pub winner:Option<String>}
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq)]
pub struct Championship{pub season:i32,pub round:usize,pub rounds:Vec<Vec<Tie>>,pub champion:Option<String>}
pub const ROUND_NAMES:[&str;3]=["Cuartos","Semifinal","Final"];
impl Championship{
 /// Seeds from both finished leagues. Pairing: A1-B4, B1-A4, A2-B3, B2-A3, so no tie is A vs A or B vs B in round one.
 pub fn qualify(table:&LeagueTable)->Self{
  let top=|rows:&[crate::league::Row],tier:&str|->Vec<Entrant>{LeagueTable::order(rows,table.season).into_iter().take(4).map(|i|Entrant{name:rows[i].name.clone(),tier:tier.into()}).collect()};
  let(a,b)=if table.tier=="A"{(top(&table.rows,"A"),top(&table.other_rows,"B"))}else{(top(&table.other_rows,"A"),top(&table.rows,"B"))};
  let tie=|x:&Entrant,y:&Entrant|Tie{a:x.clone(),b:y.clone(),winner:None};
  Self{season:table.season,round:0,rounds:vec![vec![tie(&a[0],&b[3]),tie(&b[0],&a[3]),tie(&a[1],&b[2]),tie(&b[1],&a[2])]],champion:None}
 }
 pub fn player_tie(&self)->Option<usize>{if self.champion.is_some(){return None}self.rounds.get(self.round)?.iter().position(|t|t.winner.is_none()&&(t.a.name==PLAYER||t.b.name==PLAYER))}
 fn bot_winner(&self,t:&Tie)->String{
  let s=|e:&Entrant|strength(&e.name,&e.tier);let roll=(hash(&format!("{}{}",t.a.name,t.b.name),self.season as u64*1000+self.round as u64)%100) as i64;
  if roll<50+(s(&t.a)-s(&t.b))/2{t.a.name.clone()}else{t.b.name.clone()}
 }
 /// Plays the current round. `player` is the real result of the player's tie, if the player is in it.
 /// Returns the champion's name when the final is played.
 pub fn play_round(&mut self,player:Option<Outcome>)->Option<String>{
  if self.champion.is_some(){return self.champion.clone()}
  let pt=self.player_tie();assert!(pt.is_none()||player.is_some(),"the player's tie needs a real result");
  let round=self.round;let mut done=self.rounds[round].clone();
  for(i,t)in done.iter_mut().enumerate(){
   let w=if Some(i)==pt{let me_a=t.a.name==PLAYER;match player.unwrap(){Outcome::Win=>PLAYER.to_string(),Outcome::Loss=>if me_a{t.b.name.clone()}else{t.a.name.clone()},Outcome::Draw=>{let r=hash(&format!("{}{}",t.a.name,t.b.name),self.season as u64*77+round as u64)%2==0;if r==me_a{PLAYER.to_string()}else if me_a{t.b.name.clone()}else{t.a.name.clone()}}}}else{self.bot_winner(t)};
   t.winner=Some(w);
  }
  let winners:Vec<String>=done.iter().map(|t|t.winner.clone().unwrap()).collect();
  let find=|n:&str|->Entrant{self.rounds[round].iter().flat_map(|t|[t.a.clone(),t.b.clone()]).find(|e|e.name==n).unwrap()};
  let next:Vec<Tie>=if winners.len()==1{vec![]}else{winners.chunks(2).map(|p|Tie{a:find(&p[0]),b:find(&p[1]),winner:None}).collect()};
  self.rounds[round]=done;
  if winners.len()==1{self.champion=Some(winners[0].clone());return self.champion.clone()}
  self.rounds.push(next);self.round+=1;None
 }
 /// One line for the club history: who won and how far the player got.
 pub fn summary(&self)->String{let champ=self.champion.clone().unwrap_or_else(||"sin terminar".into());let me=if champ==PLAYER{"tu club: campeón".to_string()}else{match self.rounds.iter().rposition(|r|r.iter().any(|t|t.a.name==PLAYER||t.b.name==PLAYER)){Some(i)=>format!("tu club: eliminado en {}",ROUND_NAMES[i.min(2)]),None=>"tu club no clasificó".to_string()}};format!("T{} campeón {} · {}",self.season,champ,me)}
 pub fn round_name(&self)->&'static str{ROUND_NAMES[self.round.min(2)]}
}
#[cfg(test)]mod tests{use super::*;use crate::league::{ROUNDS};
 fn finished(tier:&str)->LeagueTable{let mut t=LeagueTable::new(tier,1);for _ in 0..ROUNDS-1{t.play_round(Outcome::Win);}
  // play the last round without letting the league roll over: use the table state before closing
  t}
 #[test]fn summary_says_who_won_and_how_far_the_player_got(){
  let mut c=Championship::qualify(&finished("B"));while c.play_round(Some(Outcome::Win)).is_none(){}
  assert!(c.summary().contains("tu club: campeón"),"{}",c.summary());
  let mut l=Championship::qualify(&finished("B"));l.play_round(Some(Outcome::Win));l.play_round(Some(Outcome::Loss));
  assert!(l.summary().contains("eliminado en Semifinal"),"{}",l.summary());
 }
 #[test]fn bracket_has_four_from_each_tier_and_no_same_tier_tie_in_round_one(){
  for tier in["A","B"]{let c=Championship::qualify(&finished(tier));let r=&c.rounds[0];assert_eq!(r.len(),4);
   assert!(r.iter().all(|t|t.a.tier!=t.b.tier),"{r:?}");
   let all:Vec<&Entrant>=r.iter().flat_map(|t|[&t.a,&t.b]).collect();assert_eq!(all.iter().filter(|e|e.tier=="A").count(),4);assert_eq!(all.iter().filter(|e|e.tier=="B").count(),4);
   let names:std::collections::BTreeSet<_>=all.iter().map(|e|&e.name).collect();assert_eq!(names.len(),8,"no duplicates");}
 }
 #[test]fn a_full_championship_ends_with_one_champion_in_three_rounds_and_is_reproducible(){
  let run=||{let mut c=Championship::qualify(&finished("A"));let mut n=0;loop{n+=1;let pt=c.player_tie();let r=c.play_round(pt.map(|_|Outcome::Win));if r.is_some(){return(r.unwrap(),n,c)}}};
  let(w1,n,c1)=run();let(w2,_,c2)=run();assert_eq!(n,3);assert_eq!(w1,w2);assert_eq!(c1,c2);assert_eq!(c1.rounds.iter().map(|r|r.len()).collect::<Vec<_>>(),vec![4,2,1]);
 }
 #[test]fn the_player_needs_a_real_result_and_a_loss_removes_the_club_while_bots_finish(){
  let mut c=Championship::qualify(&finished("A"));assert!(c.rounds[0].iter().any(|t|t.a.name==PLAYER||t.b.name==PLAYER),"leader of A qualifies");
  assert!(std::panic::catch_unwind(||{let mut d=Championship::qualify(&finished("A"));d.play_round(None);}).is_err());
  c.play_round(Some(Outcome::Loss));assert!(c.player_tie().is_none(),"eliminated");
  let mut champ=None;while champ.is_none(){champ=c.play_round(None);}assert_ne!(champ.unwrap(),PLAYER);
 }
 #[test]fn the_winner_of_every_tie_is_one_of_its_two_entrants(){
  let mut c=Championship::qualify(&finished("B"));while c.champion.is_none(){let pt=c.player_tie();c.play_round(pt.map(|_|Outcome::Draw));}
  assert!(c.rounds.iter().flatten().all(|t|t.winner.as_ref().is_some_and(|w|*w==t.a.name||*w==t.b.name)));
 }
}
