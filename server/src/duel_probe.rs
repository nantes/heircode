//! LOCAL TEST ONLY (cfg(test)). Not compiled into the server binary, no database, no hosting.
//! Runs two prepared teams through the REAL authoritative `process_action` with the existing practice policy
//! driving BOTH sides (same decisions on each side). It measures combat effect of genes only.
//! It does not measure fun, human decisions or the player experience.
use super::*;
use crate::{genetics::CombatGenes,messages::GameMessage,trial_pit_tests::fixture};

type G=(i32,f64,f64,f64); // hp, speed, power, energy
const REBUILT:G=(100,10.,20.,30.);

fn set_genes(state:&mut crate::skills::GameState,player:&str,g:G){
 let ids:Vec<String>=state.teams.iter().find(|t|t.player_id==player).unwrap().entities.iter().map(|e|e.id.clone()).collect();
 for id in ids{
  state.combat_genes.insert(id.clone(),CombatGenes::new(g.0,g.1,g.2,g.3,g.0 as f64));
  for e in state.entities.iter_mut().filter(|e|e.id==id){e.hp=g.0}
  for t in state.teams.iter_mut(){for e in t.entities.iter_mut().filter(|e|e.id==id){e.hp=g.0}}
 }
 crate::genetics::init_ap(state);
}

/// Returns (winner, survivors of a, hp of survivors a, survivors of b, hp b, actions)
fn duel(a:G,b:G)->(String,usize,i32,usize,i32,usize){duel_with(a,b,false,false)}
/// swap_pos: team a takes b's starting cells and vice versa. b_first: pit-b's first unit takes the first turn.
fn duel_with(a:G,b:G,swap_pos:bool,b_first:bool)->(String,usize,i32,usize,i32,usize){duel_full(a,b,swap_pos,b_first,false)}
/// hosted_layout: team b starts as in the hosted path, offsets toward the centre ((9,7),(8,7),(9,6)).
fn duel_full(a:G,b:G,swap_pos:bool,b_first:bool,hosted_layout:bool)->(String,usize,i32,usize,i32,usize){
 let app=fixture();let mut rx=app.tx.subscribe();
 let sid=app.matches.lock().unwrap().keys().next().unwrap().clone();
 {let mut m=app.matches.lock().unwrap();let st=&mut m.get_mut(&sid).unwrap().state;set_genes(st,"pit-a",a);set_genes(st,"pit-b",b);
  if swap_pos{for i in 0..3{let(ia,ib)=(format!("pit-a_unit{}",i+1),format!("pit-b_unit{}",i+1));let pa=st.entities.iter().find(|e|e.id==ia).map(|e|(e.x,e.y)).unwrap();let pb=st.entities.iter().find(|e|e.id==ib).map(|e|(e.x,e.y)).unwrap();for e in st.entities.iter_mut(){if e.id==ia{e.x=pb.0;e.y=pb.1}if e.id==ib{e.x=pa.0;e.y=pa.1}}for t in st.teams.iter_mut(){for e in t.entities.iter_mut(){if e.id==ia{e.x=pb.0;e.y=pb.1}if e.id==ib{e.x=pa.0;e.y=pa.1}}}}}
  if hosted_layout{for(id,x,y)in[("pit-b_unit1",9,7),("pit-b_unit2",8,7),("pit-b_unit3",9,6)]{for e in st.entities.iter_mut().filter(|e|e.id==id){e.x=x;e.y=y}for t in st.teams.iter_mut(){for e in t.entities.iter_mut().filter(|e|e.id==id){e.x=x;e.y=y}}}}
  if b_first{st.current_turn="pit-b_unit1".into();}
  println!("SETUP | positions {:?} | first turn {} | team order {:?}",st.entities.iter().map(|e|(e.id.clone(),e.x,e.y,e.ap)).collect::<Vec<_>>(),st.current_turn,st.teams.iter().map(|t|t.player_id.clone()).collect::<Vec<_>>());}
 let mut last=app.matches.lock().unwrap()[&sid].state.clone();let mut n=0;
 while n<4000{
  let (player,entity,action)={let m=app.matches.lock().unwrap();let Some(g)=m.get(&sid) else{break};let st=&g.state;
   let cur=st.current_turn.clone();let player=st.teams.iter().find(|t|t.entities.iter().any(|e|e.id==cur)).unwrap().player_id.clone();
   let (e,a)=trial_practice::choose(st,&player).unwrap_or((cur,ActionType::EndTurn));last=st.clone();(player,e,a)};
  app.process_action(Envelope{sender_id:player,message:GameMessage::Action(crate::messages::Action{entity_id:entity,action_type:action})},&sid);n+=1;
  if app.matches.lock().unwrap().get(&sid).is_none(){break}
 }
 let mut winner="none (cap reached or draw)".to_string();while let Ok(r)=rx.try_recv(){if let GameMessage::GameOver{winner_id,..}=r.message{winner=winner_id}}
 let alive=|p:&str|{let t=last.teams.iter().find(|t|t.player_id==p).unwrap();let hps:Vec<i32>=t.entities.iter().filter_map(|u|last.entities.iter().find(|e|e.id==u.id)).filter(|e|e.hp>0).map(|e|e.hp).collect();(hps.len(),hps.iter().sum::<i32>())};
 let(na,ha)=alive("pit-a");let(nb,hb)=alive("pit-b");(winner,na,ha,nb,hb,n)
}

