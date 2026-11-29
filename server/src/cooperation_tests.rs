//! Internal counterfactual regression fixtures, not player-facing build recipes.
//! Compare action order with identical rules, positions, stats and skill bindings.
use super::*;
use crate::messages::Action;
fn fixture(order:[u8;3],skills:[SkillType;3],positions:[(i32,i32);6])->AppState{crate::genetics::SYN_OFF.with(|f|f.set(!(crate::genetics::SYN_WANT.with(|w|w.get())||std::env::var("MEOW_COOP_BONUSES").is_ok())));
 let(tx,_)=broadcast::channel(100);let(mut own,mut entities)=create_player_team("own",2,2);let(enemy,others)=create_player_team("enemy",9,7);entities.extend(others);
 let mut equipment=HashMap::new();for(e,skill)in own.entities.iter().zip(skills){equipment.insert(e.id.clone(),skill);}for e in &enemy.entities{equipment.insert(e.id.clone(),skill_for_key(e.shape,false));}
 apply_trial_order(&mut own,&mut entities,order);
 // Positions are keyed to stable IDs, not the chosen activation slot.
 for e in &mut entities{let number=e.id.chars().last().unwrap().to_digit(10).unwrap()as usize-1;let i=number+if e.id.starts_with("enemy"){3}else{0};(e.x,e.y)=positions[i];}
 let mut teams=vec![own,enemy];for team in &mut teams{for e in &mut team.entities{*e=entities.iter().find(|x|x.id==e.id).unwrap().clone();}}
 let state=GameState{skill_log:Default::default(),rules_version:Default::default(),combat_genes:Default::default(),tick:0,current_turn:teams[0].entities[0].id.clone(),current_team_id:teams[0].id.clone(),entities,teams,equipped_skills:equipment,trial_pits:vec![],trial_walls:vec![],trial_debris:vec![]};
 let sid="cooperation".to_string();let mut matches=HashMap::new();matches.insert(sid,Match{practice_player:None,state,players:vec!["own".into(),"enemy".into()]});
 AppState{connections:Mutex::new(HashMap::new()),tx,matches:Mutex::new(matches),bot_matches:Mutex::new(HashMap::new()),matchmaker:Mutex::new(Matchmaker{enrolling:Default::default(),queue:VecDeque::new(),orders:HashMap::new(),loadouts:HashMap::new(),saved_choices:HashMap::new()}),#[cfg(any(feature="portable-lab",feature="durable-matches"))]checkpoint:crate::match_checkpoint::CheckpointStore::memory_fixture(),pool:None}
}
fn action(app:&AppState,unit:&str,kind:ActionType){app.process_action(Envelope{sender_id:"own".into(),message:GameMessage::Action(Action{entity_id:unit.into(),action_type:kind})},"cooperation")}
fn snapshot(app:&AppState)->GameState{app.matches.lock().unwrap()["cooperation"].state.clone()}
fn unit<'a>(s:&'a GameState,id:&str)->&'a EntityState{s.entities.iter().find(|e|e.id==id).unwrap()}
fn consistent(s:&GameState){let mut occupied=std::collections::HashSet::new();for e in &s.entities{assert!((0..12).contains(&e.x)&&(0..10).contains(&e.y));if e.hp>0{assert!(occupied.insert((e.x,e.y)));}let nested=s.teams.iter().flat_map(|t|&t.entities).find(|u|u.id==e.id).unwrap();assert_eq!(serde_json::to_value(e).unwrap(),serde_json::to_value(nested).unwrap());}}
#[test]fn changed_order_changes_followup_reach_without_damage_bonus(){
 let positions=[(4,4),(2,6),(3,3),(6,3),(10,7),(9,8)];let skills=[SkillType::FiloEstocada,SkillType::PlacaFortaleza,SkillType::OrbeSingularidad];
 let forward=fixture([2,0,1],skills,positions);
 action(&forward,"own_unit3",ActionType::SkillQ{target_id:"enemy_unit1".into()});let pulled=snapshot(&forward);assert_eq!((unit(&pulled,"enemy_unit1").x,unit(&pulled,"enemy_unit1").hp),(4,60));
 action(&forward,"own_unit3",ActionType::EndTurn);assert_eq!(snapshot(&forward).current_turn,"own_unit1");
 action(&forward,"own_unit1",ActionType::SkillQ{target_id:"enemy_unit1".into()});let finished=snapshot(&forward);assert_eq!(unit(&finished,"enemy_unit1").hp,25);consistent(&finished);
 let reversed=fixture([0,2,1],skills,positions);let before=snapshot(&reversed);
 action(&reversed,"own_unit1",ActionType::SkillQ{target_id:"enemy_unit1".into()});assert_eq!(serde_json::to_value(before).unwrap(),serde_json::to_value(snapshot(&reversed)).unwrap());
 action(&reversed,"own_unit1",ActionType::EndTurn);action(&reversed,"own_unit3",ActionType::SkillQ{target_id:"enemy_unit1".into()});action(&reversed,"own_unit3",ActionType::EndTurn);
 assert_eq!(snapshot(&reversed).current_turn,"own_unit2");let before=snapshot(&reversed);action(&reversed,"own_unit1",ActionType::SkillQ{target_id:"enemy_unit1".into()});assert_eq!(serde_json::to_value(before).unwrap(),serde_json::to_value(snapshot(&reversed)).unwrap());assert_eq!(unit(&snapshot(&reversed),"enemy_unit1").hp,60);consistent(&snapshot(&reversed));
}
#[test]fn ally_area_damage_uses_prior_defense_without_protecting_enemy(){
 let positions=[(5,5),(5,6),(2,2),(6,5),(10,7),(9,8)];let skills=[SkillType::FiloTorbellino,SkillType::PlacaFortaleza,SkillType::OrbeTeleport];
 for defend in [false,true]{let app=fixture([1,0,2],skills,positions);if defend{action(&app,"own_unit2",ActionType::SkillQ{target_id:"own_unit2".into()});}action(&app,"own_unit2",ActionType::EndTurn);action(&app,"own_unit1",ActionType::SkillE{target_id:"own_unit1".into()});let s=snapshot(&app);assert_eq!(unit(&s,"own_unit2").hp,if defend{88}else{75});assert_eq!(unit(&s,"enemy_unit1").hp,75);assert_eq!(unit(&s,"own_unit1").ap,1);consistent(&s);}
}
#[test]fn swap_enables_followup_but_leaves_caster_at_enemy_position(){
 let positions=[(4,4),(2,6),(3,3),(6,3),(7,3),(9,8)];let app=fixture([2,0,1],[SkillType::FiloEstocada,SkillType::PlacaPulso,SkillType::OrbeTeleport],positions);
 action(&app,"own_unit3",ActionType::SkillE{target_id:"enemy_unit1".into()});let s=snapshot(&app);assert_eq!((unit(&s,"own_unit3").x,unit(&s,"own_unit3").y),(6,3));assert_eq!(unit(&s,"own_unit3").hp,100);assert_eq!(unit(&s,"enemy_unit1").hp,100);
 action(&app,"own_unit3",ActionType::EndTurn);action(&app,"own_unit1",ActionType::Move{x:4,y:3});action(&app,"own_unit1",ActionType::SkillQ{target_id:"enemy_unit1".into()});let s=snapshot(&app);assert_eq!(unit(&s,"enemy_unit1").hp,65);assert_eq!((unit(&s,"own_unit3").x-unit(&s,"enemy_unit2").x).abs()+(unit(&s,"own_unit3").y-unit(&s,"enemy_unit2").y).abs(),1);consistent(&s);
}
#[test]fn equipment_order_terrain_and_mirror_matrix_preserves_combat_contract(){
 let orders=[[0,1,2],[0,2,1],[1,0,2],[1,2,0],[2,0,1],[2,1,0]];let mut completed=0;let mut bounded=0;
 for variant in 0..4{for mask in 0..216{for order in orders{
  let options=[SkillType::FiloEstocada,SkillType::FiloTorbellino,SkillType::PlacaFortaleza,SkillType::PlacaPulso,SkillType::OrbeSingularidad,SkillType::OrbeTeleport];
  let skills=[options[mask%6],options[(mask/6)%6],options[mask/36]];
  let(tx,mut rx)=broadcast::channel(100);let app=AppState{connections:Mutex::new(HashMap::new()),tx,matches:Mutex::new(HashMap::new()),bot_matches:Mutex::new(HashMap::new()),matchmaker:Mutex::new(Matchmaker{enrolling:Default::default(),queue:VecDeque::new(),orders:HashMap::new(),loadouts:HashMap::new(),saved_choices:HashMap::new()}),#[cfg(any(feature="portable-lab",feature="durable-matches"))]checkpoint:crate::match_checkpoint::CheckpointStore::memory_fixture(),pool:None};app.start_practice("own",skills,Some(order));
  let sid=app.matches.lock().unwrap().keys().next().unwrap().clone();
  {let mut games=app.matches.lock().unwrap();let state=&mut games.get_mut(&sid).unwrap().state;
   if variant&1!=0{state.trial_pits=vec![(1,2),(6,4),(6,5),(10,6)];state.trial_walls=vec![(2,1),(5,4),(6,6),(8,8)].into_iter().map(|(x,y)|trial_terrain::TrialWall{x,y,hp:30}).collect();}
   if variant&2!=0{for e in &mut state.entities{e.x=11-e.x;}for(x,_)in &mut state.trial_pits{*x=11-*x;}for wall in &mut state.trial_walls{wall.x=11-wall.x;}}
   for team in &mut state.teams{for e in &mut team.entities{*e=state.entities.iter().find(|x|x.id==e.id).unwrap().clone();}}
  }
  let mut ended=false;
  for step in 0..600{
   let state={let matches=app.matches.lock().unwrap();let Some(game)=matches.get(&sid)else{ended=true;break};game.state.clone()};consistent(&state);
   for i in 0..3{assert_eq!(state.equipped_skills[&format!("own_unit{}",i+1)],skills[i]);}
   let owner=state.teams.iter().find(|t|t.entities.iter().any(|e|e.id==state.current_turn)).unwrap().player_id.clone();
   let(entity,kind)=trial_practice::choose(&state,&owner).expect("living turn owner must choose an action");
   app.process_action(Envelope{sender_id:owner.clone(),message:GameMessage::Action(Action{entity_id:entity.clone(),action_type:kind})},&sid);
   let stalled=app.matches.lock().unwrap().get(&sid).is_some_and(|g|g.state.tick==state.tick);if stalled{app.process_action(Envelope{sender_id:owner,message:GameMessage::Action(Action{entity_id:entity,action_type:ActionType::EndTurn})},&sid);}
   if let Some(game)=app.matches.lock().unwrap().get(&sid){assert!(game.state.tick>state.tick,"mask={mask} order={order:?} step={step}");}
   while let Ok(event)=rx.try_recv(){match event.message{GameMessage::GameState(s)=>{consistent(&s);assert!(s.entities.iter().all(|e|e.hp>=0&&e.ap>=0&&e.ap<=4));},GameMessage::GameOver{score,..}|GameMessage::MatchDraw{score}=>{assert_eq!(score,0);ended=true;},_=>{}}}
   if ended{break;}
  }
  if ended{completed+=1}else{bounded+=1}
 }}}
 println!("5184 preparation/map variants: {completed} completed, {bounded} reached the600action regression cap. Not a balance test.");assert_eq!(completed+bounded,5184);
}

#[test]fn all_216_compositions_and_six_orders_keep_individual_skill_contract(){
 let options=[SkillType::FiloEstocada,SkillType::FiloTorbellino,SkillType::PlacaFortaleza,SkillType::PlacaPulso,SkillType::OrbeSingularidad,SkillType::OrbeTeleport];
 let orders=[[0,1,2],[0,2,1],[1,0,2],[1,2,0],[2,0,1],[2,1,0]];let mut count=0;
 for a in options{for b in options{for c in options{for order in orders{
  let skills=[a,b,c];let(tx,_)=broadcast::channel(16);let app=AppState{connections:Mutex::new(HashMap::new()),tx,matches:Mutex::new(HashMap::new()),bot_matches:Mutex::new(HashMap::new()),matchmaker:Mutex::new(Matchmaker{enrolling:Default::default(),queue:VecDeque::new(),orders:HashMap::new(),loadouts:HashMap::new(),saved_choices:HashMap::new()}),#[cfg(any(feature="portable-lab",feature="durable-matches"))]checkpoint:crate::match_checkpoint::CheckpointStore::memory_fixture(),pool:None};app.start_practice("own",skills,Some(order));
  let games=app.matches.lock().unwrap();let s=&games.values().next().unwrap().state;consistent(s);
  assert_eq!(s.current_turn,format!("own_unit{}",order[0]+1));
  for(i,skill)in skills.iter().enumerate(){let id=format!("own_unit{}",i+1);assert_eq!(s.equipped_skills[&id],*skill);assert_eq!(unit(s,&id).shape,trial_shape(*skill));assert_eq!((unit(s,&id).hp,unit(s,&id).ap),(100,4));}
  for(slot,id)in order.iter().enumerate(){assert_eq!(s.teams[0].entities[slot].id,format!("own_unit{}",id+1));}count+=1;
 }}}}assert_eq!(count,1296);
}
#[test]fn repeated_shape_battle_decisions_are_bound_to_identity_not_shape_or_slot(){
 let app=fixture([0,1,2],[SkillType::FiloEstocada,SkillType::PlacaFortaleza,SkillType::OrbeSingularidad],[(4,4),(5,4),(4,5),(6,4),(9,7),(10,7)]);
 {let mut games=app.matches.lock().unwrap();let state=&mut games.get_mut("cooperation").unwrap().state;
  let skills=[SkillType::OrbeTeleport,SkillType::OrbeSingularidad,SkillType::OrbeTeleport];configure_trial_shapes(&mut state.teams[0],&mut state.entities,skills);
  for(i,skill)in skills.iter().enumerate(){state.equipped_skills.insert(format!("own_unit{}",i+1),*skill);}
 }
 let s=snapshot(&app);assert_eq!(trial_practice::choose(&s,"own").unwrap().0,"own_unit1");assert!(trial_practice::choose(&s,"enemy").is_none());
 let before=snapshot(&app);action(&app,"own_unit2",ActionType::SkillQ{target_id:"enemy_unit1".into()});assert_eq!(serde_json::to_value(before).unwrap(),serde_json::to_value(snapshot(&app)).unwrap());
 action(&app,"own_unit1",ActionType::EndTurn);let s=snapshot(&app);let(id,choice)=trial_practice::choose(&s,"own").unwrap();assert_eq!(id,"own_unit2");assert!(matches!(choice,ActionType::SkillQ{..}));
 let before=snapshot(&app);app.process_action(Envelope{sender_id:"enemy".into(),message:GameMessage::Action(Action{entity_id:id,action_type:choice})},"cooperation");assert_eq!(serde_json::to_value(before).unwrap(),serde_json::to_value(snapshot(&app)).unwrap());consistent(&snapshot(&app));
}

