//! Two-tier league (A above B) with bot clubs filling every empty slot.
//! The player's own matches are real encounters; matches between bot clubs are resolved here
//! from fixed strengths and a deterministic roll, so a season is reproducible and testable.
//! Prototype rules, numbers to be tuned: 8 clubs, 7 rounds, 3/1/0 points, 2 up and 2 down.
use serde::{Serialize,Deserialize};
pub const CLUBS:usize=8;
pub const ROUNDS:i32=CLUBS as i32-1;
pub const MOVES:usize=2;
pub const PLAYER:&str="Tu club";
pub(crate) const NAMES_B:[&str;8]=["Atlas","Zona Sur","Norte FC","Ribera","Orión","Vértice","Prisma","Cima"];
pub(crate) const NAMES_A:[&str;8]=["Cometa","Delta","Faro","Gamma","Helio","Icaro","Jade","Kilo"];
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq)]
pub struct Row{pub name:String,pub bot:bool,pub points:i32,pub wins:i32,pub draws:i32,pub losses:i32}
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq)]
pub struct SeasonRecord{pub season:i32,pub tier:String,pub rank:usize,pub points:i32,pub outcome:String}
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq)]
pub struct LeagueTable{pub tier:String,pub season:i32,pub round:i32,pub rows:Vec<Row>,#[serde(default)]pub standing:Vec<String>,#[serde(default)]pub next:String,#[serde(default)]pub other_tier:String,#[serde(default)]pub other_rows:Vec<Row>,#[serde(default)]pub history:Vec<SeasonRecord>}
#[derive(Clone,Copy,Debug,PartialEq)]pub enum Outcome{Win,Draw,Loss}
#[derive(Clone,Debug,PartialEq)]
pub struct Closed{pub rank:usize,pub points:i32,pub from:String,pub to:String,pub text:String}
fn mix(mut x:u64)->u64{x^=x>>33;x=x.wrapping_mul(0xff51afd7ed558ccd);x^=x>>33;x=x.wrapping_mul(0xc4ceb9fe1a85ec53);x^=x>>33;x}
pub(crate) fn hash(name:&str,extra:u64)->u64{let mut h=extra^0x9e3779b97f4a7c15;for b in name.bytes(){h=mix(h^b as u64);}h}
/// Fixed strength 0..=99 per bot; tier A bots start stronger on average.
pub fn name_key(name:&str)->String{format!("{:016x}",hash(name,11))}
pub fn strength(name:&str,tier:&str)->i64{(hash(name,7)%60) as i64+if tier=="A"{30}else{0}}
impl LeagueTable{
 fn roster(tier:&str)->Vec<Row>{(if tier=="A"{NAMES_A}else{NAMES_B}).iter().map(|n|Row{name:n.to_string(),bot:true,points:0,wins:0,draws:0,losses:0}).collect()}
 fn player_row()->Row{Row{name:PLAYER.into(),bot:false,points:0,wins:0,draws:0,losses:0}}
 /// A new world: the player in `tier`, bots filling that league and the other one.
 pub fn new(tier:&str,season:i32)->Self{
  let other=if tier=="A"{"B"}else{"A"};let mut rows=vec![Self::player_row()];rows.extend(Self::roster(tier).into_iter().take(CLUBS-1));
  let mut t=Self{tier:tier.into(),season,round:0,rows,standing:vec![],next:String::new(),other_tier:other.into(),other_rows:Self::roster(other),history:vec![]};t.refresh();t
 }
 pub fn refresh(&mut self){self.next=self.next_opponent().map(|r|r.name.clone()).unwrap_or_default();self.standing=Self::order(&self.rows,self.season).into_iter().map(|i|self.rows[i].name.clone()).collect();}
 fn tie(season:i32,name:&str)->u64{hash(name,season as u64*7919+3)}
 pub(crate) fn order(rows:&[Row],season:i32)->Vec<usize>{let mut o:Vec<usize>=(0..rows.len()).collect();o.sort_by(|&i,&j|{let(a,b)=(&rows[i],&rows[j]);b.points.cmp(&a.points).then(b.wins.cmp(&a.wins)).then(Self::tie(season,&a.name).cmp(&Self::tie(season,&b.name)))});o}
 /// Circle-method pairings of club indexes for a round (index 0 is the player).
 pub fn pairs(round:i32)->Vec<(usize,usize)>{
  let mut arr:Vec<usize>=(0..CLUBS).collect();let r=(round.rem_euclid(ROUNDS)) as usize;
  arr[1..].rotate_right(r);(0..CLUBS/2).map(|i|(arr[i],arr[CLUBS-1-i])).collect()
 }
 pub fn rank(&self)->usize{Self::order(&self.rows,self.season).iter().position(|&i|i==0).unwrap()+1}
 pub fn next_opponent(&self)->Option<&Row>{if self.round>=ROUNDS{return None}Self::pairs(self.round).into_iter().find_map(|(a,b)|if a==0{Some(b)}else if b==0{Some(a)}else{None}).map(|i|&self.rows[i])}
 fn apply(row:&mut Row,o:Outcome){match o{Outcome::Win=>{row.points+=3;row.wins+=1}Outcome::Draw=>{row.points+=1;row.draws+=1}Outcome::Loss=>row.losses+=1}}
 pub(crate) fn bot_match(rows:&[Row],tier:&str,season:i32,round:i32,a:usize,b:usize)->(Outcome,Outcome){
  let(sa,sb)=(strength(&rows[a].name,tier),strength(&rows[b].name,tier));
  let roll=(hash(&format!("{}{}",rows[a].name,rows[b].name),season as u64*100+round as u64)%100) as i64;
  let edge=(sa-sb)/2;
  if roll<20{(Outcome::Draw,Outcome::Draw)}else if roll<60+edge{(Outcome::Win,Outcome::Loss)}else{(Outcome::Loss,Outcome::Win)}
 }
 /// Record the player's real result for the current round and resolve the bot-only matches.
 /// When the last round is played the season closes and `next` holds the table for the next one.
 pub fn play_round(&mut self,player:Outcome)->Option<(Closed,LeagueTable)>{
  if self.round>=ROUNDS{return None}
  for(a,b)in Self::pairs(self.round){
   if a==0||b==0{let bot=if a==0{b}else{a};Self::apply(&mut self.rows[0],player);let o=match player{Outcome::Win=>Outcome::Loss,Outcome::Loss=>Outcome::Win,Outcome::Draw=>Outcome::Draw};Self::apply(&mut self.rows[bot],o);}
   else{let(x,y)=Self::bot_match(&self.rows,&self.tier,self.season,self.round,a,b);Self::apply(&mut self.rows[a],x);Self::apply(&mut self.rows[b],y);}
  }
  for(a,b)in Self::pairs(self.round){let(x,y)=Self::bot_match(&self.other_rows,&self.other_tier,self.season,self.round,a,b);Self::apply(&mut self.other_rows[a],x);Self::apply(&mut self.other_rows[b],y);}
  self.round+=1;self.refresh();
  if self.round<ROUNDS{return None}
  let rank=self.rank();let points=self.rows[0].points;
  // Both leagues close together: the two best of B and the two worst of A trade places, names intact.
  let(b_rows,a_rows)=if self.tier=="B"{(&self.rows,&self.other_rows)}else{(&self.other_rows,&self.rows)};
  let(b_ord,a_ord)=(Self::order(b_rows,self.season),Self::order(a_rows,self.season));
  let up:Vec<String>=b_ord.iter().take(MOVES).map(|&i|b_rows[i].name.clone()).collect();
  let down:Vec<String>=a_ord.iter().rev().take(MOVES).map(|&i|a_rows[i].name.clone()).collect();
  let fresh=|r:&Row|Row{name:r.name.clone(),bot:r.bot,points:0,wins:0,draws:0,losses:0};
  let new_a:Vec<Row>=a_rows.iter().filter(|r|!down.contains(&r.name)).chain(b_rows.iter().filter(|r|up.contains(&r.name))).map(fresh).collect();
  let new_b:Vec<Row>=b_rows.iter().filter(|r|!up.contains(&r.name)).chain(a_rows.iter().filter(|r|down.contains(&r.name))).map(fresh).collect();
  let to=if new_a.iter().any(|r|r.name==PLAYER){"A"}else{"B"};
  let outcome=if self.tier=="B"&&to=="A"{"Ascenso"}else if self.tier=="A"&&to=="B"{"Descenso"}else{"Permanencia"};
  let text=format!("Temporada {} cerrada: puesto {rank} de {CLUBS} con {points} puntos en la Liga {}. {outcome}{}.",self.season,self.tier,if outcome=="Permanencia"{String::new()}else{format!(": Liga {} → Liga {to}",self.tier)});
  let mut history=self.history.clone();history.push(SeasonRecord{season:self.season,tier:self.tier.clone(),rank,points,outcome:outcome.into()});
  let(own,other,other_tier)=if to=="A"{(new_a,new_b,"B")}else{(new_b,new_a,"A")};
  let mut rows=vec![Self::player_row()];rows.extend(own.into_iter().filter(|r|r.name!=PLAYER));
  let mut next=LeagueTable{tier:to.into(),season:self.season+1,round:0,rows,standing:vec![],next:String::new(),other_tier:other_tier.into(),other_rows:other,history};next.refresh();
  Some((Closed{rank,points,from:self.tier.clone(),to:to.into(),text},next))
 }
}
#[cfg(test)]mod tests{use super::*;
 fn names(t:&LeagueTable)->std::collections::BTreeSet<String>{t.rows.iter().chain(t.other_rows.iter()).map(|r|r.name.clone()).collect()}
 #[test]fn promotion_and_relegation_swap_exactly_two_clubs_keeping_every_identity(){
  let mut t=LeagueTable::new("B",1);let all=names(&t);assert_eq!(all.len(),2*CLUBS);
  for season in 0..6{
   let before=t.clone();let mut closed=None;for r in 0..ROUNDS{closed=t.play_round(if (r+season)%2==0{Outcome::Win}else{Outcome::Draw});}
   let(_,next)=closed.unwrap();
   assert_eq!((next.rows.len(),next.other_rows.len()),(CLUBS,CLUBS),"each league keeps exactly 8");assert_eq!(names(&next),all,"no club lost, none duplicated");
   assert!(next.rows.iter().chain(next.other_rows.iter()).all(|r|r.points==0&&r.wins+r.draws+r.losses==0));
   let tier_of=|t:&LeagueTable,n:&str|if t.rows.iter().any(|r|r.name==n){t.tier.clone()}else{t.other_tier.clone()};
   let moved=all.iter().filter(|n|tier_of(&before,n)!=tier_of(&next,n)).count();assert_eq!(moved,2*MOVES,"exactly 2 up and 2 down");
   assert_eq!(next.rows[0].name,PLAYER);assert!(!next.rows[0].bot);assert_eq!(next.rows.iter().filter(|r|!r.bot).count(),1);
   t=next;
  }
 }
 #[test]fn tie_break_does_not_depend_on_alphabetical_order_of_the_name(){
  // Equal points and wins: the order comes from a seeded hash, so it changes from season to season and no name is favoured.
  let rows:Vec<Row>=["Aaa","Mmm","Zzz","Tu club"].iter().map(|n|Row{name:n.to_string(),bot:true,points:3,wins:1,draws:0,losses:0}).collect();
  let firsts:std::collections::BTreeSet<usize>=(1..40).map(|s|LeagueTable::order(&rows,s)[0]).collect();assert!(firsts.len()>=3,"{firsts:?}");
 }
 #[test]fn every_round_pairs_each_club_once_and_the_season_meets_everyone_once(){
  let mut met=std::collections::HashSet::new();
  for r in 0..ROUNDS{let p=LeagueTable::pairs(r);let mut seen=std::collections::HashSet::new();for(a,b)in &p{assert!(seen.insert(*a)&&seen.insert(*b));assert!(met.insert((*a.min(b),*a.max(b))),"pair repeated");}assert_eq!(seen.len(),CLUBS);}
  assert_eq!(met.len(),CLUBS*(CLUBS-1)/2);
 }
 #[test]fn seasons_are_reproducible_and_points_are_consistent(){
  let run=||{let mut t=LeagueTable::new("B",1);let mut last=None;for r in 0..ROUNDS{last=t.play_round(if r%3==0{Outcome::Loss}else if r%3==1{Outcome::Draw}else{Outcome::Win});}(t,last)};
  let(a,la)=run();let(b,lb)=run();assert_eq!(a,b);assert_eq!(la,lb);
  let total_points:i32=a.rows.iter().map(|r|r.points).sum();let games:i32=a.rows.iter().map(|r|r.wins+r.draws+r.losses).sum();assert_eq!(games,ROUNDS*CLUBS as i32);
  let draws:i32=a.rows.iter().map(|r|r.draws).sum();assert_eq!(total_points,3*(games/2-draws/2)+draws);
  for r in &a.rows{assert_eq!(r.wins+r.draws+r.losses,ROUNDS);}
 }
 #[test]fn winning_everything_in_b_promotes_and_losing_everything_in_a_relegates_bots_fill_every_slot(){
  let mut t=LeagueTable::new("B",1);assert!(t.rows.iter().skip(1).all(|r|r.bot)&&!t.rows[0].bot);let mut closed=None;for _ in 0..ROUNDS{closed=t.play_round(Outcome::Win);}
  let(c,next)=closed.unwrap();assert_eq!((c.rank,c.from.as_str(),c.to.as_str()),(1,"B","A"));assert_eq!((next.tier.as_str(),next.season,next.round),("A",2,0));assert_eq!(next.history.len(),1);assert_eq!(next.rows.len(),CLUBS);
  let mut t=next;let mut closed=None;for _ in 0..ROUNDS{closed=t.play_round(Outcome::Loss);}
  let(c,next)=closed.unwrap();assert_eq!((c.rank,c.to.as_str()),(CLUBS,"B"));assert_eq!(next.tier,"B");assert_eq!(next.history.len(),2);
 }
 #[test]fn a_middle_finish_keeps_the_tier_and_no_round_after_close(){
  let mut t=LeagueTable::new("B",1);let mut closed=None;for r in 0..ROUNDS{closed=t.play_round(if r<3{Outcome::Win}else{Outcome::Loss});}
  let(c,next)=closed.unwrap();if c.rank>MOVES{assert_eq!(next.tier,"B");assert!(c.text.contains("Permanencia"));}
  assert!(t.play_round(Outcome::Win).is_none());
 }
 #[test]fn dump_closed_season_for_client_render_check(){
  use Outcome::*;let mut t=LeagueTable::new("B",1);let mut text=String::new();
  for o in[Win,Win,Win,Draw,Win,Win,Loss]{if let Some((closed,n))=t.play_round(o){text=closed.text.clone();t=n;}}
  assert!(!text.is_empty(),"the seventh round must close the season");
  std::fs::write("/tmp/league-closed.json",serde_json::json!({"table":t,"text":text}).to_string()).unwrap();
 }
 #[test]fn dump_mid_season_table_for_client_render_check(){
  use Outcome::*;let mut t=LeagueTable::new("B",1);
  for o in[Win,Win,Draw,Win,Loss,Win,Win,Win,Draw,Win,Win,Win,Win,Win,Win]{if let Some((_,n))=t.play_round(o){t=n;}}
  // after one closed season the history is filled; then a mid-season table of season 2
  let mid=serde_json::to_string(&t).unwrap();
  std::fs::write("/tmp/league-mid.json",mid).unwrap();
 }
}