#[test]fn duel_report(){
 let cases:Vec<(&str,G)>=vec![
  ("rebuilt copy (control)",REBUILT),
  ("rebuilt with Forma 2 (hp 110)",(110,10.,20.,30.)),
  ("one generation, best case (+5 each)",(105,15.,25.,35.)),
  ("power only 40",(100,10.,40.,30.)),
  ("speed only 28",(100,28.,20.,30.)),
  ("hp only 120",(120,10.,20.,30.)),
  ("energy 15 (3 AP)",(100,10.,20.,15.)),
  ("four generations best case (120,28+,40,30+)",(120,30.,40.,35.)),
 ];
 for (name,g) in cases{
  for (label,x,y) in [("candidate moves first",g,REBUILT),("candidate moves second",REBUILT,g)]{
   let r=duel(x,y);
   println!("DUEL | {name} | {label} | winner={} | a_alive={} a_hp={} b_alive={} b_hp={} | actions={}",r.0,r.1,r.2,r.3,r.4,r.5);
  }
 }
}

#[test]fn seat_bias_probe(){
 for (swap,bf) in [(false,false),(true,false),(false,true),(true,true)]{
  let r=duel_with(REBUILT,REBUILT,swap,bf);
  println!("SEAT | equal genes | swap_positions={swap} | pit-b_first={bf} | winner={} | pre-final a_alive={} a_hp={} b_alive={} b_hp={} | actions={}",r.0,r.1,r.2,r.3,r.4,r.5);
 }
}

#[test]fn seat_bias_hosted_layout(){
 for (swap,bf) in [(false,false),(false,true)]{
  let r=duel_full(REBUILT,REBUILT,swap,bf,true);
  println!("SEATH | equal genes | hosted-style symmetric layout | pit-b_first={bf} | winner={} | pre-final a_alive={} a_hp={} b_alive={} b_hp={} | actions={}",r.0,r.1,r.2,r.3,r.4,r.5);
 }
}

#[test]fn duel_report_symmetric(){
 let cases:Vec<(&str,G)>=vec![
  ("rebuilt copy (control)",REBUILT),
  ("rebuilt with Forma 2 (hp 110)",(110,10.,20.,30.)),
  ("one generation, best case (+5 each)",(105,15.,25.,35.)),
  ("power only 40",(100,10.,40.,30.)),
  ("speed only 28",(100,28.,20.,30.)),
  ("hp only 120",(120,10.,20.,30.)),
  ("energy 15 (3 AP)",(100,10.,20.,15.)),
  ("four generations best case (120,30,40,35)",(120,30.,40.,35.)),
 ];
 for (name,g) in cases{
  // candidate is always team A (first mover) in the first row, always team B (second mover) in the second row; layout symmetric
  let first=duel_full(g,REBUILT,false,false,true);
  let second=duel_full(REBUILT,g,false,false,true);
  let cw=|w:&str,cand:&str|if w==cand{"CANDIDATE wins"}else{"control wins"};
  println!("SYM | {name} | candidate first: {} (cand alive={} hp={}, ctrl alive={} hp={}) | candidate second: {} (cand alive={} hp={}, ctrl alive={} hp={})",cw(&first.0,"pit-a"),first.1,first.2,first.3,first.4,cw(&second.0,"pit-b"),second.3,second.4,second.1,second.2);
 }
}