#[test]fn ally_breaking_wall_changes_next_individuals_pull_without_extra_damage(){
 // Same individuals and actions. Only the first individual's terrain action differs.
 for clear in [false,true]{
  let app=fixture([1,2,0],[SkillType::FiloEstocada,SkillType::PlacaFortaleza,SkillType::OrbeSingularidad],[(1,1),(4,3),(2,4),(5,4),(10,7),(9,8)]);
  {let mut games=app.matches.lock().unwrap();games.get_mut("cooperation").unwrap().state.trial_walls=vec![trial_terrain::TrialWall{x:4,y:4,hp:30}];}
  if clear{for _ in 0..2{action(&app,"own_unit2",ActionType::AttackTerrain{x:4,y:4});}}
  else{action(&app,"own_unit2",ActionType::EndTurn);}
  assert_eq!(snapshot(&app).current_turn,"own_unit3");
  action(&app,"own_unit3",ActionType::SkillQ{target_id:"enemy_unit1".into()});let s=snapshot(&app);
  assert_eq!((unit(&s,"enemy_unit1").x,unit(&s,"enemy_unit1").hp),(if clear{3}else{5},60));
  assert_eq!(unit(&s,"own_unit3").ap,1);assert_eq!(unit(&s,"own_unit3").skill_cooldowns[&SkillType::OrbeSingularidad],4);
  assert_eq!(s.trial_walls[0].hp,if clear{0}else{30});assert_eq!(s.trial_debris.contains(&(4,4)),clear);consistent(&s);
 }
}

// Balance probes. These record vulnerabilities/limits, not desired balance rules.
#[test]fn balance_passing_is_bounded_without_free_victory(){
 let app=fixture([0,1,2],[SkillType::FiloEstocada,SkillType::PlacaFortaleza,SkillType::OrbeSingularidad],[(2,2),(3,2),(2,3),(9,7),(8,7),(9,6)]);let mut rx=app.tx.subscribe();let mut draw=false;let mut final_state=None;
 for _ in 0..600{let s=snapshot(&app);let owner=s.teams.iter().find(|t|t.entities.iter().any(|e|e.id==s.current_turn)).unwrap().player_id.clone();app.process_action(Envelope{sender_id:owner,message:GameMessage::Action(Action{entity_id:s.current_turn,action_type:ActionType::EndTurn})},"cooperation");while let Ok(e)=rx.try_recv(){match e.message{GameMessage::MatchDraw{..}=>draw=true,GameMessage::GameOver{..}=>panic!("passing granted victory"),GameMessage::GameState(s)=>final_state=Some(s),_=>{}}}}
 assert!(draw);assert!(app.matches.lock().unwrap().is_empty());assert_eq!(final_state.as_ref().unwrap().tick,600);assert!(final_state.unwrap().entities.iter().all(|e|e.hp==100));
}
#[test]fn balance_probe_defense_reduces_not_negates_current_basic_damage(){
 let app=fixture([1,0,2],[SkillType::FiloEstocada,SkillType::PlacaFortaleza,SkillType::OrbeSingularidad],[(4,4),(5,5),(2,2),(6,5),(10,7),(9,8)]);
 action(&app,"own_unit2",ActionType::SkillQ{target_id:"own_unit2".into()});
 let s=snapshot(&app);assert_eq!(skills::fortress_damage(unit(&s,"own_unit2"),20),10);assert_eq!(skills::fortress_damage(unit(&s,"own_unit2"),35),17);println!("BALANCE: current Fortaleza halves damage, not invulnerability (20->10,35->17).");
}
#[test]fn balance_probe_execute_threshold_uses_fixed_100_not_birth_hp(){
 for hp in [49,90]{let app=fixture([0,1,2],[SkillType::FiloEstocada,SkillType::PlacaFortaleza,SkillType::OrbeSingularidad],[(4,4),(2,2),(2,3),(5,4),(10,7),(9,8)]);{let mut games=app.matches.lock().unwrap();games.get_mut("cooperation").unwrap().state.entities.iter_mut().find(|u|u.id=="enemy_unit1").unwrap().hp=hp;}
 action(&app,"own_unit1",ActionType::SkillQ{target_id:"enemy_unit1".into()});let after=snapshot(&app);let remaining=after.entities.iter().find(|u|u.id=="enemy_unit1").unwrap().hp;println!("BALANCE: Estocada targetHP={hp}, damage={}",hp-remaining);assert_eq!(hp-remaining,if hp<50{42}else{35});}
}
#[test]fn balance_probe_mirrored_policy_matrix(){
 let mut first_wins=0;let mut second_wins=0;let mut bounded=0;let mut draws=0;
 let mut rates=[[0u32;3];8];
 for a in 0..8{for b in 0..8{for starter in 0..2{
 let opts=|mask:usize|[if mask&1==0{SkillType::FiloEstocada}else{SkillType::FiloTorbellino},if mask&2==0{SkillType::PlacaFortaleza}else{SkillType::PlacaPulso},if mask&4==0{SkillType::OrbeSingularidad}else{SkillType::OrbeTeleport}];
 let app=fixture([0,1,2],opts(a),[(2,2),(3,2),(2,3),(9,7),(8,7),(9,6)]);let mut rx=app.tx.subscribe();
 {let mut m=app.matches.lock().unwrap();let s=&mut m.get_mut("cooperation").unwrap().state;for(i,sk)in opts(b).iter().enumerate(){s.equipped_skills.insert(format!("enemy_unit{}",i+1),*sk);}if starter==1{s.current_turn="enemy_unit1".into();s.current_team_id=s.teams[1].id.clone();}}
 let mut result=None;
 for _ in 0..1200{let state={let m=app.matches.lock().unwrap();let Some(g)=m.get("cooperation")else{break};g.state.clone()};let owner=state.teams.iter().find(|t|t.entities.iter().any(|e|e.id==state.current_turn)).unwrap().player_id.clone();let(id,kind)=trial_practice::choose(&state,&owner).unwrap();app.process_action(Envelope{sender_id:owner.clone(),message:GameMessage::Action(Action{entity_id:id.clone(),action_type:kind})},"cooperation");let stalled=app.matches.lock().unwrap().get("cooperation").is_some_and(|g|g.state.tick==state.tick);if stalled{app.process_action(Envelope{sender_id:owner,message:GameMessage::Action(Action{entity_id:id,action_type:ActionType::EndTurn})},"cooperation");}while let Ok(e)=rx.try_recv(){match e.message{GameMessage::GameOver{winner_id,..}=>result=Some(Some(winner_id)),GameMessage::MatchDraw{..}=>result=Some(None),_=>{}}}if result.is_some(){break;}}
 match result{Some(Some(winner))=>{let is_a=winner=="own";let first=if starter==0{is_a}else{!is_a};if first{first_wins+=1}else{second_wins+=1};rates[a][if is_a{0}else{1}]+=1;},Some(None)=>draws+=1,None=>{bounded+=1;rates[a][2]+=1;}}
 }}}
 println!("BALANCE same conservative policy both sides,8x8 loadouts,2 starters: first={first_wins},second={second_wins},draw={draws},cap1200={bounded}; per-loadout [win,loss,cap]={rates:?}. Not human optimal play.");assert_eq!(first_wins+second_wins+draws+bounded,128);
}
#[test]fn balance_roster_and_policy_counterplay_sweep(){
 let mut total=0;let(mut first_wins,mut second_wins,mut draws)=(0,0,0);let mut unbeaten=0;let mut max_wins=0;let mut stalemates=0;
 let options=[[SkillType::FiloEstocada,SkillType::FiloTorbellino],[SkillType::PlacaFortaleza,SkillType::PlacaPulso],[SkillType::OrbeSingularidad,SkillType::OrbeTeleport]];
 for composition in 0..27{for mask in 0..8{let mut wins=0;let mut losses=0;for opponent in 0..4{for starter in 0..2{let app=fixture([0,1,2],[SkillType::FiloEstocada,SkillType::PlacaFortaleza,SkillType::OrbeSingularidad],[(2,2),(3,2),(2,3),(9,7),(8,7),(9,6)]);let mut rx=app.tx.subscribe();{let mut matches=app.matches.lock().unwrap();let s=&mut matches.get_mut("cooperation").unwrap().state;for n in 0..3{let kind=(composition/3usize.pow(n as u32))%3;let e=&mut s.entities[n];e.shape=[ShapeType::Triangle,ShapeType::Square,ShapeType::Circle][kind];s.equipped_skills.insert(e.id.clone(),options[kind][(mask>>n)&1]);}if opponent==1{for n in 0..3{let e=&mut s.entities[n+3];e.shape=ShapeType::Triangle;s.equipped_skills.insert(e.id.clone(),SkillType::FiloEstocada);}}if opponent==2{for n in 0..3{let e=&mut s.entities[n+3];e.shape=ShapeType::Square;s.equipped_skills.insert(e.id.clone(),SkillType::PlacaFortaleza);}}if starter==1{s.current_turn=s.entities[3].id.clone();s.current_team_id=s.teams[1].id.clone();}for team in &mut s.teams{for e in &mut team.entities{*e=s.entities.iter().find(|u|u.id==e.id).unwrap().clone();}}}
 let mut result=None;for _ in 0..610{let Some(s)=app.matches.lock().unwrap().get("cooperation").map(|g|g.state.clone())else{break};let owner=s.teams.iter().find(|t|t.entities.iter().any(|e|e.id==s.current_turn)).unwrap().player_id.clone();let mut policy=s.clone();if opponent==3&&owner=="enemy"{policy.equipped_skills.clear();}let(id,kind)=trial_practice::choose(&policy,&owner).unwrap();app.process_action(Envelope{sender_id:owner.clone(),message:GameMessage::Action(Action{entity_id:id.clone(),action_type:kind})},"cooperation");if app.matches.lock().unwrap().get("cooperation").is_some_and(|g|g.state.tick==s.tick){app.process_action(Envelope{sender_id:owner,message:GameMessage::Action(Action{entity_id:id,action_type:ActionType::EndTurn})},"cooperation");}while let Ok(e)=rx.try_recv(){match e.message{GameMessage::GameOver{winner_id,..}=>result=Some(Some(winner_id)),GameMessage::MatchDraw{..}=>result=Some(None),_=>{}}}if result.is_some(){break;}}
 assert!(result.is_some(),"unbounded composition{composition} mask{mask} opponent{opponent}");total+=1;match result.unwrap(){Some(winner)=>{let own=winner=="own";if own{wins+=1}else{losses+=1}if own==(starter==0){first_wins+=1}else{second_wins+=1}},None=>{draws+=1;stalemates+=1;}}}}
 if losses==0&&wins==8{unbeaten+=1}max_wins=max_wins.max(wins);
 }}println!("BALANCE roster/policy sweep: {total} real engine matches; first={first_wins}, second={second_wins}, draws={draws}, bounded draws={stalemates}; 216 candidate class/repertoire rosters,4 reference opponents,2 starters; all8wins={unbeaten}, maxWins={max_wins}/8. Limited deterministic policies, not optimal play or proof of balance.");assert_eq!(total,1728);
}
// A separate short-horizon adversary. It enumerates legal outcomes using the real
// action handler. It values material and nearby pressure, not the shipped bot's order.
fn tactical_probe_choice(s:&GameState,owner:&str)->(String,ActionType){
 let actor=s.entities.iter().find(|e|e.id==s.current_turn).unwrap();let own=s.teams.iter().find(|t|t.player_id==owner).unwrap();let is_own=|id:&str|own.entities.iter().any(|e|e.id==id);let mut candidates=vec![ActionType::EndTurn];for e in s.entities.iter().filter(|e|e.hp>0){candidates.push(ActionType::Attack{target_id:e.id.clone()});candidates.push(ActionType::SkillQ{target_id:e.id.clone()});candidates.push(ActionType::SkillE{target_id:e.id.clone()});}for(dx,dy)in[(1,0),(-1,0),(0,1),(0,-1)]{candidates.push(ActionType::Move{x:actor.x+dx,y:actor.y+dy});}
 let evaluate=|state:&GameState|{let mut value=0f64;for e in &state.entities{let sign=if is_own(&e.id){1.0}else{-1.0};value+=sign*(e.hp.max(0) as f64+if e.hp>0{35.0}else{0.0});if e.hp>0&&!e.buffs.is_empty(){value+=sign*5.0;}}for e in state.entities.iter().filter(|e|e.hp>0&&is_own(&e.id)){let dist=state.entities.iter().filter(|o|o.hp>0&&!is_own(&o.id)).map(|o|(e.x-o.x).abs()+(e.y-o.y).abs()).min().unwrap_or(0);value-=dist as f64*0.6;}value};let baseline=evaluate(s);let(mut best,mut score)=(ActionType::EndTurn,-0.05f64);
 for action in candidates{let app=fixture([0,1,2],[SkillType::FiloEstocada,SkillType::PlacaFortaleza,SkillType::OrbeSingularidad],[(2,2),(3,2),(2,3),(9,7),(8,7),(9,6)]);app.matches.lock().unwrap().get_mut("cooperation").unwrap().state=s.clone();let mut rx=app.tx.subscribe();app.process_action(Envelope{sender_id:owner.into(),message:GameMessage::Action(Action{entity_id:actor.id.clone(),action_type:action.clone()})},"cooperation");let mut after=None;let mut victory=false;while let Ok(e)=rx.try_recv(){match e.message{GameMessage::GameState(state)=>after=Some(state),GameMessage::GameOver{winner_id,..}=>victory=winner_id==owner,_=>{}}}if victory{return(actor.id.clone(),action)}let Some(after)=after else{continue};if after.tick==s.tick{continue}let ap=after.entities.iter().find(|e|e.id==actor.id).map(|e|e.ap).unwrap_or(0);let cost=if matches!(action,ActionType::EndTurn){0.0}else{(actor.ap-ap).max(0) as f64*0.05};let v=evaluate(&after)-baseline-cost;if v>score{score=v;best=action;}}
 (actor.id.clone(),best)
}
#[test]fn balance_distinct_short_horizon_adversary(){
 let opts=|mask:usize|[if mask&1==0{SkillType::FiloEstocada}else{SkillType::FiloTorbellino},if mask&2==0{SkillType::PlacaFortaleza}else{SkillType::PlacaPulso},if mask&4==0{SkillType::OrbeSingularidad}else{SkillType::OrbeTeleport}];let(mut tactical,mut conservative,mut draws)=(0,0,0);let mut own_rates=[[0;3];8];
 for a in 0..8{for b in 0..8{for starter in 0..2{let app=fixture([0,1,2],opts(a),[(2,2),(3,2),(2,3),(9,7),(8,7),(9,6)]);let mut rx=app.tx.subscribe();{let mut games=app.matches.lock().unwrap();let s=&mut games.get_mut("cooperation").unwrap().state;for(n,skill)in opts(b).iter().enumerate(){s.equipped_skills.insert(format!("enemy_unit{}",n+1),*skill);}if starter==1{s.current_turn="enemy_unit1".into();s.current_team_id=s.teams[1].id.clone();}}
 let mut result=None;for _ in 0..610{let Some(s)=app.matches.lock().unwrap().get("cooperation").map(|g|g.state.clone())else{break};let owner=s.teams.iter().find(|t|t.entities.iter().any(|e|e.id==s.current_turn)).unwrap().player_id.clone();let(id,kind)=if owner=="own"{tactical_probe_choice(&s,&owner)}else{trial_practice::choose(&s,&owner).unwrap()};app.process_action(Envelope{sender_id:owner,message:GameMessage::Action(Action{entity_id:id,action_type:kind})},"cooperation");while let Ok(e)=rx.try_recv(){match e.message{GameMessage::GameOver{winner_id,..}=>result=Some(Some(winner_id)),GameMessage::MatchDraw{..}=>result=Some(None),_=>{}}}if result.is_some(){break;}}
 match result.expect("adversary unbounded"){Some(winner)if winner=="own"=>{tactical+=1;own_rates[a][0]+=1},Some(_)=>{conservative+=1;own_rates[a][1]+=1},None=>{draws+=1;own_rates[a][2]+=1}}
 }}}
 println!("BALANCE distinct legal-outcome one-ply adversary vs shipped conservative bot,128matches,8x8loadouts,2starters: tactical={tactical},conservative={conservative},draw={draws}; tactical per-loadout [win,loss,draw]={own_rates:?}. Limited heuristics, no minimax or human optimality.");assert_eq!(tactical+conservative+draws,128);
}
#[test]fn genetic_snapshot_changes_real_damage_ap_movement_and_execute_threshold(){
 let make=||fixture([0,1,2],[SkillType::FiloEstocada,SkillType::PlacaFortaleza,SkillType::OrbeSingularidad],[(4,4),(2,2),(2,3),(5,4),(8,7),(9,6)]);
 let app=make();{let mut m=app.matches.lock().unwrap();let s=&mut m.get_mut("cooperation").unwrap().state;s.combat_genes.insert("own_unit1".into(),genetics::CombatGenes::new(100,30.,40.,40.,100.));s.combat_genes.insert("enemy_unit1".into(),genetics::CombatGenes::new(120,10.,20.,30.,120.));s.entities[3].hp=55;}
 action(&app,"own_unit1",ActionType::SkillQ{target_id:"enemy_unit1".into()});let s=snapshot(&app);let want=if std::env::var("MEOW_COOP_BONUSES").is_ok(){12}else{7};assert_eq!(unit(&s,"enemy_unit1").hp,want); // round(35*1.15)=40; execute 1.2=48 below half of120; with composition bonuses the mixed enemy team takes 10% less: 43
 let app=make();{let mut m=app.matches.lock().unwrap();let s=&mut m.get_mut("cooperation").unwrap().state;s.combat_genes.insert("own_unit1".into(),genetics::CombatGenes::new(100,30.,40.,40.,100.));}
 action(&app,"own_unit1",ActionType::Attack{target_id:"enemy_unit1".into()});assert_eq!(unit(&snapshot(&app),"enemy_unit1").hp,77);
 let app=make();{let mut m=app.matches.lock().unwrap();let s=&mut m.get_mut("cooperation").unwrap().state;s.combat_genes.insert("own_unit1".into(),genetics::CombatGenes::new(100,30.,20.,40.,100.));}
 action(&app,"own_unit1",ActionType::Move{x:4,y:6});let s=snapshot(&app);assert_eq!((unit(&s,"own_unit1").x,unit(&s,"own_unit1").y,unit(&s,"own_unit1").ap),(4,6,3));
 action(&app,"own_unit1",ActionType::EndTurn);for _ in 0..5{let s=snapshot(&app);let owner=s.teams.iter().find(|t|t.entities.iter().any(|u|u.id==s.current_turn)).unwrap().player_id.clone();app.process_action(Envelope{sender_id:owner,message:GameMessage::Action(Action{entity_id:s.current_turn,action_type:ActionType::EndTurn})},"cooperation");}assert_eq!(unit(&snapshot(&app),"own_unit1").ap,4);
 let app=make();{let mut m=app.matches.lock().unwrap();let s=&mut m.get_mut("cooperation").unwrap().state;s.combat_genes.insert("own_unit1".into(),genetics::CombatGenes::new(100,30.,20.,40.,100.));s.trial_pits.push((4,5));}let before=serde_json::to_value(snapshot(&app)).unwrap();action(&app,"own_unit1",ActionType::Move{x:4,y:6});assert_eq!(before,serde_json::to_value(snapshot(&app)).unwrap());
}
#[test]fn balance_genetic_extremes_response_opportunity_probe(){
 let mut matches=0;let(mut kills_before_response,mut deaths,mut max_opening_damage,mut high_wins,mut low_wins,mut draws)=(0,0,0,0,0,0);
 for profile in 0..4{for starter in 0..2{for seed in 0..8{let skills=[if seed&1==0{SkillType::FiloEstocada}else{SkillType::FiloTorbellino},if seed&2==0{SkillType::PlacaFortaleza}else{SkillType::PlacaPulso},if seed&4==0{SkillType::OrbeSingularidad}else{SkillType::OrbeTeleport}];let app=fixture([0,1,2],skills,[(2,2),(3,2),(2,3),(9,7),(8,7),(9,6)]);let mut rx=app.tx.subscribe();{let mut m=app.matches.lock().unwrap();let s=&mut m.get_mut("cooperation").unwrap().state;for(n,e)in s.entities.iter_mut().enumerate(){let high=n<3;let(hp,speed,power,energy)=if high{match profile{0=>(120,40.,40.,40.),1=>(120,1.,40.,1.),2=>(80,40.,1.,40.),_=>(100,10.,20.,30.)}}else{(100,10.,20.,30.)};let g=genetics::CombatGenes::new(hp,speed,power,energy,hp as f64);e.hp=hp;e.ap=g.max_ap;s.combat_genes.insert(e.id.clone(),g);}if starter==1{s.current_turn="enemy_unit1".into();s.current_team_id=s.teams[1].id.clone();}for team in &mut s.teams{for e in &mut team.entities{*e=s.entities.iter().find(|u|u.id==e.id).unwrap().clone();}}}
 let mut activated=std::collections::HashSet::new();let mut opening_damage=0;let mut result=None;
 for _ in 0..610{let Some(s)=app.matches.lock().unwrap().get("cooperation").map(|g|g.state.clone())else{break};let owner=s.teams.iter().find(|t|t.entities.iter().any(|e|e.id==s.current_turn)).unwrap().player_id.clone();activated.insert(s.current_turn.clone());let(id,kind)=trial_practice::choose(&s,&owner).unwrap();app.process_action(Envelope{sender_id:owner.clone(),message:GameMessage::Action(Action{entity_id:id.clone(),action_type:kind})},"cooperation");if app.matches.lock().unwrap().get("cooperation").is_some_and(|g|g.state.tick==s.tick){app.process_action(Envelope{sender_id:owner,message:GameMessage::Action(Action{entity_id:id,action_type:ActionType::EndTurn})},"cooperation");}while let Ok(e)=rx.try_recv(){match e.message{GameMessage::GameState(after)=>{for u in &after.entities{let old=s.entities.iter().find(|v|v.id==u.id).unwrap();if old.hp>0&&u.hp<=0{deaths+=1;if !activated.contains(&u.id){kills_before_response+=1}}if !activated.contains(&u.id){opening_damage+=(old.hp-u.hp).max(0);}}},GameMessage::GameOver{winner_id,..}=>result=Some(Some(winner_id)),GameMessage::MatchDraw{..}=>result=Some(None),_=>{}}}if result.is_some(){break;}}
 max_opening_damage=max_opening_damage.max(opening_damage);matches+=1;match result.expect("genetic match unbounded"){Some(winner)if winner=="own"=>high_wins+=1,Some(_)=>low_wins+=1,None=>draws+=1}
 }}}
 println!("BALANCE genes response probe64matches: profiles={high_wins}wins,baseline={low_wins}wins,draw={draws}; deaths={deaths},killed before first activation={kills_before_response},max per-match damage before targets first activation={max_opening_damage}. Wide-separated start, conservative policy, not close-range alpha strike guarantee.");assert_eq!(matches,64);
}

