//! LOCAL PROTOTYPE, not wired to clubs, hosting or the client.
//! A league table shared by several human clubs, with bots filling the free seats.
//! Pure model: it pairs seats, waits for human results and resolves bot-only matches.
//! It never touches units, casualties or the database, so no rule about deaths is decided here.
//! Product questions (live or deferred human matches, who dies, timeouts) are NOT answered by this file.
use crate::league::{self,LeagueTable,Outcome,Row,CLUBS,ROUNDS};
use std::collections::HashMap;

#[derive(Clone,Debug,PartialEq)]
pub enum Seat{Human(String),Bot(String)}
impl Seat{pub fn name(&self)->&str{match self{Seat::Human(n)|Seat::Bot(n)=>n}}pub fn is_human(&self)->bool{matches!(self,Seat::Human(_))}}

#[derive(Clone,Debug,PartialEq)]
pub struct SharedLeague{pub tier:String,pub season:i32,pub round:i32,pub seats:Vec<Seat>,pub rows:Vec<Row>}

#[derive(Clone,Copy,Debug,PartialEq)]
pub enum FixtureKind{HumanVsHuman,HumanVsBot,BotVsBot}
#[derive(Clone,Copy,Debug,PartialEq)]
pub struct Fixture{pub home:usize,pub away:usize,pub kind:FixtureKind}
#[derive(Debug,PartialEq)]
pub enum SettleError{Pending(Vec<(usize,usize)>),Closed,Unknown((usize,usize))}

impl SharedLeague{
 /// Seats 0..humans.len() are the humans; the remaining seats are bots of the tier.
 pub fn new(tier:&str,season:i32,humans:&[&str])->Result<Self,String>{
  if humans.is_empty(){return Err("Hace falta al menos un club humano".into())}
  if humans.len()>CLUBS{return Err("Más clubes humanos que plazas".into())}
  let mut seen=std::collections::HashSet::new();for h in humans{if !seen.insert(*h){return Err("Club humano repetido".into())}}
  let names:&[&str;8]=if tier=="A"{&league::NAMES_A}else{&league::NAMES_B};
  let mut seats:Vec<Seat>=humans.iter().map(|h|Seat::Human(h.to_string())).collect();
  for n in names.iter(){if seats.len()>=CLUBS{break}if humans.contains(n){continue}seats.push(Seat::Bot(n.to_string()))}
  let rows=seats.iter().map(|s|Row{name:s.name().to_string(),bot:!s.is_human(),points:0,wins:0,draws:0,losses:0}).collect();
  Ok(Self{tier:tier.into(),season,round:0,seats,rows})
 }
 pub fn fixtures(&self)->Vec<Fixture>{
  if self.round>=ROUNDS{return vec![]}
  LeagueTable::pairs(self.round).into_iter().map(|(a,b)|{let kind=match(self.seats[a].is_human(),self.seats[b].is_human()){(true,true)=>FixtureKind::HumanVsHuman,(false,false)=>FixtureKind::BotVsBot,_=>FixtureKind::HumanVsBot};Fixture{home:a,away:b,kind}}).collect()
 }
 /// The seat a given human club meets this round, if any.
 pub fn opponent_of(&self,human:&str)->Option<&Seat>{
  let i=self.seats.iter().position(|s|matches!(s,Seat::Human(n) if n==human))?;
  self.fixtures().into_iter().find_map(|f|if f.home==i{Some(&self.seats[f.away])}else if f.away==i{Some(&self.seats[f.home])}else{None})
 }
 fn apply(row:&mut Row,o:Outcome){match o{Outcome::Win=>{row.points+=3;row.wins+=1}Outcome::Draw=>{row.points+=1;row.draws+=1}Outcome::Loss=>row.losses+=1}}
 fn flip(o:Outcome)->Outcome{match o{Outcome::Win=>Outcome::Loss,Outcome::Loss=>Outcome::Win,Outcome::Draw=>Outcome::Draw}}
 /// `results` maps (home,away) of every fixture that involves a human to the HOME side's outcome.
 /// Bot-only fixtures are resolved here. Nothing changes unless every human fixture has a result.
 pub fn settle_round(&mut self,results:&HashMap<(usize,usize),Outcome>)->Result<(),SettleError>{
  if self.round>=ROUNDS{return Err(SettleError::Closed)}
  let fixtures=self.fixtures();let keys:Vec<(usize,usize)>=fixtures.iter().map(|f|(f.home,f.away)).collect();
  if let Some(k)=results.keys().find(|k|!keys.contains(k)){return Err(SettleError::Unknown(*k))}
  let missing:Vec<(usize,usize)>=fixtures.iter().filter(|f|f.kind!=FixtureKind::BotVsBot&&!results.contains_key(&(f.home,f.away))).map(|f|(f.home,f.away)).collect();
  if !missing.is_empty(){return Err(SettleError::Pending(missing))}
  for f in &fixtures{
   let (x,y)=match f.kind{FixtureKind::BotVsBot=>LeagueTable::bot_match(&self.rows,&self.tier,self.season,self.round,f.home,f.away),_=>{let o=results[&(f.home,f.away)];(o,Self::flip(o))}};
   Self::apply(&mut self.rows[f.home],x);Self::apply(&mut self.rows[f.away],y);
  }
  self.round+=1;Ok(())
 }
 pub fn standing(&self)->Vec<String>{LeagueTable::order(&self.rows,self.season).into_iter().map(|i|self.rows[i].name.clone()).collect()}
}