/// Second policy: bot.rs decide_action (has its own randomness by tier). Equal genes, symmetric layout.
fn duel_bot(tier:crate::bot::BotTier,b_first:bool)->(String,usize,usize){
 let app=fixture();let mut rx=app.tx.subscribe();
 let sid=app.matches.lock().unwrap().keys().next().unwrap().clone();
 {let mut m=app.matches.lock().unwrap();let st=&mut m.get_mut(&sid).unwrap().state;set_genes(st,"pit-a",REBUILT);set_genes(st,"pit-b",REBUILT);
  for(id,x,y)in[("pit-b_unit1",9,7),("pit-b_unit2",8,7),("pit-b_unit3",9,6)]{for e in st.entities.iter_mut().filter(|e|e.id==id){e.x=x;e.y=y}for t in st.teams.iter_mut(){for e in t.entities.iter_mut().filter(|e|e.id==id){e.x=x;e.y=y}}}
  if b_first{st.current_turn="pit-b_unit1".into();}}
 let mut n=0;let mut rejected=0;
 while n<3000{
  let (player,entity,action,tick)={let m=app.matches.lock().unwrap();let Some(g)=m.get(&sid) else{break};let st=&g.state;
   let cur=st.current_turn.clone();let player=st.teams.iter().find(|t|t.entities.iter().any(|e|e.id==cur)).unwrap().player_id.clone();
   let act=crate::bot::decide_action(&crate::bot::BotContext{state:st.clone(),bot_entity_id:cur.clone(),tier:tier.clone()}).unwrap_or(ActionType::EndTurn);(player,cur,act,st.tick)};
  app.process_action(Envelope{sender_id:player.clone(),message:GameMessage::Action(crate::messages::Action{entity_id:entity.clone(),action_type:action})},&sid);n+=1;
  let stuck={let m=app.matches.lock().unwrap();m.get(&sid).map(|g|g.state.tick==tick).unwrap_or(false)};
  if stuck{rejected+=1;app.process_action(Envelope{sender_id:player,message:GameMessage::Action(crate::messages::Action{entity_id:entity,action_type:ActionType::EndTurn})},&sid);}
  if app.matches.lock().unwrap().get(&sid).is_none(){break}
 }
 let mut winner="none".to_string();while let Ok(r)=rx.try_recv(){match r.message{GameMessage::GameOver{winner_id,..}=>winner=winner_id,GameMessage::MatchDraw{..}=>winner="draw".into(),_=>{}}}
 (winner,n,rejected)
}
#[test]fn second_policy_mirror(){
 for b_first in [false,true]{
  let (mut a,mut b,mut other,mut rej)=(0,0,0,0);
  for _ in 0..30{let(w,_,r)=duel_bot(crate::bot::BotTier::Tier4,b_first);rej+=r;match w.as_str(){"pit-a"=>a+=1,"pit-b"=>b+=1,_=>other+=1}}
  println!("POLICY2 | bot.rs decide_action Tier4 | equal genes | symmetric layout | pit-b_first={b_first} | 30 runs: pit-a wins={a} pit-b wins={b} other={other} | actions auto-ended after rejection={rej}");
 }
}