#[test]fn balance_close_contact_response_windows(){
 let mut matches=0;let(mut kills_before_response,mut deaths,mut max_opening_damage,mut high_wins,mut low_wins,mut draws)=(0,0,0,0,0,0);
 for profile in 0..4{for starter in 0..2{for seed in 0..8{let skills=[if seed&1==0{SkillType::FiloEstocada}else{SkillType::FiloTorbellino},if seed&2==0{SkillType::PlacaFortaleza}else{SkillType::PlacaPulso},if seed&4==0{SkillType::OrbeSingularidad}else{SkillType::OrbeTeleport}];let app=fixture([0,1,2],skills,[(4,4),(4,5),(3,4),(6,4),(6,5),(7,4)]);let mut rx=app.tx.subscribe();{let mut m=app.matches.lock().unwrap();let s=&mut m.get_mut("cooperation").unwrap().state;for(n,e)in s.entities.iter_mut().enumerate(){let high=n<3;let(hp,speed,power,energy)=if high{match profile{0=>(120,40.,40.,40.),1=>(120,1.,40.,1.),2=>(80,40.,1.,40.),_=>(100,10.,20.,30.)}}else{(100,10.,20.,30.)};let g=genetics::CombatGenes::new(hp,speed,power,energy,hp as f64);e.hp=hp;e.ap=g.max_ap;s.combat_genes.insert(e.id.clone(),g);}if starter==1{s.current_turn="enemy_unit1".into();s.current_team_id=s.teams[1].id.clone();}for team in &mut s.teams{for e in &mut team.entities{*e=s.entities.iter().find(|u|u.id==e.id).unwrap().clone();}}}
 let mut activated=std::collections::HashSet::new();let mut opening_damage=0;let mut since_response:HashMap<String,i32>=HashMap::new();let mut max_window=0;let mut windows_over_hp=0;let mut result=None;
 for _ in 0..610{let Some(s)=app.matches.lock().unwrap().get("cooperation").map(|g|g.state.clone())else{break};let owner=s.teams.iter().find(|t|t.entities.iter().any(|e|e.id==s.current_turn)).unwrap().player_id.clone();if let Some(actor)=s.entities.iter().find(|u|u.id==s.current_turn){if actor.ap==genetics::max_ap(&s,&actor.id){since_response.insert(actor.id.clone(),0);}}activated.insert(s.current_turn.clone());let(id,kind)=trial_practice::choose(&s,&owner).unwrap();app.process_action(Envelope{sender_id:owner.clone(),message:GameMessage::Action(Action{entity_id:id.clone(),action_type:kind})},"cooperation");if app.matches.lock().unwrap().get("cooperation").is_some_and(|g|g.state.tick==s.tick){app.process_action(Envelope{sender_id:owner,message:GameMessage::Action(Action{entity_id:id,action_type:ActionType::EndTurn})},"cooperation");}while let Ok(e)=rx.try_recv(){match e.message{GameMessage::GameState(after)=>{for u in &after.entities{let old=s.entities.iter().find(|v|v.id==u.id).unwrap();let loss=(old.hp-u.hp).max(0);let window=since_response.entry(u.id.clone()).or_insert(0);*window+=loss;max_window=max_window.max(*window);if old.hp>0&&u.hp<=0&&*window>=s.combat_genes.get(&u.id).map(|g|g.max_hp).unwrap_or(100){windows_over_hp+=1;}if old.hp>0&&u.hp<=0{deaths+=1;if !activated.contains(&u.id){kills_before_response+=1}}if !activated.contains(&u.id){opening_damage+=(old.hp-u.hp).max(0);}}},GameMessage::GameOver{winner_id,..}=>result=Some(Some(winner_id)),GameMessage::MatchDraw{..}=>result=Some(None),_=>{}}}if result.is_some(){break;}}
 max_opening_damage=max_opening_damage.max(opening_damage);println!("RESPONSE profile{profile} seed{seed} starter{starter}: maxWindow={max_window},fullHPinWindow={windows_over_hp}");matches+=1;match result.expect("genetic match unbounded"){Some(winner)if winner=="own"=>high_wins+=1,Some(_)=>low_wins+=1,None=>draws+=1}
 }}}
 println!("BALANCE genes response probe64matches: profiles={high_wins}wins,baseline={low_wins}wins,draw={draws}; deaths={deaths},killed before first activation={kills_before_response},max per-match damage before targets first activation={max_opening_damage}. Close-contact start, conservative policy. Metrics before first activation and per-response damage windows printed separately; not human optimality.");assert_eq!(matches,64);
}
#[test]fn genetic_area_damage_keeps_friendly_fire_defense_and_cover(){
 let app=fixture([0,1,2],[SkillType::FiloTorbellino,SkillType::PlacaFortaleza,SkillType::OrbeSingularidad],[(5,5),(5,6),(2,2),(6,5),(8,7),(9,6)]);{let mut m=app.matches.lock().unwrap();let s=&mut m.get_mut("cooperation").unwrap().state;s.combat_genes.insert("own_unit1".into(),genetics::CombatGenes::new(100,10.,40.,30.,100.));s.entities[1].buffs.push(skills::Buff::DefenseUp(2));s.trial_debris.push((6,5));}
 action(&app,"own_unit1",ActionType::SkillE{target_id:"own_unit1".into()});let s=snapshot(&app);assert_eq!(unit(&s,"own_unit2").hp,86); //29power then14defense
 assert_eq!(unit(&s,"enemy_unit1").hp,79); //29power then ceil70%=21cover
 assert_eq!(unit(&s,"own_unit1").hp,100);
}