#[cfg(test)]
mod tests{use super::*;
 fn league(humans:&[&str])->SharedLeague{SharedLeague::new("B",1,humans).unwrap()}
 fn all_home_win(l:&SharedLeague)->HashMap<(usize,usize),Outcome>{l.fixtures().into_iter().filter(|f|f.kind!=FixtureKind::BotVsBot).map(|f|((f.home,f.away),Outcome::Win)).collect()}
 #[test]fn two_humans_and_six_bots_fill_eight_unique_seats(){let l=league(&["Ana","Beto"]);assert_eq!(l.seats.len(),8);assert_eq!(l.seats.iter().filter(|s|s.is_human()).count(),2);let mut n:Vec<&str>=l.seats.iter().map(|s|s.name()).collect();n.sort();n.dedup();assert_eq!(n.len(),8);}
 #[test]fn full_season_every_pair_meets_once_and_the_humans_meet_once(){let l=league(&["Ana","Beto"]);let mut pairs=std::collections::HashSet::new();let mut human_meetings=0;let mut s=l.clone();for _ in 0..ROUNDS{let fx=s.fixtures();assert_eq!(fx.len(),4);let mut used=std::collections::HashSet::new();for f in &fx{assert!(used.insert(f.home)&&used.insert(f.away),"a seat plays twice in a round");let key=(f.home.min(f.away),f.home.max(f.away));assert!(pairs.insert(key),"repeated pairing");if f.kind==FixtureKind::HumanVsHuman{human_meetings+=1}}let r=all_home_win(&s);s.settle_round(&r).unwrap();}assert_eq!(pairs.len(),28);assert_eq!(human_meetings,1);assert!(s.fixtures().is_empty());}
 #[test]fn round_waits_for_every_human_result_and_changes_nothing_until_then(){let mut l=league(&["Ana","Beto"]);let before=l.clone();let mut r=all_home_win(&l);let k=*r.keys().next().unwrap();r.remove(&k);match l.settle_round(&r){Err(SettleError::Pending(m))=>assert_eq!(m,vec![k]),other=>panic!("{other:?}")}assert_eq!(l,before);}
 #[test]fn unknown_fixture_is_rejected(){let mut l=league(&["Ana","Beto"]);let mut r=all_home_win(&l);r.insert((7,7),Outcome::Win);assert!(matches!(l.settle_round(&r),Err(SettleError::Unknown((7,7)))));assert_eq!(l.round,0);}
 #[test]fn human_vs_human_result_is_mirrored_and_points_add_up(){let mut l=league(&["Ana","Beto"]);let mut total=0;for _ in 0..ROUNDS{let mut r=HashMap::new();for f in l.fixtures(){if f.kind==FixtureKind::HumanVsHuman{r.insert((f.home,f.away),Outcome::Draw);}else if f.kind==FixtureKind::HumanVsBot{r.insert((f.home,f.away),Outcome::Loss);}}l.settle_round(&r).unwrap();total=l.rows.iter().map(|x|x.points).sum::<i32>();}
  let played:i32=l.rows.iter().map(|x|x.wins+x.draws+x.losses).sum();assert_eq!(played,56,"8 clubs x 7 rounds");let wins:i32=l.rows.iter().map(|x|x.wins).sum();let losses:i32=l.rows.iter().map(|x|x.losses).sum();assert_eq!(wins,losses,"each decisive match has one winner and one loser");let draws:i32=l.rows.iter().map(|x|x.draws).sum();assert_eq!(total,3*wins+draws);assert_eq!(draws%2,0);
  let ana=&l.rows[0];let beto=&l.rows[1];assert_eq!(ana.draws+ana.wins+ana.losses,7);assert_eq!(beto.draws+beto.wins+beto.losses,7);}
 #[test]fn same_inputs_give_the_same_table(){let run=||{let mut l=league(&["Ana","Beto"]);for _ in 0..ROUNDS{let r=all_home_win(&l);l.settle_round(&r).unwrap();}l.standing()};assert_eq!(run(),run());}
 #[test]fn opponent_of_names_the_fixture_partner_and_is_symmetric(){let l=league(&["Ana","Beto"]);for r in 0..ROUNDS{let mut s=l.clone();s.round=r;let a=s.opponent_of("Ana").unwrap().name().to_string();let b=s.opponent_of("Beto").unwrap().name().to_string();if a=="Beto"{assert_eq!(b,"Ana")}else{assert_ne!(b,"Ana")}}assert!(l.opponent_of("Nadie").is_none());}
 #[test]fn invalid_setups_are_refused(){assert!(SharedLeague::new("B",1,&[]).is_err());assert!(SharedLeague::new("B",1,&["A","A"]).is_err());let nine:Vec<String>=(0..9).map(|i|format!("h{i}")).collect();let refs:Vec<&str>=nine.iter().map(|s|s.as_str()).collect();assert!(SharedLeague::new("B",1,&refs).is_err());}
 #[test]fn eight_humans_need_no_bots_and_a_lone_human_gets_seven_bots(){let eight:Vec<String>=(0..8).map(|i|format!("h{i}")).collect();let refs:Vec<&str>=eight.iter().map(|s|s.as_str()).collect();let l=SharedLeague::new("A",1,&refs).unwrap();assert!(l.seats.iter().all(|s|s.is_human()));let one=SharedLeague::new("A",1,&["Solo"]).unwrap();assert_eq!(one.seats.iter().filter(|s|!s.is_human()).count(),7);}
}