#[test]fn second_policy_rejection_reasons(){
 let app=fixture();let mut rx=app.tx.subscribe();let sid=app.matches.lock().unwrap().keys().next().unwrap().clone();
 let mut hist:std::collections::BTreeMap<String,usize>=Default::default();let mut kinds:std::collections::BTreeMap<String,usize>=Default::default();
 for _ in 0..200{
  let (player,entity,action)={let m=app.matches.lock().unwrap();let Some(g)=m.get(&sid) else{break};let st=&g.state;let cur=st.current_turn.clone();
   let player=st.teams.iter().find(|t|t.entities.iter().any(|e|e.id==cur)).unwrap().player_id.clone();
   let act=crate::bot::decide_action(&crate::bot::BotContext{state:st.clone(),bot_entity_id:cur.clone(),tier:crate::bot::BotTier::Tier4}).unwrap_or(ActionType::EndTurn);(player,cur,act)};
  *kinds.entry(format!("{:?}",action).split(|c|c==' '||c=='{').next().unwrap().to_string()).or_default()+=1;
  app.process_action(Envelope{sender_id:player.clone(),message:GameMessage::Action(crate::messages::Action{entity_id:entity.clone(),action_type:ActionType::EndTurn})},&sid);
  while let Ok(r)=rx.try_recv(){if let GameMessage::ActionRejected{code,..}=r.message{*hist.entry(code).or_default()+=1}}
 }
 println!("REJ | proposed kinds {:?} | (this probe sends EndTurn after each proposal to keep state moving; rejections of EndTurn) {:?}",kinds,hist);
 // now send the bot's own proposals without EndTurn substitution, first 60 proposals, same state progression via EndTurn only when rejected
 let app=fixture();let mut rx=app.tx.subscribe();let sid=app.matches.lock().unwrap().keys().next().unwrap().clone();let mut hist:std::collections::BTreeMap<String,usize>=Default::default();let mut ok=0;
 for _ in 0..60{
  let (player,entity,action,tick)={let m=app.matches.lock().unwrap();let st=&m[&sid].state;let cur=st.current_turn.clone();let player=st.teams.iter().find(|t|t.entities.iter().any(|e|e.id==cur)).unwrap().player_id.clone();
   let act=crate::bot::decide_action(&crate::bot::BotContext{state:st.clone(),bot_entity_id:cur.clone(),tier:crate::bot::BotTier::Tier4}).unwrap_or(ActionType::EndTurn);(player,cur,act,st.tick)};
  app.process_action(Envelope{sender_id:player.clone(),message:GameMessage::Action(crate::messages::Action{entity_id:entity.clone(),action_type:action.clone()})},&sid);
  let moved={app.matches.lock().unwrap()[&sid].state.tick!=tick};if moved{ok+=1}
  while let Ok(r)=rx.try_recv(){if let GameMessage::ActionRejected{code,..}=r.message{*hist.entry(format!("{code} <- {:?}",action).chars().take(60).collect()).or_default()+=1}}
  if !moved{app.process_action(Envelope{sender_id:player,message:GameMessage::Action(crate::messages::Action{entity_id:entity,action_type:ActionType::EndTurn})},&sid);}
 }
 println!("REJ2 | bot proposals accepted={ok}/60 | reasons {:?}",hist);
}