fn standard_start_windows(synergy:bool)->i32{
 crate::genetics::SYN_WANT.with(|w|w.set(synergy));
 let mut full_window_total=0;let mut matches=0;let(mut kills_before_response,mut deaths,mut max_opening_damage,mut high_wins,mut low_wins,mut draws)=(0,0,0,0,0,0);
 for profile in 0..4{for starter in 0..2{for seed in 0..8{let skills=[if seed&1==0{SkillType::FiloEstocada}else{SkillType::FiloTorbellino},if seed&2==0{SkillType::PlacaFortaleza}else{SkillType::PlacaPulso},if seed&4==0{SkillType::OrbeSingularidad}else{SkillType::OrbeTeleport}];let app=fixture([0,1,2],skills,[(2,2),(3,2),(2,3),(9,7),(8,7),(9,6)]);let mut rx=app.tx.subscribe();{let mut m=app.matches.lock().unwrap();let s=&mut m.get_mut("cooperation").unwrap().state;for(n,e)in s.entities.iter_mut().enumerate(){let high=n<3;let(hp,speed,power,energy)=if high{match profile{0=>(120,40.,40.,40.),1=>(120,1.,40.,1.),2=>(80,40.,1.,40.),_=>(100,10.,20.,30.)}}else{(100,10.,20.,30.)};let g=genetics::CombatGenes::new(hp,speed,power,energy,hp as f64);e.hp=hp;e.ap=g.max_ap;s.combat_genes.insert(e.id.clone(),g);}if starter==1{s.current_turn="enemy_unit1".into();s.current_team_id=s.teams[1].id.clone();}for team in &mut s.teams{for e in &mut team.entities{*e=s.entities.iter().find(|u|u.id==e.id).unwrap().clone();}}}
 let mut activated=std::collections::HashSet::new();let mut opening_damage=0;let mut since_response:HashMap<String,i32>=HashMap::new();let mut traces:HashMap<String,Vec<String>>=HashMap::new();let mut max_window=0;let mut windows_over_hp=0;let mut result=None;
 for _ in 0..610{let Some(s)=app.matches.lock().unwrap().get("cooperation").map(|g|g.state.clone())else{break};let owner=s.teams.iter().find(|t|t.entities.iter().any(|e|e.id==s.current_turn)).unwrap().player_id.clone();if let Some(actor)=s.entities.iter().find(|u|u.id==s.current_turn){if actor.ap==genetics::max_ap(&s,&actor.id){since_response.insert(actor.id.clone(),0);traces.insert(actor.id.clone(),vec![format!("last activation tick{} pos{},{} hp{} ap{}",s.tick,actor.x,actor.y,actor.hp,actor.ap)]);}}activated.insert(s.current_turn.clone());let(id,kind)=trial_practice::choose(&s,&owner).unwrap();let trace_action=format!("tick{} {} {:?}",s.tick,id,kind);app.process_action(Envelope{sender_id:owner.clone(),message:GameMessage::Action(Action{entity_id:id.clone(),action_type:kind})},"cooperation");if app.matches.lock().unwrap().get("cooperation").is_some_and(|g|g.state.tick==s.tick){app.process_action(Envelope{sender_id:owner,message:GameMessage::Action(Action{entity_id:id,action_type:ActionType::EndTurn})},"cooperation");}while let Ok(e)=rx.try_recv(){match e.message{GameMessage::GameState(after)=>{for u in &after.entities{let old=s.entities.iter().find(|v|v.id==u.id).unwrap();let loss=(old.hp-u.hp).max(0);if loss>0{traces.entry(u.id.clone()).or_default().push(format!("{} -> {} hp{}to{}",trace_action,u.id,old.hp,u.hp));}let window=since_response.entry(u.id.clone()).or_insert(0);*window+=loss;max_window=max_window.max(*window);if old.hp>0&&u.hp<=0&&*window>=s.combat_genes.get(&u.id).map(|g|g.max_hp).unwrap_or(100){windows_over_hp+=1;println!("FULLWINDOW profile{profile} seed{seed} starter{starter} target{} max{} trace{:?}",u.id,s.combat_genes.get(&u.id).map(|g|g.max_hp).unwrap_or(100),traces.get(&u.id));}if old.hp>0&&u.hp<=0{deaths+=1;if !activated.contains(&u.id){kills_before_response+=1}}if !activated.contains(&u.id){opening_damage+=(old.hp-u.hp).max(0);}}},GameMessage::GameOver{winner_id,..}=>result=Some(Some(winner_id)),GameMessage::MatchDraw{..}=>result=Some(None),_=>{}}}if result.is_some(){break;}}
 full_window_total+=windows_over_hp;max_opening_damage=max_opening_damage.max(opening_damage);println!("RESPONSE profile{profile} seed{seed} starter{starter}: maxWindow={max_window},fullHPinWindow={windows_over_hp}");matches+=1;match result.expect("genetic match unbounded"){Some(winner)if winner=="own"=>high_wins+=1,Some(_)=>low_wins+=1,None=>draws+=1}
 }}}
 println!("BALANCE genes response probe64matches: profiles={high_wins}wins,baseline={low_wins}wins,draw={draws}; deaths={deaths},killed before first activation={kills_before_response},max per-match damage before targets first activation={max_opening_damage}. Standard separated start, conservative policy. Metrics before first activation and per-response damage windows printed separately; not human optimality.");assert_eq!(matches,64);full_window_total
}
// Guard on the REAL configuration: composition bonuses active (this fixture team has one of each shape, so the mixed-team bonuses apply).
// No unit may lose its full HP between responses. Mixed-team bonuses were redesigned (defense/speed, no cross-shape damage or AP) after
// measurements showed 16 full-HP windows in 13 of 64 matches with the first design.
#[test]fn balance_standard_start_response_windows(){assert_eq!(standard_start_windows(true),0,"regression: standard separated fixture again loses full HP between responses");}
// Base regression, bonuses off: kept alongside the real-config guard.
#[test]fn balance_standard_start_response_windows_without_bonuses_baseline(){assert_eq!(standard_start_windows(false),0,"regression: base fixture without bonuses loses full HP between responses");}

#[test]fn balance_counterfactual_interleaved_response_windows(){
 let mut matches=0;let(mut kills_before_response,mut deaths,mut max_opening_damage,mut high_wins,mut low_wins,mut draws)=(0,0,0,0,0,0);
 for profile in 0..4{for starter in 0..2{for seed in 0..8{let skills=[if seed&1==0{SkillType::FiloEstocada}else{SkillType::FiloTorbellino},if seed&2==0{SkillType::PlacaFortaleza}else{SkillType::PlacaPulso},if seed&4==0{SkillType::OrbeSingularidad}else{SkillType::OrbeTeleport}];let app=fixture([0,1,2],skills,[(4,4),(4,5),(3,4),(6,4),(6,5),(7,4)]);let mut rx=app.tx.subscribe();{let mut m=app.matches.lock().unwrap();let s=&mut m.get_mut("cooperation").unwrap().state;for(n,e)in s.entities.iter_mut().enumerate(){let high=n<3;let(hp,speed,power,energy)=if high{match profile{0=>(120,40.,40.,40.),1=>(120,1.,40.,1.),2=>(80,40.,1.,40.),_=>(100,10.,20.,30.)}}else{(100,10.,20.,30.)};let g=genetics::CombatGenes::new(hp,speed,power,energy,hp as f64);e.hp=hp;e.ap=g.max_ap;s.combat_genes.insert(e.id.clone(),g);}if starter==1{s.current_turn="enemy_unit1".into();s.current_team_id=s.teams[1].id.clone();}for team in &mut s.teams{for e in &mut team.entities{*e=s.entities.iter().find(|u|u.id==e.id).unwrap().clone();}}}
 {let mut m=app.matches.lock().unwrap();let state=&mut m.get_mut("cooperation").unwrap().state;let old=state.entities.clone();state.entities=[0,3,1,4,2,5].iter().map(|i|old[*i].clone()).collect();}
 let mut activated=std::collections::HashSet::new();let mut opening_damage=0;let mut since_response:HashMap<String,i32>=HashMap::new();let mut max_window=0;let mut windows_over_hp=0;let mut result=None;
 for _ in 0..610{let Some(s)=app.matches.lock().unwrap().get("cooperation").map(|g|g.state.clone())else{break};let owner=s.teams.iter().find(|t|t.entities.iter().any(|e|e.id==s.current_turn)).unwrap().player_id.clone();if let Some(actor)=s.entities.iter().find(|u|u.id==s.current_turn){if actor.ap==genetics::max_ap(&s,&actor.id){since_response.insert(actor.id.clone(),0);}}activated.insert(s.current_turn.clone());let(id,kind)=trial_practice::choose(&s,&owner).unwrap();app.process_action(Envelope{sender_id:owner.clone(),message:GameMessage::Action(Action{entity_id:id.clone(),action_type:kind})},"cooperation");if app.matches.lock().unwrap().get("cooperation").is_some_and(|g|g.state.tick==s.tick){app.process_action(Envelope{sender_id:owner,message:GameMessage::Action(Action{entity_id:id,action_type:ActionType::EndTurn})},"cooperation");}while let Ok(e)=rx.try_recv(){match e.message{GameMessage::GameState(after)=>{for u in &after.entities{let old=s.entities.iter().find(|v|v.id==u.id).unwrap();let loss=(old.hp-u.hp).max(0);let window=since_response.entry(u.id.clone()).or_insert(0);*window+=loss;max_window=max_window.max(*window);if old.hp>0&&u.hp<=0&&*window>=s.combat_genes.get(&u.id).map(|g|g.max_hp).unwrap_or(100){windows_over_hp+=1;}if old.hp>0&&u.hp<=0{deaths+=1;if !activated.contains(&u.id){kills_before_response+=1}}if !activated.contains(&u.id){opening_damage+=(old.hp-u.hp).max(0);}}},GameMessage::GameOver{winner_id,..}=>result=Some(Some(winner_id)),GameMessage::MatchDraw{..}=>result=Some(None),_=>{}}}if result.is_some(){break;}}
 max_opening_damage=max_opening_damage.max(opening_damage);println!("RESPONSE profile{profile} seed{seed} starter{starter}: maxWindow={max_window},fullHPinWindow={windows_over_hp}");matches+=1;match result.expect("genetic match unbounded"){Some(winner)if winner=="own"=>high_wins+=1,Some(_)=>low_wins+=1,None=>draws+=1}
 }}}
 println!("BALANCE genes response probe64matches: profiles={high_wins}wins,baseline={low_wins}wins,draw={draws}; deaths={deaths},killed before first activation={kills_before_response},max per-match damage before targets first activation={max_opening_damage}. Counterfactual interleaved unit rotation, close-contact start, conservative policy; NOT production rule. Metrics before first activation and per-response damage windows printed separately; not human optimality.");assert_eq!(matches,64);
}

#[test]fn balance_counterfactual_four_ap_response_windows(){
 let mut matches=0;let(mut kills_before_response,mut deaths,mut max_opening_damage,mut high_wins,mut low_wins,mut draws)=(0,0,0,0,0,0);
 for profile in 0..4{for starter in 0..2{for seed in 0..8{let skills=[if seed&1==0{SkillType::FiloEstocada}else{SkillType::FiloTorbellino},if seed&2==0{SkillType::PlacaFortaleza}else{SkillType::PlacaPulso},if seed&4==0{SkillType::OrbeSingularidad}else{SkillType::OrbeTeleport}];let app=fixture([0,1,2],skills,[(2,2),(3,2),(2,3),(9,7),(8,7),(9,6)]);let mut rx=app.tx.subscribe();{let mut m=app.matches.lock().unwrap();let s=&mut m.get_mut("cooperation").unwrap().state;for(n,e)in s.entities.iter_mut().enumerate(){let high=n<3;let(hp,speed,power,energy)=if high{match profile{0=>(120,40.,40.,40.),1=>(120,1.,40.,1.),2=>(80,40.,1.,40.),_=>(100,10.,20.,30.)}}else{(100,10.,20.,30.)};let mut g=genetics::CombatGenes::new(hp,speed,power,energy,hp as f64);g.max_ap=4;e.hp=hp;e.ap=g.max_ap;s.combat_genes.insert(e.id.clone(),g);}if starter==1{s.current_turn="enemy_unit1".into();s.current_team_id=s.teams[1].id.clone();}for team in &mut s.teams{for e in &mut team.entities{*e=s.entities.iter().find(|u|u.id==e.id).unwrap().clone();}}}
 let mut activated=std::collections::HashSet::new();let mut opening_damage=0;let mut since_response:HashMap<String,i32>=HashMap::new();let mut traces:HashMap<String,Vec<String>>=HashMap::new();let mut max_window=0;let mut windows_over_hp=0;let mut result=None;
 for _ in 0..610{let Some(s)=app.matches.lock().unwrap().get("cooperation").map(|g|g.state.clone())else{break};let owner=s.teams.iter().find(|t|t.entities.iter().any(|e|e.id==s.current_turn)).unwrap().player_id.clone();if let Some(actor)=s.entities.iter().find(|u|u.id==s.current_turn){if actor.ap==genetics::max_ap(&s,&actor.id){since_response.insert(actor.id.clone(),0);traces.insert(actor.id.clone(),vec![format!("last activation tick{} pos{},{} hp{} ap{}",s.tick,actor.x,actor.y,actor.hp,actor.ap)]);}}activated.insert(s.current_turn.clone());let(id,kind)=trial_practice::choose(&s,&owner).unwrap();let trace_action=format!("tick{} {} {:?}",s.tick,id,kind);app.process_action(Envelope{sender_id:owner.clone(),message:GameMessage::Action(Action{entity_id:id.clone(),action_type:kind})},"cooperation");if app.matches.lock().unwrap().get("cooperation").is_some_and(|g|g.state.tick==s.tick){app.process_action(Envelope{sender_id:owner,message:GameMessage::Action(Action{entity_id:id,action_type:ActionType::EndTurn})},"cooperation");}while let Ok(e)=rx.try_recv(){match e.message{GameMessage::GameState(after)=>{for u in &after.entities{let old=s.entities.iter().find(|v|v.id==u.id).unwrap();let loss=(old.hp-u.hp).max(0);if loss>0{traces.entry(u.id.clone()).or_default().push(format!("{} -> {} hp{}to{}",trace_action,u.id,old.hp,u.hp));}let window=since_response.entry(u.id.clone()).or_insert(0);*window+=loss;max_window=max_window.max(*window);if old.hp>0&&u.hp<=0&&*window>=s.combat_genes.get(&u.id).map(|g|g.max_hp).unwrap_or(100){windows_over_hp+=1;println!("FULLWINDOW profile{profile} seed{seed} starter{starter} target{} max{} trace{:?}",u.id,s.combat_genes.get(&u.id).map(|g|g.max_hp).unwrap_or(100),traces.get(&u.id));}if old.hp>0&&u.hp<=0{deaths+=1;if !activated.contains(&u.id){kills_before_response+=1}}if !activated.contains(&u.id){opening_damage+=(old.hp-u.hp).max(0);}}},GameMessage::GameOver{winner_id,..}=>result=Some(Some(winner_id)),GameMessage::MatchDraw{..}=>result=Some(None),_=>{}}}if result.is_some(){break;}}
 max_opening_damage=max_opening_damage.max(opening_damage);println!("RESPONSE profile{profile} seed{seed} starter{starter}: maxWindow={max_window},fullHPinWindow={windows_over_hp}");matches+=1;match result.expect("genetic match unbounded"){Some(winner)if winner=="own"=>high_wins+=1,Some(_)=>low_wins+=1,None=>draws+=1}
 }}}
 println!("BALANCE genes response probe64matches: profiles={high_wins}wins,baseline={low_wins}wins,draw={draws}; deaths={deaths},killed before first activation={kills_before_response},max per-match damage before targets first activation={max_opening_damage}. Counterfactual all AP4, standard separated start, conservative policy; not production rule. Metrics before first activation and per-response damage windows printed separately; not human optimality.");assert_eq!(matches,64);
}


#[test]fn balance_counterfactual_ap_cap_response_windows(){
 let mut matches=0;let(mut kills_before_response,mut deaths,mut max_opening_damage,mut high_wins,mut low_wins,mut draws)=(0,0,0,0,0,0);
 for profile in 0..4{for starter in 0..2{for seed in 0..8{let skills=[if seed&1==0{SkillType::FiloEstocada}else{SkillType::FiloTorbellino},if seed&2==0{SkillType::PlacaFortaleza}else{SkillType::PlacaPulso},if seed&4==0{SkillType::OrbeSingularidad}else{SkillType::OrbeTeleport}];let app=fixture([0,1,2],skills,[(2,2),(3,2),(2,3),(9,7),(8,7),(9,6)]);let mut rx=app.tx.subscribe();{let mut m=app.matches.lock().unwrap();let s=&mut m.get_mut("cooperation").unwrap().state;for(n,e)in s.entities.iter_mut().enumerate(){let high=n<3;let(hp,speed,power,energy)=if high{match profile{0=>(120,40.,40.,40.),1=>(120,1.,40.,1.),2=>(80,40.,1.,40.),_=>(100,10.,20.,30.)}}else{(100,10.,20.,30.)};let mut g=genetics::CombatGenes::new(hp,speed,power,energy,hp as f64);g.max_ap=g.max_ap.min(4);e.hp=hp;e.ap=g.max_ap;s.combat_genes.insert(e.id.clone(),g);}if starter==1{s.current_turn="enemy_unit1".into();s.current_team_id=s.teams[1].id.clone();}for team in &mut s.teams{for e in &mut team.entities{*e=s.entities.iter().find(|u|u.id==e.id).unwrap().clone();}}}
 let mut activated=std::collections::HashSet::new();let mut opening_damage=0;let mut since_response:HashMap<String,i32>=HashMap::new();let mut traces:HashMap<String,Vec<String>>=HashMap::new();let mut max_window=0;let mut windows_over_hp=0;let mut result=None;
 for _ in 0..610{let Some(s)=app.matches.lock().unwrap().get("cooperation").map(|g|g.state.clone())else{break};let owner=s.teams.iter().find(|t|t.entities.iter().any(|e|e.id==s.current_turn)).unwrap().player_id.clone();if let Some(actor)=s.entities.iter().find(|u|u.id==s.current_turn){if actor.ap==genetics::max_ap(&s,&actor.id){since_response.insert(actor.id.clone(),0);traces.insert(actor.id.clone(),vec![format!("last activation tick{} pos{},{} hp{} ap{}",s.tick,actor.x,actor.y,actor.hp,actor.ap)]);}}activated.insert(s.current_turn.clone());let(id,kind)=trial_practice::choose(&s,&owner).unwrap();let trace_action=format!("tick{} {} {:?}",s.tick,id,kind);app.process_action(Envelope{sender_id:owner.clone(),message:GameMessage::Action(Action{entity_id:id.clone(),action_type:kind})},"cooperation");if app.matches.lock().unwrap().get("cooperation").is_some_and(|g|g.state.tick==s.tick){app.process_action(Envelope{sender_id:owner,message:GameMessage::Action(Action{entity_id:id,action_type:ActionType::EndTurn})},"cooperation");}while let Ok(e)=rx.try_recv(){match e.message{GameMessage::GameState(after)=>{for u in &after.entities{let old=s.entities.iter().find(|v|v.id==u.id).unwrap();let loss=(old.hp-u.hp).max(0);if loss>0{traces.entry(u.id.clone()).or_default().push(format!("{} -> {} hp{}to{}",trace_action,u.id,old.hp,u.hp));}let window=since_response.entry(u.id.clone()).or_insert(0);*window+=loss;max_window=max_window.max(*window);if old.hp>0&&u.hp<=0&&*window>=s.combat_genes.get(&u.id).map(|g|g.max_hp).unwrap_or(100){windows_over_hp+=1;println!("FULLWINDOW profile{profile} seed{seed} starter{starter} target{} max{} trace{:?}",u.id,s.combat_genes.get(&u.id).map(|g|g.max_hp).unwrap_or(100),traces.get(&u.id));}if old.hp>0&&u.hp<=0{deaths+=1;if !activated.contains(&u.id){kills_before_response+=1}}if !activated.contains(&u.id){opening_damage+=(old.hp-u.hp).max(0);}}},GameMessage::GameOver{winner_id,..}=>result=Some(Some(winner_id)),GameMessage::MatchDraw{..}=>result=Some(None),_=>{}}}if result.is_some(){break;}}
 max_opening_damage=max_opening_damage.max(opening_damage);println!("RESPONSE profile{profile} seed{seed} starter{starter}: maxWindow={max_window},fullHPinWindow={windows_over_hp}");matches+=1;match result.expect("genetic match unbounded"){Some(winner)if winner=="own"=>high_wins+=1,Some(_)=>low_wins+=1,None=>draws+=1}
 }}}
 println!("BALANCE genes response probe64matches: profiles={high_wins}wins,baseline={low_wins}wins,draw={draws}; deaths={deaths},killed before first activation={kills_before_response},max per-match damage before targets first activation={max_opening_damage}. Counterfactual AP cap4, standard separated start, conservative policy; not production rule. Metrics before first activation and per-response damage windows printed separately; not human optimality.");assert_eq!(matches,64);
}


#[test]
fn balance_division_profiles_and_distinct_policies(){
 let opts=|mask:usize|[if mask&1==0{SkillType::FiloEstocada}else{SkillType::FiloTorbellino},if mask&2==0{SkillType::PlacaFortaleza}else{SkillType::PlacaPulso},if mask&4==0{SkillType::OrbeSingularidad}else{SkillType::OrbeTeleport}];
 let mut counts=[[[0i32;3];3];2];let mut reversals=[0;2];let mut paired=[[[false;3];32];2];let mut full_windows=[[[0;3];3];2];
 for policy in 0..2{for division in 1..=3{for loadout in 0..8{for schedule in 0..2{for starter in 0..2{
 let app=fixture([0,1,2],opts(loadout),[(2,2),(3,2),(2,3),(9,7),(8,7),(9,6)]);let mut rx=app.tx.subscribe();{let mut games=app.matches.lock().unwrap();let s=&mut games.get_mut("cooperation").unwrap().state;for(n,e)in s.entities.iter_mut().enumerate(){let enemy=n>=3;let hp=if enemy{100+(3-division)as i32*5}else{100};let power=if enemy{20.+(3-division)as f64*5.}else{20.};let g=genetics::CombatGenes::new(hp,10.,power,30.,hp as f64);e.hp=hp;e.ap=g.max_ap;s.combat_genes.insert(e.id.clone(),g);if enemy{s.equipped_skills.insert(e.id.clone(),opts(if schedule==0{2}else{5})[n-3]);}}if starter==1{s.current_turn="enemy_unit1".into();s.current_team_id=s.teams[1].id.clone();}for t in &mut s.teams{for e in &mut t.entities{*e=s.entities.iter().find(|v|v.id==e.id).unwrap().clone()}}}
 let mut result=None;let mut since_response:HashMap<String,i32>=HashMap::new();let mut full_kills=0;let mut max_burst=0;let mut action_count=0;
 for _ in 0..610{let Some(s)=app.matches.lock().unwrap().get("cooperation").map(|g|g.state.clone())else{break};let owner=s.teams.iter().find(|t|t.entities.iter().any(|e|e.id==s.current_turn)).unwrap().player_id.clone();if let Some(e)=s.entities.iter().find(|e|e.id==s.current_turn){if e.ap==genetics::max_ap(&s,&e.id){since_response.insert(e.id.clone(),0);}}
 let(id,kind)=if policy==1&&owner=="own"{tactical_probe_choice(&s,&owner)}else{trial_practice::choose(&s,&owner).unwrap()};app.process_action(Envelope{sender_id:owner.clone(),message:GameMessage::Action(Action{entity_id:id.clone(),action_type:kind})},"cooperation");if app.matches.lock().unwrap().get("cooperation").is_some_and(|g|g.state.tick==s.tick){app.process_action(Envelope{sender_id:owner,message:GameMessage::Action(Action{entity_id:id,action_type:ActionType::EndTurn})},"cooperation");}action_count+=1;
 while let Ok(e)=rx.try_recv(){match e.message{GameMessage::GameState(after)=>{for u in &after.entities{let old=s.entities.iter().find(|e|e.id==u.id).unwrap();let damage=(old.hp-u.hp).max(0);let w=since_response.entry(u.id.clone()).or_default();*w+=damage;max_burst=max_burst.max(*w);if old.hp>0&&u.hp<=0&&*w>=s.combat_genes[&u.id].max_hp{full_kills+=1;}}},GameMessage::GameOver{winner_id,..}=>result=Some(if winner_id=="own"{0}else{1}),GameMessage::MatchDraw{..}=>result=Some(2),_=>{}}}if result.is_some(){break}}
 let outcome=result.expect("division match unbounded");let d=division-1;counts[policy][d][outcome]+=1;full_windows[policy][d][0]+=full_kills;full_windows[policy][d][1]=full_windows[policy][d][1].max(max_burst);full_windows[policy][d][2]+=action_count;paired[policy][loadout*4+schedule*2+starter][d]=outcome==0;
 }}}}}
 for policy in 0..2{for outcomes in paired[policy]{if outcomes[0]&&!outcomes[2]{reversals[policy]+=1}}println!("DIVISIONS policy{policy} (0conservative,1legal-oneply player): division1..3 [playerwin,enemywin,draw]={:?}; [fullHPkills,maxWindow,totalactions]={:?}; paired wins atdiv1butlossdiv3={}. Fixed32games per division, shared loadouts/schedule/starter; resource scale, not human difficulty.",counts[policy],full_windows[policy],reversals[policy]);}assert_eq!(counts.iter().flatten().flatten().sum::<i32>(),192);
}
#[test]fn balance_defense_and_escape_counterfactuals(){
 for hp in[80,100,120]{for enemy_power in[20.,30.]{let mut outcomes=vec![];for plan in 0..4{
 let app=fixture([0,1,2],[SkillType::FiloEstocada,SkillType::PlacaFortaleza,SkillType::OrbeSingularidad],[(1,1),(5,5),(1,2),(6,5),(5,6),(7,5)]);let mut rx=app.tx.subscribe();{let mut m=app.matches.lock().unwrap();let s=&mut m.get_mut("cooperation").unwrap().state;s.current_turn="own_unit2".into();for(n,e)in s.entities.iter_mut().enumerate(){let health=if n==1{hp}else{100};let power=if n>=3{enemy_power}else{20.};let g=genetics::CombatGenes::new(health,10.,power,30.,health as f64);e.hp=health;s.combat_genes.insert(e.id.clone(),g);}for t in &mut s.teams{for e in &mut t.entities{*e=s.entities.iter().find(|v|v.id==e.id).unwrap().clone()}}}
 if plan==1||plan==3{action(&app,"own_unit2",ActionType::SkillQ{target_id:"own_unit2".into()});}let retreat=if plan==2{4}else if plan==3{2}else{0};for step in 0..retreat{let(x,y)=[(4,5),(4,4),(3,4),(3,3)][step];action(&app,"own_unit2",ActionType::Move{x,y});}if snapshot(&app).current_turn=="own_unit2"{action(&app,"own_unit2",ActionType::EndTurn)}let mut last=snapshot(&app);let mut actions=0;
 for _ in 0..100{let Some(s)=app.matches.lock().unwrap().get("cooperation").map(|g|g.state.clone())else{break};last=s.clone();if s.current_turn=="own_unit2"{break}let owner=s.teams.iter().find(|t|t.entities.iter().any(|e|e.id==s.current_turn)).unwrap().player_id.clone();let(id,kind)=if owner=="own"{(s.current_turn.clone(),ActionType::EndTurn)}else{trial_practice::choose(&s,&owner).unwrap()};app.process_action(Envelope{sender_id:owner.clone(),message:GameMessage::Action(Action{entity_id:id.clone(),action_type:kind})},"cooperation");if app.matches.lock().unwrap().get("cooperation").is_some_and(|g|g.state.tick==s.tick){app.process_action(Envelope{sender_id:owner,message:GameMessage::Action(Action{entity_id:id,action_type:ActionType::EndTurn})},"cooperation");}while let Ok(e)=rx.try_recv(){if let GameMessage::GameState(s)=e.message{last=s}}actions+=1;if unit(&last,"own_unit2").hp<=0{break}}
 let u=unit(&last,"own_unit2");outcomes.push((plan,u.hp,u.x,u.y,actions));}
 println!("COUNTERPLAY hp{hp} enemyPower{enemy_power}: plan0wait,1defend,2retreat4,3defend+retreat2 => [plan,hp,x,y,rival-actions] {outcomes:?}. Same exposed position, legal actions, one response window; not universal best move.");assert!(outcomes[1].1>=outcomes[0].1);assert!(outcomes[2].1>=outcomes[0].1);
 }}
}