/// Policy C (own, test-only): attack an adjacent enemy if AP>=2; otherwise with probability `p_move` step one cell toward the nearest enemy; otherwise end turn. Randomised.
fn policy_c(st:&crate::skills::GameState,p_move:f64)->(String,ActionType){
 use rand::Rng;let cur=st.current_turn.clone();let me=st.entities.iter().find(|e|e.id==cur).unwrap();
 let mine:Vec<String>=st.teams.iter().find(|t|t.entities.iter().any(|e|e.id==cur)).unwrap().entities.iter().map(|e|e.id.clone()).collect();
 let enemies:Vec<&crate::skills::EntityState>=st.entities.iter().filter(|e|e.hp>0&&!mine.contains(&e.id)).collect();
 if me.hp<=0||me.ap<=0||enemies.is_empty(){return(cur,ActionType::EndTurn)}
 let d=|x:i32,y:i32,e:&crate::skills::EntityState|(e.x-x).abs()+(e.y-y).abs();
 if me.ap>=2{if let Some(t)=enemies.iter().filter(|e|d(me.x,me.y,e)==1).min_by_key(|e|e.hp){return(cur,ActionType::Attack{target_id:t.id.clone()})}}
 let mut rng=rand::thread_rng();
 if rng.gen_bool(p_move){let t=enemies.iter().min_by_key(|e|d(me.x,me.y,e)).unwrap();
  let mut cands=vec![(me.x+1,me.y),(me.x-1,me.y),(me.x,me.y+1),(me.x,me.y-1)];cands.retain(|&(x,y)|(0..12).contains(&x)&&(0..10).contains(&y)&&!st.entities.iter().any(|e|e.hp>0&&e.x==x&&e.y==y)&&d(x,y,t)<d(me.x,me.y,t));
  if !cands.is_empty(){let (x,y)=cands[rng.gen_range(0..cands.len())];return(cur,ActionType::Move{x,y})}}
 (cur,ActionType::EndTurn)
}
fn duel_c(b_first:bool,p_move:f64)->(String,usize){duel_cg(REBUILT,REBUILT,b_first,p_move)}
fn duel_cg(ga:G,gb:G,b_first:bool,p_move:f64)->(String,usize){
 let app=fixture();let mut rx=app.tx.subscribe();let sid=app.matches.lock().unwrap().keys().next().unwrap().clone();
 {let mut m=app.matches.lock().unwrap();let st=&mut m.get_mut(&sid).unwrap().state;set_genes(st,"pit-a",ga);set_genes(st,"pit-b",gb);
  for(id,x,y)in[("pit-b_unit1",9,7),("pit-b_unit2",8,7),("pit-b_unit3",9,6)]{for e in st.entities.iter_mut().filter(|e|e.id==id){e.x=x;e.y=y}for t in st.teams.iter_mut(){for e in t.entities.iter_mut().filter(|e|e.id==id){e.x=x;e.y=y}}}
  if b_first{st.current_turn="pit-b_unit1".into();}}
 let mut n=0;while n<3000{
  let (player,entity,action)={let m=app.matches.lock().unwrap();let Some(g)=m.get(&sid) else{break};let st=&g.state;let (e,a)=policy_c(st,p_move);let player=st.teams.iter().find(|t|t.entities.iter().any(|x|x.id==e)).unwrap().player_id.clone();(player,e,a)};
  app.process_action(Envelope{sender_id:player,message:GameMessage::Action(crate::messages::Action{entity_id:entity,action_type:action})},&sid);n+=1;
  if app.matches.lock().unwrap().get(&sid).is_none(){break}}
 let mut w="none".to_string();while let Ok(r)=rx.try_recv(){match r.message{GameMessage::GameOver{winner_id,..}=>w=winner_id,GameMessage::MatchDraw{..}=>w="draw".into(),_=>{}}}(w,n)
}
#[test]fn policy_c_mirror(){
 for p in [0.5,0.9]{for b_first in [false,true]{
  let(mut a,mut b,mut o,mut cap)=(0,0,0,0);for _ in 0..200{let(w,n)=duel_c(b_first,p);if n>=3000{cap+=1}match w.as_str(){"pit-a"=>a+=1,"pit-b"=>b+=1,_=>o+=1}}
  println!("POLICYC | own random policy p_move={p} | equal genes | symmetric layout | pit-b_first={b_first} | 200 runs: pit-a wins={a} pit-b wins={b} other={o} cap_reached={cap}");
 }}
}

#[test]fn policy_c_genes(){
 let cases:Vec<(&str,G)>=vec![("rebuilt copy (control)",REBUILT),("rebuilt with Forma 2 (hp 110)",(110,10.,20.,30.)),("one generation best case (+5 each)",(105,15.,25.,35.)),("power only 40",(100,10.,40.,30.)),("speed only 28",(100,28.,20.,30.)),("hp only 120",(120,10.,20.,30.)),("energy 15 (3 AP)",(100,10.,20.,15.)),("four generations best case (120,30,40,35)",(120,30.,40.,35.))];
 for (name,g) in cases{
  let mut wins=0;let mut tot=0;
  for cand_is_a in [true,false]{for _ in 0..200{let(w,_)=if cand_is_a{duel_cg(g,REBUILT,false,0.9)}else{duel_cg(REBUILT,g,false,0.9)};tot+=1;if (cand_is_a&&w=="pit-a")||(!cand_is_a&&w=="pit-b"){wins+=1}}}
  println!("GENES | random policy p_move=0.9 | symmetric layout | team A moves first | {name} | candidate won {wins}/{tot} (400 runs, half as A, half as B; draws count as not won)");
 }
}