// Internal balance investigation: same exposed position under constrained options.
// This does not alter shipped policy or rules and is not a player build recipe.
#[test]fn balance_constrained_defense_escape_counterfactuals(){
 let mut rows=vec![];
 for scenario in 0..6{for hp in[80,100,120]{for enemy_power in[20.,30.]{for plan in 0..5{
  let app=fixture([0,1,2],[SkillType::FiloEstocada,SkillType::PlacaFortaleza,SkillType::OrbeSingularidad],[(1,1),(5,5),(1,2),(6,5),(5,6),(7,5)]);let mut rx=app.tx.subscribe();
  {let mut m=app.matches.lock().unwrap();let s=&mut m.get_mut("cooperation").unwrap().state;s.current_turn="own_unit2".into();
   for(n,e)in s.entities.iter_mut().enumerate(){let health=if n==1{hp}else{100};let g=genetics::CombatGenes::new(health,10.,if n>=3{enemy_power}else{20.},30.,health as f64);e.hp=health;e.ap=g.max_ap;s.combat_genes.insert(e.id.clone(),g);}
   if scenario==1{s.trial_walls=vec![trial_terrain::TrialWall{x:4,y:5,hp:30},trial_terrain::TrialWall{x:5,y:4,hp:30}];}
   if scenario==2{s.trial_pits=vec![(4,5),(5,4)];}
   if scenario==3{s.entities[1].skill_cooldowns.insert(SkillType::PlacaFortaleza,2);}
   if scenario==4{s.entities[0].x=4;s.entities[0].y=5;s.entities[2].x=5;s.entities[2].y=4;}
   if scenario==5{s.entities[0].x=4;s.entities[0].y=5;s.entities[2].x=4;s.entities[2].y=4;s.equipped_skills.insert("enemy_unit1".into(),SkillType::FiloTorbellino);}
   for t in &mut s.teams{for e in &mut t.entities{*e=s.entities.iter().find(|v|v.id==e.id).unwrap().clone()}}
  }
  let mut accepted=0;let mut rejected=0;
  if plan==1||plan==3{let tick=snapshot(&app).tick;action(&app,"own_unit2",ActionType::SkillQ{target_id:"own_unit2".into()});if snapshot(&app).tick>tick{accepted+=1}else{rejected+=1}}
  // A legal-route search, not a fixed arrow blindly sent into an obstacle.
  let budget=if plan==2{4}else if plan==3{2}else{0};let mut path=vec![];
  if budget>0{let s=snapshot(&app);let actor=unit(&s,"own_unit2");let mut queue=VecDeque::from([(actor.x,actor.y,Vec::<(i32,i32)>::new())]);let mut seen=std::collections::HashSet::from([(actor.x,actor.y)]);let danger=|x:i32,y:i32|s.entities.iter().filter(|e|e.hp>0&&e.id.starts_with("enemy")).map(|e|(e.x-x).abs()+(e.y-y).abs()).min().unwrap();let mut best=danger(actor.x,actor.y);
   while let Some((x,y,p))=queue.pop_front(){let value=danger(x,y);if value>best{best=value;path=p.clone()}if p.len()>=budget{continue}for(dx,dy)in[(-1,0),(0,-1),(1,0),(0,1)]{let(nx,ny)=(x+dx,y+dy);if !(0..12).contains(&nx)||!(0..10).contains(&ny)||s.entities.iter().any(|e|e.hp>0&&e.id!="own_unit2"&&e.x==nx&&e.y==ny)||s.trial_walls.iter().any(|w|w.hp>0&&w.x==nx&&w.y==ny)||s.trial_pits.contains(&(nx,ny))||!seen.insert((nx,ny)){continue}let mut next=p.clone();next.push((nx,ny));queue.push_back((nx,ny,next));}}
  }
  let escape_steps=path.len();for(x,y)in path{let tick=snapshot(&app).tick;action(&app,"own_unit2",ActionType::Move{x,y});if snapshot(&app).tick>tick{accepted+=1}else{rejected+=1}}
  if plan==4{for _ in 0..8{let s=snapshot(&app);if s.current_turn!="own_unit2"{break}let(id,kind)=tactical_probe_choice(&s,"own");let tick=s.tick;app.process_action(Envelope{sender_id:"own".into(),message:GameMessage::Action(Action{entity_id:id,action_type:kind})},"cooperation");if snapshot(&app).tick>tick{accepted+=1}else{rejected+=1;break}}}
  if snapshot(&app).current_turn=="own_unit2"{action(&app,"own_unit2",ActionType::EndTurn)}
  let mut last=snapshot(&app);let mut response=false;let mut terminal=false;let mut trace=vec![];let mut pit_causes=vec![];
  for _ in 0..100{let Some(s)=app.matches.lock().unwrap().get("cooperation").map(|g|g.state.clone())else{terminal=true;break};last=s.clone();if s.current_turn=="own_unit2"{response=true;break}let owner=s.teams.iter().find(|t|t.entities.iter().any(|e|e.id==s.current_turn)).unwrap().player_id.clone();let(id,kind)=if owner=="own"{(s.current_turn.clone(),ActionType::EndTurn)}else{trial_practice::choose(&s,&owner).unwrap()};let chosen=format!("{kind:?}");app.process_action(Envelope{sender_id:owner.clone(),message:GameMessage::Action(Action{entity_id:id.clone(),action_type:kind})},"cooperation");if app.matches.lock().unwrap().get("cooperation").is_some_and(|g|g.state.tick==s.tick){app.process_action(Envelope{sender_id:owner,message:GameMessage::Action(Action{entity_id:id.clone(),action_type:ActionType::EndTurn})},"cooperation");}while let Ok(e)=rx.try_recv(){match e.message{GameMessage::GameState(s)=>last=s,GameMessage::TerrainConsequence{entity_id,cause,..}=>pit_causes.push(format!("{entity_id}:{cause}")),_=>{}}}trace.push(serde_json::json!({"actor":id,"action":chosen,"target_hp":unit(&last,"own_unit2").hp,"position":[unit(&last,"own_unit2").x,unit(&last,"own_unit2").y]}));if unit(&last,"own_unit2").hp<=0{break}}
  assert!(response||terminal||unit(&last,"own_unit2").hp<=0,"observation capped before response");consistent(&last);
  rows.push(serde_json::json!({"scenario":scenario,"hp":hp,"power_gene":enemy_power,"plan":plan,"accepted_preparation_actions":accepted,"rejected_preparation_actions":rejected,"escape_steps":escape_steps,"target_hp":unit(&last,"own_unit2").hp.max(0),"allied_hp":last.entities.iter().filter(|e|e.id.starts_with("own")).map(|e|e.hp.max(0)).sum::<i32>(),"returned_to_target":response,"terminal":terminal,"tick":last.tick,"pit_causes":pit_causes,"trace":trace}));
 }}}}
 assert_eq!(rows.len(),180);
 for r in &rows{let scenario=r["scenario"].as_i64().unwrap();let plan=r["plan"].as_i64().unwrap();if scenario==1||scenario==2||scenario==4{assert_eq!(r["escape_steps"],0);}if scenario==3&&(plan==1||plan==3){assert_eq!(r["rejected_preparation_actions"],1);}if scenario==2&&plan<4{assert_eq!(r["target_hp"],0);assert!(r["pit_causes"].as_array().unwrap().iter().any(|v|v.as_str()==Some("own_unit2:displacement")));}}
 println!("CONSTRAINED_RESPONSE_JSON={}",serde_json::to_string(&rows).unwrap());
}