// ---------------------------------------------------------------------------------------------
// LOCAL HOT-SEAT DUEL (cfg(test), #[ignore]): one person chooses the actions of BOTH teams, one command per line,
// through the REAL authoritative `process_action`. No database, no hosting, no accounts, nothing persisted.
// Run:  DUEL_FIRST=a|b DUEL_SYM=1 cargo test --offline --features portable-lab hotseat_duel -- --ignored --nocapture < moves.txt
// Commands: m X Y | a ID | q ID | e ID | t X Y | end | quit      (X,Y are 1-based as in the client; ID is a unit id like pit-a_unit1)
// It tests combat decisions with current rules. It does not test fun, a real opponent, queues or the club economy.
fn board(st:&crate::skills::GameState){
 let mut g=vec![vec!['.';12];10];
 for e in st.entities.iter().filter(|e|e.hp>0){let c=if e.id.starts_with("pit-a"){'A'}else{'B'};let n=e.id.chars().last().unwrap();let _=c;if (e.y as usize)<10&&(e.x as usize)<12{g[e.y as usize][e.x as usize]=n}}
 println!("    {}",(1..=12).map(|x|format!("{:>2}",x)).collect::<Vec<_>>().join(" "));
 for (y,row) in g.iter().enumerate(){println!("{:>3} {}",y+1,row.iter().map(|c|format!(" {}",c)).collect::<Vec<_>>().join(" "))}
 for t in &st.teams{println!("  equipo {}: {}",t.player_id,t.entities.iter().filter_map(|u|st.entities.iter().find(|e|e.id==u.id)).map(|e|format!("{} ({},{}) hp{} ap{}{}",e.id,e.x+1,e.y+1,e.hp,e.ap,if e.hp<=0{" CAIDO"}else{""})).collect::<Vec<_>>().join(" | "))}
 let cur=&st.current_turn;let who=st.teams.iter().find(|t|t.entities.iter().any(|e|&e.id==cur)).map(|t|t.player_id.as_str()).unwrap_or("?");
 println!("  TURNO: {} (equipo {})  tick {}",cur,who,st.tick);
}
#[test]#[ignore="interactive local hot-seat; reads commands from stdin"]
fn hotseat_duel(){
 use std::io::BufRead;
 let app=fixture();let mut rx=app.tx.subscribe();
 let sid=app.matches.lock().unwrap().keys().next().unwrap().clone();
 {let mut m=app.matches.lock().unwrap();let st=&mut m.get_mut(&sid).unwrap().state;
  if std::env::var("DUEL_SYM").as_deref()==Ok("1"){for(id,x,y)in[("pit-b_unit1",9,7),("pit-b_unit2",8,7),("pit-b_unit3",9,6)]{for e in st.entities.iter_mut().filter(|e|e.id==id){e.x=x;e.y=y}for t in st.teams.iter_mut(){for e in t.entities.iter_mut().filter(|e|e.id==id){e.x=x;e.y=y}}}}
  if std::env::var("DUEL_FIRST").as_deref()==Ok("b"){st.current_turn="pit-b_unit1".into();}
  println!("DUEL LOCAL: dos equipos preparados, reglas actuales, vos elegís por ambos. Sin cuentas ni persistencia. Muerte permanente = en el club; aquí solo se muestra quién cae.");}
 {let m=app.matches.lock().unwrap();board(&m[&sid].state)}
 for line in std::io::stdin().lock().lines(){
  let line=line.unwrap();let w:Vec<&str>=line.split_whitespace().collect();if w.is_empty(){continue}
  let (kind,arg):(&str,Vec<&str>)=(w[0],w[1..].to_vec());
  let (cur,player,before)={let m=app.matches.lock().unwrap();let Some(g)=m.get(&sid) else{println!("FIN");break};let st=&g.state;let cur=st.current_turn.clone();let p=st.teams.iter().find(|t|t.entities.iter().any(|e|e.id==cur)).unwrap().player_id.clone();(cur,p,serde_json::to_value(st).unwrap())};
  let n=|i:usize|arg.get(i).and_then(|s|s.parse::<i32>().ok());
  let act=match kind{
   "m" if n(0).is_some()&&n(1).is_some()=>ActionType::Move{x:n(0).unwrap()-1,y:n(1).unwrap()-1},
   "t" if n(0).is_some()&&n(1).is_some()=>ActionType::AttackTerrain{x:n(0).unwrap()-1,y:n(1).unwrap()-1},
   "a" if arg.len()==1=>ActionType::Attack{target_id:arg[0].into()},
   "q" if arg.len()==1=>ActionType::SkillQ{target_id:arg[0].into()},
   "e" if arg.len()==1=>ActionType::SkillE{target_id:arg[0].into()},
   "end"=>ActionType::EndTurn,
   "quit"=>{println!("Abandonado.");break}
   _=>{println!("comando no entendido: {line}");continue}};
  println!("> {} ({}) {}",cur,player,line);
  app.process_action(Envelope{sender_id:player,message:GameMessage::Action(crate::messages::Action{entity_id:cur,action_type:act})},&sid);
  let mut over=None;while let Ok(r)=rx.try_recv(){match r.message{GameMessage::ActionRejected{code,..}=>println!("  RECHAZADA por el servidor: {code}"),GameMessage::GameOver{winner_id,..}=>over=Some(format!("GANA {winner_id}")),GameMessage::MatchDraw{..}=>over=Some("EMPATE".into()),_=>{}}}
  let m=app.matches.lock().unwrap();
  if let Some(g)=m.get(&sid){if serde_json::to_value(&g.state).unwrap()==before{println!("  (sin cambios en el estado)")}board(&g.state)}
  if let Some(o)=over{if let Some(g)=m.get(&sid){board(&g.state)}println!("RESULTADO: {o}");break}
  if m.get(&sid).is_none(){println!("RESULTADO: {}",over.unwrap_or("partida cerrada".into()));break}
 }
}

/// LOCAL MEASUREMENT PACKAGE (ignored by default). Gene grid, real `process_action`, practice policy on both sides.
/// Env: GRID_OUT (csv path), GRID_LEVELS (default "0,1,2"), GRID_PAIRS (1 = also two-gene changes), GRID_REPS (default 1).
/// Each cell is played in 4 variants (swap positions x second side moves first) to remove seat bias.
/// Measures combat effect of genes with automatic policy only. Not market value, not balance against humans.
#[test]#[ignore="measurement package: run explicitly"]
fn grid_batch1(){
 use std::io::Write;
 let out=std::env::var("GRID_OUT").unwrap_or_else(|_|"/tmp/grid_batch1.csv".into());
 let levels:Vec<usize>=std::env::var("GRID_LEVELS").unwrap_or_else(|_|"0,1,2".into()).split(',').map(|s|s.parse().unwrap()).collect();
 let pairs=std::env::var("GRID_PAIRS").as_deref()==Ok("1");
 let reps:usize=std::env::var("GRID_REPS").ok().map(|s|s.parse().unwrap()).unwrap_or(1);
 // levels per gene (index 0 = base): hp, speed, power, energy
 let table:[[f64;5];4]=[[100.,110.,120.,135.,150.],[10.,14.,18.,24.,30.],[20.,25.,30.,36.,40.],[30.,33.,36.,40.,45.]];
 let mut cands:Vec<(String,G)>=Vec::new();
 for &l0 in &levels{for &l1 in &levels{for &l2 in &levels{for &l3 in &levels{
  let nz=[l0,l1,l2,l3].iter().filter(|&&l|l>0).count();
  if nz>if pairs{2}else{1}{continue}
  cands.push((format!("{l0}{l1}{l2}{l3}"),(table[0][l0] as i32,table[1][l1],table[2][l2],table[3][l3])));
 }}}}
 let mut f=std::fs::File::create(&out).unwrap();
 writeln!(f,"cell,rep,swap_pos,b_first,a_hp,a_speed,a_power,a_energy,b_hp,b_speed,b_power,b_energy,winner,a_alive,a_hp_left,b_alive,b_hp_left,actions").unwrap();
 let mut n=0;
 for (name,g) in &cands{for rep in 0..reps{for swap in [false,true]{for bf in [false,true]{
  let r=duel_with(*g,REBUILT,swap,bf);
  writeln!(f,"{name},{rep},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}",swap as u8,bf as u8,g.0,g.1,g.2,g.3,REBUILT.0,REBUILT.1,REBUILT.2,REBUILT.3,r.0,r.1,r.2,r.3,r.4,r.5).unwrap();n+=1;
 }}}}
 println!("GRID wrote {n} duels from {} cells to {out}",cands.len());
}