// Research helpers, test-only. All transitions run the authoritative handler.
thread_local!{static RESPONSE_STEP_CACHE:std::cell::RefCell<HashMap<String,Option<GameState>>>=std::cell::RefCell::new(HashMap::new());static RESPONSE_CACHE_STATS:std::cell::Cell<(usize,usize)>=const{std::cell::Cell::new((0,0))};}
fn response_probe_cache_reset(){RESPONSE_STEP_CACHE.with(|c|c.borrow_mut().clear());RESPONSE_CACHE_STATS.with(|c|c.set((0,0)));}
fn response_probe_step(s:&GameState,owner:&str,kind:ActionType)->Option<GameState>{
 let key=format!("{}|{owner}|{kind:?}",serde_json::to_string(s).unwrap());
 if let Some(value)=RESPONSE_STEP_CACHE.with(|c|c.borrow().get(&key).cloned()){RESPONSE_CACHE_STATS.with(|c|{let(h,m)=c.get();c.set((h+1,m))});return value}
 RESPONSE_CACHE_STATS.with(|c|{let(h,m)=c.get();c.set((h,m+1))});let value=response_probe_step_uncached(s,owner,kind);RESPONSE_STEP_CACHE.with(|c|{let mut c=c.borrow_mut();if c.len()>=4096{c.clear()}c.insert(key,value.clone());});value
}
fn response_probe_step_uncached(s:&GameState,owner:&str,kind:ActionType)->Option<GameState>{
 let app=fixture([0,1,2],[SkillType::FiloEstocada,SkillType::PlacaFortaleza,SkillType::OrbeSingularidad],[(2,2),(3,2),(2,3),(9,7),(8,7),(9,6)]);app.matches.lock().unwrap().get_mut("cooperation").unwrap().state=s.clone();let mut rx=app.tx.subscribe();app.process_action(Envelope{sender_id:owner.into(),message:GameMessage::Action(Action{entity_id:s.current_turn.clone(),action_type:kind})},"cooperation");let mut result=None;while let Ok(e)=rx.try_recv(){if let GameMessage::GameState(after)=e.message{if after.tick>s.tick{result=Some(after)}}}result
}
fn response_probe_window(mut s:GameState,target:&str)->Option<GameState>{
 // Yield the rest of this activation, then play one actual opposing response.
 let mut yielded=false;
 for _ in 0..100{
  let actor=s.entities.iter().find(|e|e.id==s.current_turn)?;if actor.id==target&&yielded{return Some(s)}if unit(&s,target).hp<=0&&yielded&&s.current_turn.starts_with("own"){return Some(s)}
  let owner=s.teams.iter().find(|t|t.entities.iter().any(|e|e.id==actor.id))?.player_id.as_str();let kind=if owner=="own"{ActionType::EndTurn}else{trial_practice::choose(&s,owner)?.1};let next=response_probe_step(&s,owner,kind).or_else(||response_probe_step(&s,owner,ActionType::EndTurn))?;s=next;yielded=true;
 }None
}
fn response_probe_value(s:&GameState)->i32{
 let mut value=0;for u in &s.entities{let sign=if u.id.starts_with("own"){1}else{-1};value+=sign*(u.hp.max(0)+if u.hp>0{60}else{0});}value
}
fn response_probe_actions(s:&GameState)->Vec<ActionType>{
 let actor=unit(s,&s.current_turn);let mut options=vec![ActionType::EndTurn];for e in s.entities.iter().filter(|e|e.hp>0){options.push(ActionType::Attack{target_id:e.id.clone()});options.push(ActionType::SkillQ{target_id:e.id.clone()});options.push(ActionType::SkillE{target_id:e.id.clone()});}for distance in 1..=genetics::movement(s,&actor.id) as i32{for(dx,dy)in[(1,0),(-1,0),(0,1),(0,-1)]{options.push(ActionType::Move{x:actor.x+dx*distance,y:actor.y+dy*distance});}}options
}
fn response_probe_search(start:&GameState,width:usize,depth:usize)->(Vec<ActionType>,GameState,usize,usize){
 let target=start.current_turn.clone();let base=response_probe_window(start.clone(),&target).expect("baseline response must finish");let mut best=(vec![],base);let mut beam=vec![(start.clone(),Vec::<ActionType>::new())];let mut expanded=0;let mut capped=0;
 for _ in 0..depth{let mut next=vec![];for(s,path)in beam{if s.current_turn!=target{continue}for action in response_probe_actions(&s){let Some(after)=response_probe_step(&s,"own",action.clone())else{continue};expanded+=1;let mut path=path.clone();path.push(action);let observed=if after.current_turn==target{response_probe_window(after.clone(),&target)}else{
  // Already yielded by spending the final AP or EndTurn: do not skip next activation.
  let mut at=after.clone();let mut found=None;for _ in 0..100{if at.current_turn==target||(unit(&at,&target).hp<=0&&at.current_turn.starts_with("own")){found=Some(at);break}let owner=at.teams.iter().find(|t|t.entities.iter().any(|e|e.id==at.current_turn)).unwrap().player_id.as_str();let kind=if owner=="own"{ActionType::EndTurn}else{trial_practice::choose(&at,owner).unwrap().1};let Some(n)=response_probe_step(&at,owner,kind).or_else(||response_probe_step(&at,owner,ActionType::EndTurn))else{break};at=n;}found
  };let Some(observed)=observed else{capped+=1;continue};let score=response_probe_value(&observed);if score>response_probe_value(&best.1){best=(path.clone(),observed)}if after.current_turn==target{next.push((score,after,path))}}}next.sort_by(|a,b|b.0.cmp(&a.0));next.truncate(width);beam=next.into_iter().map(|(_,s,p)|(s,p)).collect();if beam.is_empty(){break}}
 (best.0,best.1,expanded,capped)
}
#[test]fn balance_response_aware_bounded_adversary_counterexamples(){
 let mut rows=vec![];
 for scenario in 0..6{for power in[20.,30.]{
  let app=fixture([0,1,2],[SkillType::FiloEstocada,SkillType::PlacaFortaleza,SkillType::OrbeSingularidad],[(1,1),(5,5),(1,2),(6,5),(5,6),(7,5)]);
  {let mut m=app.matches.lock().unwrap();let s=&mut m.get_mut("cooperation").unwrap().state;s.current_turn="own_unit2".into();s.current_team_id=s.teams[0].id.clone();for(n,e)in s.entities.iter_mut().enumerate(){let g=genetics::CombatGenes::new(100,10.,if n>=3{power}else{20.},30.,100.);e.ap=g.max_ap;s.combat_genes.insert(e.id.clone(),g);}if scenario==1{s.trial_walls=vec![trial_terrain::TrialWall{x:4,y:5,hp:30},trial_terrain::TrialWall{x:5,y:4,hp:30}];}if scenario==2{s.trial_pits=vec![(4,5),(5,4)];}if scenario==3{s.entities[1].skill_cooldowns.insert(SkillType::PlacaFortaleza,2);}if scenario==4{s.entities[0].x=4;s.entities[0].y=5;s.entities[2].x=5;s.entities[2].y=4;}if scenario==5{s.entities[0].x=4;s.entities[0].y=5;s.entities[2].x=4;s.entities[2].y=4;s.equipped_skills.insert("enemy_unit1".into(),SkillType::FiloTorbellino);}for t in &mut s.teams{for e in &mut t.entities{*e=s.entities.iter().find(|v|v.id==e.id).unwrap().clone()}}}
  let s=snapshot(&app);let baseline=response_probe_window(s.clone(),"own_unit2").unwrap();let(path,after,expanded,capped)=response_probe_search(&s,12,4);consistent(&after);assert!(response_probe_value(&after)>=response_probe_value(&baseline));if scenario==1||scenario==4{assert!(unit(&after,"own_unit2").hp>0,"bounded search missed the known defense counterexample")};assert_eq!(capped,0);
  rows.push(serde_json::json!({"scenario":scenario,"power_gene":power,"baseline_target_hp":unit(&baseline,"own_unit2").hp.max(0),"chosen_target_hp":unit(&after,"own_unit2").hp.max(0),"baseline_team_hp":baseline.entities.iter().filter(|e|e.id.starts_with("own")).map(|e|e.hp.max(0)).sum::<i32>(),"chosen_team_hp":after.entities.iter().filter(|e|e.id.starts_with("own")).map(|e|e.hp.max(0)).sum::<i32>(),"baseline_value":response_probe_value(&baseline),"chosen_value":response_probe_value(&after),"path":path.iter().map(|a|format!("{a:?}")).collect::<Vec<_>>(),"legal_expansions":expanded,"response_caps":capped,"beam_width":12,"depth_limit":4}));
 }}println!("RESPONSE_AWARE_JSON={}",serde_json::to_string(&rows).unwrap());assert_eq!(rows.len(),12);
}
#[test]fn balance_response_aware_standard_contact_windows(){
 let opts=|mask:usize|[if mask&1==0{SkillType::FiloEstocada}else{SkillType::FiloTorbellino},if mask&2==0{SkillType::PlacaFortaleza}else{SkillType::PlacaPulso},if mask&4==0{SkillType::OrbeSingularidad}else{SkillType::OrbeTeleport}];let mut rows=vec![];
 for mask in 0..8{for starter in 0..2{let app=fixture([0,1,2],opts(mask),[(2,2),(3,2),(2,3),(9,7),(8,7),(9,6)]);let mut s=snapshot(&app);for e in &mut s.entities{let g=genetics::CombatGenes::new(100,10.,20.,30.,100.);e.ap=g.max_ap;s.combat_genes.insert(e.id.clone(),g);}if starter==1{s.current_turn="enemy_unit1".into();s.current_team_id=s.teams[1].id.clone();}
 let mut found=None;for _ in 0..200{let owner=s.teams.iter().find(|t|t.entities.iter().any(|e|e.id==s.current_turn)).unwrap().player_id.clone();let u=unit(&s,&s.current_turn);let near=s.entities.iter().filter(|e|e.hp>0&&e.id.starts_with("enemy")).map(|e|(e.x-u.x).abs()+(e.y-u.y).abs()).min().unwrap();if owner=="own"&&u.ap==genetics::max_ap(&s,&u.id)&&near<=3{found=Some(s);break}let(_,kind)=trial_practice::choose(&s,&owner).unwrap();s=response_probe_step(&s,&owner,kind).or_else(||response_probe_step(&s,&owner,ActionType::EndTurn)).expect("contact approach must advance");}
 let s=found.expect("no standard contact state within cap");let target=s.current_turn.clone();let baseline=response_probe_window(s.clone(),&target).unwrap();let mut immediate=s.clone();for _ in 0..8{if immediate.current_turn!=target{break}let(_,kind)=tactical_probe_choice(&immediate,"own");immediate=response_probe_step(&immediate,"own",kind).unwrap();}let immediate=response_probe_window(immediate,&target).unwrap();let(path,after,expanded,capped)=response_probe_search(&s,12,4);assert_eq!(capped,0);assert!(response_probe_value(&after)>=response_probe_value(&baseline));consistent(&after);
 rows.push(serde_json::json!({"mask":mask,"starter":starter,"contact_tick":s.tick,"target":target,"baseline_target_hp":unit(&baseline,&s.current_turn).hp.max(0),"chosen_target_hp":unit(&after,&s.current_turn).hp.max(0),"oneply_value":response_probe_value(&immediate),"oneply_target_hp":unit(&immediate,&s.current_turn).hp.max(0),"baseline_value":response_probe_value(&baseline),"chosen_value":response_probe_value(&after),"path":path.iter().map(|a|format!("{a:?}")).collect::<Vec<_>>(),"legal_expansions":expanded,"response_caps":capped}));
 }}assert_eq!(rows.len(),16);println!("STANDARD_RESPONSE_JSON={}",serde_json::to_string(&rows).unwrap());
}
fn response_probe_swap_id(id:&str)->String{if id=="own"{"enemy".into()}else if id=="enemy"{"own".into()}else if let Some(rest)=id.strip_prefix("own_"){format!("enemy_{rest}")}else if let Some(rest)=id.strip_prefix("enemy_"){format!("own_{rest}")}else{id.into()}}
fn response_probe_swap_sides(s:&GameState)->GameState{
 fn walk(v:&mut serde_json::Value){match v{serde_json::Value::String(t)=>*t=response_probe_swap_id(t),serde_json::Value::Array(a)=>for x in a{walk(x)},serde_json::Value::Object(o)=>{let old=std::mem::take(o);for(k,mut v)in old{walk(&mut v);o.insert(response_probe_swap_id(&k),v);}},_=>{}}}
 let mut value=serde_json::to_value(s).unwrap();walk(&mut value);serde_json::from_value(value).unwrap()
}
#[test]fn balance_response_aware_complete_match_pairs(){
 // Budget declared before execution: 32 matches, at most 610 accepted ticks each,
 // width 8/depth 4 per planning point, <=160 planning calls per match.
 let opts=|mask:usize|[if mask&1==0{SkillType::FiloEstocada}else{SkillType::FiloTorbellino},if mask&2==0{SkillType::PlacaFortaleza}else{SkillType::PlacaPulso},if mask&4==0{SkillType::OrbeSingularidad}else{SkillType::OrbeTeleport}];let mut rows=vec![];
 let part=std::env::var("MEOW_PAIR_PART").ok(); // optional partition "<policy_position><pair>" (00,01,10,11): 8 matches each, union = the 32
for policy_position in 0..2{for pair in 0..2{for search_side in 0..2{for starter in 0..2{for mirror in 0..2{
 if part.as_deref().is_some_and(|p|p!=format!("{policy_position}{pair}")){continue}
 let(mut own,mut enemy)=(opts(if pair==0{0}else{5}),opts(if pair==0{2}else{7}));if search_side==1{std::mem::swap(&mut own,&mut enemy)}
 let app=fixture([0,1,2],own,[(2,2),(3,2),(2,3),(9,7),(8,7),(9,6)]);let mut rx=app.tx.subscribe();{let mut m=app.matches.lock().unwrap();let s=&mut m.get_mut("cooperation").unwrap().state;for(n,e)in s.entities.iter_mut().enumerate(){let g=genetics::CombatGenes::new(100,10.,20.,30.,100.);e.ap=g.max_ap;s.combat_genes.insert(e.id.clone(),g);if n>=3{s.equipped_skills.insert(e.id.clone(),enemy[n-3]);}if mirror==1{e.x=11-e.x;e.y=9-e.y;}}if starter==1{s.current_turn="enemy_unit1".into();s.current_team_id=s.teams[1].id.clone();}for t in &mut s.teams{for e in &mut t.entities{*e=s.entities.iter().find(|v|v.id==e.id).unwrap().clone()}}}
 let mut result=None;let mut planned=VecDeque::new();let mut plan_actor=String::new();let mut calls=0;let mut expanded=0;let mut response_caps=0;let mut trace=vec![];
 for _ in 0..610{let Some(s)=app.matches.lock().unwrap().get("cooperation").map(|g|g.state.clone())else{break};let owner=s.teams.iter().find(|t|t.entities.iter().any(|e|e.id==s.current_turn)).unwrap().player_id.clone();let kind=if owner==if policy_position==0{"own"}else{"enemy"}{if plan_actor!=s.current_turn||planned.is_empty(){if calls>=160{break}let normalized=if policy_position==0{s.clone()}else{response_probe_swap_sides(&s)};let(path,_,n,caps)=response_probe_search(&normalized,8,4);let path=if policy_position==0{path}else{path.into_iter().map(|a|match a{ActionType::Attack{target_id}=>ActionType::Attack{target_id:response_probe_swap_id(&target_id)},ActionType::SkillQ{target_id}=>ActionType::SkillQ{target_id:response_probe_swap_id(&target_id)},ActionType::SkillE{target_id}=>ActionType::SkillE{target_id:response_probe_swap_id(&target_id)},other=>other}).collect()};calls+=1;expanded+=n;response_caps+=caps;plan_actor=s.current_turn.clone();planned=path.into();}planned.pop_front().unwrap_or(ActionType::EndTurn)}else{trial_practice::choose(&s,&owner).unwrap().1};let display=format!("{kind:?}");app.process_action(Envelope{sender_id:owner.clone(),message:GameMessage::Action(Action{entity_id:s.current_turn.clone(),action_type:kind})},"cooperation");if app.matches.lock().unwrap().get("cooperation").is_some_and(|g|g.state.tick==s.tick){app.process_action(Envelope{sender_id:owner,message:GameMessage::Action(Action{entity_id:s.current_turn.clone(),action_type:ActionType::EndTurn})},"cooperation");planned.clear();}
 while let Ok(e)=rx.try_recv(){match e.message{GameMessage::GameOver{winner_id,..}=>result=Some(winner_id),GameMessage::MatchDraw{..}=>result=Some("draw".into()),_=>{}}}trace.push(serde_json::json!({"tick_before":s.tick,"actor":s.current_turn,"action":display}));if result.is_some(){break}}
 rows.push(serde_json::json!({"search_owner":if policy_position==0{"own"}else{"enemy"},"pair":pair,"search_loadout_swapped":search_side,"starter":starter,"mirror":mirror,"result":result,"planning_calls":calls,"legal_expansions":expanded,"response_caps":response_caps,"trace":trace}));
 }}}}}assert_eq!(rows.len(),if part.is_some(){8}else{32});println!("COMPLETE_RESPONSE_JSON={}",serde_json::to_string(&rows).unwrap());
}

#[test]
#[ignore="bounded expensive policy-transfer research; execute explicitly"]
fn balance_response_aware_policy_transfer_pairs(){
 // Revised bounded transfer: 8 matches, width6/depth3, no mirror sample., at most 610 accepted ticks each,
 // width 8/depth 4 per planning point, <=160 planning calls per match.
 let opts=|mask:usize|[if mask&1==0{SkillType::FiloEstocada}else{SkillType::FiloTorbellino},if mask&2==0{SkillType::PlacaFortaleza}else{SkillType::PlacaPulso},if mask&4==0{SkillType::OrbeSingularidad}else{SkillType::OrbeTeleport}];response_probe_cache_reset();let mut rows=vec![];let deadline=std::time::Instant::now()+std::time::Duration::from_secs(35);
 for opponent_policy in 0..2{for policy_position in 0..2{for pair in 0..1{for search_side in 0..1{for starter in 0..2{for mirror in 0..1{
 let(mut own,mut enemy)=(opts(if pair==0{0}else{5}),opts(if pair==0{2}else{7}));if search_side==1{std::mem::swap(&mut own,&mut enemy)}
 let app=fixture([0,1,2],own,[(2,2),(3,2),(2,3),(9,7),(8,7),(9,6)]);let mut rx=app.tx.subscribe();{let mut m=app.matches.lock().unwrap();let s=&mut m.get_mut("cooperation").unwrap().state;for(n,e)in s.entities.iter_mut().enumerate(){let g=genetics::CombatGenes::new(100,10.,20.,30.,100.);e.ap=g.max_ap;s.combat_genes.insert(e.id.clone(),g);if n>=3{s.equipped_skills.insert(e.id.clone(),enemy[n-3]);}if mirror==1{e.x=11-e.x;e.y=9-e.y;}}if starter==1{s.current_turn="enemy_unit1".into();s.current_team_id=s.teams[1].id.clone();}for t in &mut s.teams{for e in &mut t.entities{*e=s.entities.iter().find(|v|v.id==e.id).unwrap().clone()}}}
 let mut result=None;let mut planned=VecDeque::new();let mut plan_actor=String::new();let mut calls=0;let mut expanded=0;let mut response_caps=0;let mut trace=vec![];let mut repetitions:HashMap<String,usize>=HashMap::new();let mut hp_changes=0;let mut previous_hp=600;
 for _ in 0..610{if std::time::Instant::now()>=deadline{break}let Some(s)=app.matches.lock().unwrap().get("cooperation").map(|g|g.state.clone())else{break};let owner=s.teams.iter().find(|t|t.entities.iter().any(|e|e.id==s.current_turn)).unwrap().player_id.clone();let kind=if owner==if policy_position==0{"own"}else{"enemy"}{if plan_actor!=s.current_turn||planned.is_empty(){if calls>=160{break}let normalized=if policy_position==0{s.clone()}else{response_probe_swap_sides(&s)};let(path,_,n,caps)=response_probe_search(&normalized,6,3);let path=if policy_position==0{path}else{path.into_iter().map(|a|match a{ActionType::Attack{target_id}=>ActionType::Attack{target_id:response_probe_swap_id(&target_id)},ActionType::SkillQ{target_id}=>ActionType::SkillQ{target_id:response_probe_swap_id(&target_id)},ActionType::SkillE{target_id}=>ActionType::SkillE{target_id:response_probe_swap_id(&target_id)},other=>other}).collect()};calls+=1;expanded+=n;response_caps+=caps;plan_actor=s.current_turn.clone();planned=path.into();}planned.pop_front().unwrap_or(ActionType::EndTurn)}else if opponent_policy==0{tactical_probe_choice(&s,&owner).1}else{let normalized=if owner=="own"{s.clone()}else{response_probe_swap_sides(&s)};let(path,_,n,caps)=response_probe_search(&normalized,6,3);expanded+=n;response_caps+=caps;let selected=path.into_iter().next().unwrap_or(ActionType::EndTurn);if owner=="own"{selected}else{match selected{ActionType::Attack{target_id}=>ActionType::Attack{target_id:response_probe_swap_id(&target_id)},ActionType::SkillQ{target_id}=>ActionType::SkillQ{target_id:response_probe_swap_id(&target_id)},ActionType::SkillE{target_id}=>ActionType::SkillE{target_id:response_probe_swap_id(&target_id)},other=>other}}};let material=s.entities.iter().map(|e|e.hp.max(0)).sum::<i32>();if material!=previous_hp{hp_changes+=1;previous_hp=material;}let mut state_without_tick=s.clone();state_without_tick.tick=0;*repetitions.entry(serde_json::to_string(&state_without_tick).unwrap()).or_default()+=1;let display=format!("{kind:?}");app.process_action(Envelope{sender_id:owner.clone(),message:GameMessage::Action(Action{entity_id:s.current_turn.clone(),action_type:kind})},"cooperation");if app.matches.lock().unwrap().get("cooperation").is_some_and(|g|g.state.tick==s.tick){app.process_action(Envelope{sender_id:owner,message:GameMessage::Action(Action{entity_id:s.current_turn.clone(),action_type:ActionType::EndTurn})},"cooperation");planned.clear();}
 while let Ok(e)=rx.try_recv(){match e.message{GameMessage::GameOver{winner_id,..}=>result=Some(winner_id),GameMessage::MatchDraw{..}=>result=Some("draw".into()),_=>{}}}trace.push(serde_json::json!({"tick_before":s.tick,"actor":s.current_turn,"action":display}));if result.is_some(){break}}
 let row=serde_json::json!({"opponent_policy":opponent_policy,"search_owner":if policy_position==0{"own"}else{"enemy"},"pair":pair,"search_loadout_swapped":search_side,"starter":starter,"mirror":mirror,"result":result,"planning_calls":calls,"legal_expansions":expanded,"response_caps":response_caps,"trace":trace,"distinct_states_without_tick":repetitions.len(),"max_repeated_state":repetitions.values().copied().max().unwrap_or(0),"hp_change_steps":hp_changes,"cache_stats":RESPONSE_CACHE_STATS.with(|c|c.get())});println!("TRANSFER_MATCH_JSON={row}");rows.push(row);
 }}}}}}assert_eq!(rows.len(),8);println!("TRANSFER_RESPONSE_JSON={}",serde_json::to_string(&rows).unwrap());
}
#[test]fn response_search_plateau_and_cache_are_measurement_limits(){
 response_probe_cache_reset();let app=fixture([0,1,2],[SkillType::FiloEstocada,SkillType::PlacaFortaleza,SkillType::OrbeSingularidad],[(2,2),(3,2),(2,3),(9,7),(8,7),(9,6)]);let s=snapshot(&app);let action=ActionType::Move{x:3,y:2};assert!(response_probe_step_uncached(&s,"own",action.clone()).is_none());let action=ActionType::Move{x:2,y:1};let a=response_probe_step_uncached(&s,"own",action.clone()).unwrap();let b=response_probe_step(&s,"own",action.clone()).unwrap();let c=response_probe_step(&s,"own",action).unwrap();assert_eq!(serde_json::to_value(a).unwrap(),serde_json::to_value(&b).unwrap());assert_eq!(serde_json::to_value(&b).unwrap(),serde_json::to_value(c).unwrap());assert!(RESPONSE_CACHE_STATS.with(|c|c.get().0)>0);
 let(path,after,_,caps)=response_probe_search(&s,6,3);assert!(path.is_empty(),"current strict material tie rule should expose the plateau, not hide it");assert_eq!(caps,0);assert_eq!(response_probe_value(&after),response_probe_value(&s));let moved=response_probe_step(&s,"own",ActionType::Move{x:2,y:1}).unwrap();assert_eq!(response_probe_value(&response_probe_window(moved,"own_unit1").unwrap()),response_probe_value(&after));println!("PLATEAU: legal move and wait have equal short-horizon material. Strict improvement retains empty path/EndTurn. Self-play passing is an evaluation/tie artifact, not demonstrated optimal play.");
}

#[test]fn skill_log_records_status_effect_gained_by_the_use(){
 let positions=[(4,4),(2,6),(3,3),(6,3),(10,7),(9,8)];let skills=[SkillType::FiloEstocada,SkillType::PlacaFortaleza,SkillType::OrbeSingularidad];
 let app=fixture([1,0,2],skills,positions);
 action(&app,"own_unit2",ActionType::SkillQ{target_id:"own_unit2".into()});
 let after=snapshot(&app);assert_eq!(after.skill_log.len(),1,"Fortaleza use must be recorded");let ev=&after.skill_log[0];
 assert_eq!(ev.changes.len(),1);let c=&ev.changes[0];assert_eq!(c.entity_id,"own_unit2");assert_eq!(c.hp_before,c.hp_after);assert_eq!(c.from,c.to);
 assert!(c.buffs_before.is_empty());assert_eq!(c.buffs_after,unit(&after,"own_unit2").buffs);assert!(!c.buffs_after.is_empty());
 let json=serde_json::to_value(&after).unwrap();assert!(json["skill_log"][0]["changes"][0].get("buffs_after").is_some());
 // A saved event from before this field existed still loads.
 let mut old=json.clone();old["skill_log"][0]["changes"][0].as_object_mut().unwrap().remove("buffs_after");old["skill_log"][0]["changes"][0].as_object_mut().unwrap().remove("buffs_before");
 let back:GameState=serde_json::from_value(old).unwrap();assert!(back.skill_log[0].changes[0].buffs_after.is_empty());
}
#[test]fn skill_log_records_observed_changes_only_for_successful_uses(){
 let positions=[(4,4),(2,6),(3,3),(6,3),(10,7),(9,8)];let skills=[SkillType::FiloEstocada,SkillType::PlacaFortaleza,SkillType::OrbeSingularidad];
 let app=fixture([2,0,1],skills,positions);
 assert!(snapshot(&app).skill_log.is_empty());
 // Not this unit's turn: rejected, nothing recorded.
 action(&app,"own_unit1",ActionType::SkillQ{target_id:"enemy_unit1".into()});assert!(snapshot(&app).skill_log.is_empty());
 let before=snapshot(&app);let (hp0,x0,y0)={let e=unit(&before,"enemy_unit1");(e.hp,e.x,e.y)};
 action(&app,"own_unit3",ActionType::SkillQ{target_id:"enemy_unit1".into()});
 let after=snapshot(&app);assert_eq!(after.skill_log.len(),1);let ev=&after.skill_log[0];
 assert_eq!((ev.caster_id.as_str(),ev.skill,ev.target_id.as_str()),("own_unit3",SkillType::OrbeSingularidad,"enemy_unit1"));
 let e=unit(&after,"enemy_unit1");
 assert_eq!(ev.changes,vec![crate::skills::SkillChange{entity_id:"enemy_unit1".into(),hp_before:hp0,hp_after:e.hp,from:(x0,y0),to:(e.x,e.y),..Default::default()}]);
 assert!(e.hp<hp0&&(e.x,e.y)!=(x0,y0));
 // Every logged change matches the committed state; entities with no change are absent.
 for c in &ev.changes{let u=unit(&after,&c.entity_id);assert_eq!((u.hp,(u.x,u.y)),(c.hp_after,c.to));}
}
#[test]fn skill_log_is_compatible_with_saved_states_and_persists_in_json(){
 let positions=[(4,4),(2,6),(3,3),(6,3),(10,7),(9,8)];let skills=[SkillType::FiloEstocada,SkillType::PlacaFortaleza,SkillType::OrbeSingularidad];
 let app=fixture([2,0,1],skills,positions);
 let empty=serde_json::to_value(snapshot(&app)).unwrap();assert!(empty.get("skill_log").is_none(),"empty log keeps the previous saved shape");
 let old:GameState=serde_json::from_value(empty).unwrap();assert!(old.skill_log.is_empty());
 action(&app,"own_unit3",ActionType::SkillQ{target_id:"enemy_unit1".into()});
 let json=serde_json::to_value(snapshot(&app)).unwrap();let back:GameState=serde_json::from_value(json).unwrap();
 assert_eq!(back.skill_log,snapshot(&app).skill_log);assert_eq!(back.skill_log.len(),1);
}

#[test]fn rules_version_is_original_by_default_and_old_states_serialize_unchanged(){
 let app=fixture([1,0,2],[SkillType::FiloEstocada,SkillType::PlacaFortaleza,SkillType::OrbeSingularidad],[(4,4),(2,6),(3,3),(6,3),(10,7),(9,8)]);let st=snapshot(&app);assert_eq!(st.rules_version,crate::skills::ORIGINAL_RULES);
 let json=serde_json::to_value(&st).unwrap();assert!(json.get("rules_version").is_none(),"original rules must not change the saved bytes");
 let back:GameState=serde_json::from_value(json.clone()).unwrap();assert_eq!(serde_json::to_value(&back).unwrap(),json);
 let mut newer=json.clone();newer["rules_version"]=serde_json::json!(1);let n:GameState=serde_json::from_value(newer).unwrap();assert_eq!(n.rules_version,1);assert_eq!(serde_json::to_value(&n).unwrap()["rules_version"],1);
}

#[test]fn diamond_edges_trade_damage_dealt_for_damage_taken_and_only_when_snapshotted(){
 let app=fixture([0,1,2],[SkillType::FiloEstocada,SkillType::PlacaFortaleza,SkillType::OrbeSingularidad],[(4,4),(2,2),(2,3),(5,4),(8,7),(9,6)]);
 let mut s=snapshot(&app);
 s.combat_genes.insert("own_unit1".into(),genetics::CombatGenes::new(100,10.,20.,30.,100.));
 s.combat_genes.insert("enemy_unit1".into(),genetics::CombatGenes::new(100,10.,20.,30.,100.));
 let(d0,t0)=(genetics::damage(&s,"own_unit1",40),genetics::defend(&s,"own_unit1",40));
 // No mutation: nothing changes, so every unit born before this rule resolves as before.
 assert_eq!(serde_json::to_value(&s.combat_genes["own_unit1"]).unwrap().get("mutation"),None);
 s.combat_genes.insert("own_unit1".into(),genetics::CombatGenes::new(100,10.,20.,30.,100.).with_mutation(Some(models::Mutation::AristasDeDiamante)));
 let(d1,t1)=(genetics::damage(&s,"own_unit1",40),genetics::defend(&s,"own_unit1",40));
 assert!(d1>d0,"edges hit harder: {d0} -> {d1}");assert!(t1>t0,"edges take more: {t0} -> {t1}");
 assert_eq!((d1-d0,t1-t0),(4,4),"+10 power points and 10% more damage on 40");
 // Only the mutated unit is affected.
 assert_eq!((genetics::damage(&s,"enemy_unit1",40),genetics::defend(&s,"enemy_unit1",40)),(d0,t0));
 // The 130 power cap still holds.
 s.combat_genes.insert("own_unit1".into(),genetics::CombatGenes{power_percent:125,..genetics::CombatGenes::new(100,10.,20.,30.,100.)}.with_mutation(Some(models::Mutation::AristasDeDiamante)));
 assert!(genetics::damage(&s,"own_unit1",100)<=130);
 // Old snapshots (no mutation field) still load.
 let j=serde_json::to_value(&s.combat_genes["enemy_unit1"]).unwrap();let back:genetics::CombatGenes=serde_json::from_value(j).unwrap();assert_eq!(back.mutation,None);
}
#[test]fn mutation_inheritance_rule_is_bounded_and_uses_carrier_parents(){
 use models::Mutation::*;
 assert_eq!((0..=255u8).filter(|r|club::inherit_mutation(&[],*r,0).is_some()).count(),32);
 assert_eq!((0..=255u8).filter(|r|club::inherit_mutation(&[AristasDeDiamante],*r,0).is_some()).count(),128);
 assert_eq!((0..=255u8).filter(|r|club::inherit_mutation(&[AristasDeDiamante,Superconductor],*r,7).is_some()).count(),128);
 // A carrier passes its own mutation, never another one.
 assert!((0..=255u8).all(|p|club::inherit_mutation(&[Superconductor],0,p)==Some(Superconductor)));
 assert!((0..=255u8).all(|p|club::inherit_mutation(&[AristasDeDiamante],0,p)==Some(AristasDeDiamante)));
 // Two different carriers can give either, and only those two.
 let both:std::collections::HashSet<_>=(0..=255u8).filter_map(|p|club::inherit_mutation(&[AristasDeDiamante,Superconductor],0,p).map(|m|format!("{m:?}"))).collect();assert_eq!(both.len(),2);
 // A birth without carriers can produce either known mutation.
 let fresh:std::collections::HashSet<_>=(0..=255u8).filter_map(|p|club::inherit_mutation(&[],0,p).map(|m|format!("{m:?}"))).collect();assert_eq!(fresh.len(),2);
}
#[test]fn superconductor_adds_one_square_capped_at_three_and_costs_defense(){
 let app=fixture([0,1,2],[SkillType::FiloEstocada,SkillType::PlacaFortaleza,SkillType::OrbeSingularidad],[(4,4),(2,2),(2,3),(5,4),(8,7),(9,6)]);
 let mut s=snapshot(&app);
 let slow=genetics::CombatGenes::new(100,10.,20.,30.,100.);
 s.combat_genes.insert("a".into(),slow.clone().with_mutation(Some(models::Mutation::Superconductor)));
 s.combat_genes.insert("b".into(),slow.clone());
 s.combat_genes.insert("c".into(),genetics::CombatGenes::new(100,30.,20.,30.,100.).with_mutation(Some(models::Mutation::Superconductor)));
 assert_eq!((genetics::movement(&s,"a"),genetics::movement(&s,"b"),genetics::movement(&s,"c")),(2,1,3));
 assert_eq!(genetics::defend(&s,"b",40),40);
 assert_eq!(genetics::defend(&s,"a",40),44);
 assert_eq!(genetics::damage(&s,"a",40),genetics::damage(&s,"b",40));
}
