#[cfg(test)]
mod tests {
    use super::super::*;
    use crate::messages::Action;
    fn setup() -> (AppState, broadcast::Receiver<Envelope>, String) {
        let (tx, rx) = broadcast::channel(100);
        let state = AppState {connections:Mutex::new(HashMap::new()),tx, matches: Mutex::new(HashMap::new()), bot_matches: Mutex::new(HashMap::new()), matchmaker: Mutex::new(Matchmaker {enrolling:Default::default(),saved_choices: HashMap::new(),orders: HashMap::new(),loadouts: HashMap::new(), queue: VecDeque::new()}), #[cfg(any(feature="portable-lab",feature="durable-matches"))]checkpoint:crate::match_checkpoint::CheckpointStore::memory_fixture(),pool:None};
        for id in ["owner", "rival"] {state.process_matchmaking(Envelope {sender_id:id.into(), message:GameMessage::MatchmakingJoin {mode:"season".into(),loadout:None,order:None,tier:None}});}
        {let sid=state.matches.lock().unwrap().keys().next().unwrap().clone();(state,rx,sid)}
    }
    fn action(state: &AppState, sid: &str, sender: &str, unit: &str, action_type: ActionType) {
        state.process_action(Envelope {sender_id:sender.into(), message:GameMessage::Action(Action {entity_id:unit.into(),action_type})},sid);
    }
    #[test]
    fn matchmaking_sends_initial_authoritative_state() {
        let (state,mut rx,sid)=setup(); let mut initial=None;
        while let Ok(env)=rx.try_recv(){if let GameMessage::GameState(s)=env.message {initial=Some(s);}}
        let initial=initial.expect("initial state missing");assert_eq!(initial.entities.len(),6);
        assert!(initial.entities.iter().all(|e| e.x>=0 && e.x<12 && e.y>=0 && e.y<10));
        assert_eq!(initial.current_turn,state.matches.lock().unwrap()[&sid].state.current_turn);
    }
    #[test]
    fn rival_cannot_move_active_owner_unit() {
        let (state,_,sid)=setup();action(&state,&sid,"rival","owner_unit1",ActionType::Move{x:1,y:2});
        let m=state.matches.lock().unwrap();assert_eq!(m[&sid].state.tick,0);assert_eq!(m[&sid].state.entities[0].x,2);
    }
    #[test]
    fn owner_move_updates_both_state_representations() {
        let (state,_,sid)=setup();action(&state,&sid,"owner","owner_unit1",ActionType::Move{x:1,y:2});
        let m=state.matches.lock().unwrap();let s=&m[&sid].state;assert_eq!(s.tick,1);assert_eq!(s.entities[0].x,1);assert_eq!(s.teams[0].entities[0].x,1);
    }
    #[test]
    fn basic_attack_does_not_damage_teammate() {
        let (state,_,sid)=setup();action(&state,&sid,"owner","owner_unit1",ActionType::Attack{target_id:"owner_unit2".into()});
        let m=state.matches.lock().unwrap();assert_eq!(m[&sid].state.tick,0);assert_eq!(m[&sid].state.entities[1].hp,100);
    }
    #[test]
    fn full_team_result_uses_opponent_player_not_unit_suffix() {
        let (state,mut rx,sid)=setup();
        {let mut m=state.matches.lock().unwrap();let s=&mut m.get_mut(&sid).unwrap().state;s.entities[3].x=2;s.entities[3].y=3;s.entities[3].hp=20;s.entities[4].hp=0;s.entities[5].hp=0;}
        action(&state,&sid,"owner","owner_unit1",ActionType::Attack{target_id:"rival_unit1".into()});
        let mut winner=None;while let Ok(env)=rx.try_recv(){if let GameMessage::GameOver{winner_id,..}=env.message{winner=Some(winner_id);}}
        assert_eq!(winner,Some("owner".into()));
    }
    #[test]
    fn first_casualty_does_not_end_match() {
        let (state,mut rx,sid)=setup();
        {let mut m=state.matches.lock().unwrap();let s=&mut m.get_mut(&sid).unwrap().state;s.entities[3].x=2;s.entities[3].y=3;s.entities[3].hp=20;}
        action(&state,&sid,"owner","owner_unit1",ActionType::Attack{target_id:"rival_unit1".into()});
        assert!(state.matches.lock().unwrap().contains_key(&sid));
        while let Ok(env)=rx.try_recv(){assert!(!matches!(env.message,GameMessage::GameOver{..}));}
    }
    #[test]
    fn rotation_skips_dead_unit_and_dead_unit_cannot_act() {
        let (state,_,sid)=setup();
        {let mut m=state.matches.lock().unwrap();let s=&mut m.get_mut(&sid).unwrap().state;s.entities[1].hp=0;}
        action(&state,&sid,"owner","owner_unit1",ActionType::EndTurn);
        assert_eq!(state.matches.lock().unwrap()[&sid].state.current_turn,"owner_unit3");
        action(&state,&sid,"owner","owner_unit2",ActionType::Move{x:2,y:2});
        assert_eq!(state.matches.lock().unwrap()[&sid].state.tick,1);
    }
    #[test]
    fn basic_attack_cannot_target_dead_unit() {
        let (state,_,sid)=setup();
        {let mut m=state.matches.lock().unwrap();let s=&mut m.get_mut(&sid).unwrap().state;s.entities[3].hp=0;s.entities[3].x=2;s.entities[3].y=3;}
        action(&state,&sid,"owner","owner_unit1",ActionType::Attack{target_id:"rival_unit1".into()});
        assert_eq!(state.matches.lock().unwrap()[&sid].state.tick,0);
    }

    #[test]
    fn surrender_outside_turn_preserves_living_and_dead_and_closes_once() {
        let (state, mut rx, sid) = setup();
        { let mut m = state.matches.lock().unwrap(); let s = &mut m.get_mut(&sid).unwrap().state; s.entities[3].hp = 0; }
        for _ in 0..2 { state.process_surrender(Envelope { sender_id: "rival".into(), message: GameMessage::Surrender }, &sid); }
        let mut count = 0;
        while let Ok(env) = rx.try_recv() { if let GameMessage::GameOver {winner_id, surrender: Some(r), ..} = env.message {
            count += 1; assert_eq!(winner_id, "owner"); assert_eq!(r.survivors, vec!["rival_unit2", "rival_unit3"]); assert_eq!(r.casualties, vec!["rival_unit1"]); assert!(!r.roster_persisted); assert!(r.reward_penalty_pending_balance);
        }}
        assert_eq!(count, 1); assert!(!state.matches.lock().unwrap().contains_key(&sid));
    }
    #[test]
    fn outsider_cannot_surrender_match() {
        let (state, mut rx, sid) = setup();
        state.process_surrender(Envelope {sender_id: "outsider".into(), message: GameMessage::Surrender}, &sid);
        assert!(state.matches.lock().unwrap().contains_key(&sid));
        while let Ok(env) = rx.try_recv() { assert!(!matches!(env.message, GameMessage::GameOver {..})); }
    }

    #[test]
    fn cardinal_basic_range_rejects_diagonal_and_teleport_costs_two() {
        let (state,_,sid)=setup();
        {let mut m=state.matches.lock().unwrap();let s=&mut m.get_mut(&sid).unwrap().state;s.entities[3].x=3;s.entities[3].y=3;}
        action(&state,&sid,"owner","owner_unit1",ActionType::Attack{target_id:"rival_unit1".into()});
        {let mut m=state.matches.lock().unwrap();let s=&mut m.get_mut(&sid).unwrap().state;assert_eq!(s.entities[3].hp,100);s.current_turn="owner_unit3".into();s.entities[2].ap=2;}
        action(&state,&sid,"owner","owner_unit3",ActionType::SkillE{target_id:"rival_unit1".into()});
        let m=state.matches.lock().unwrap();assert_eq!(m[&sid].state.entities[2].x,3);assert_eq!(m[&sid].state.entities[2].y,3);assert_eq!(m[&sid].state.entities[2].ap,0);
    }
    #[test]
    fn approved_defense_reduces_basic_and_only_own_activation_ticks_cooldown() {
        let (state,_,sid)=setup();
        {let mut m=state.matches.lock().unwrap();let s=&mut m.get_mut(&sid).unwrap().state;s.entities[3].x=2;s.entities[3].y=3;s.entities[3].buffs.push(crate::skills::Buff::DefenseUp(2));s.entities[0].skill_cooldowns.insert(SkillType::FiloEstocada,2);}
        action(&state,&sid,"owner","owner_unit1",ActionType::Attack{target_id:"rival_unit1".into()});
        for (owner,unit) in [("owner","owner_unit1"),("owner","owner_unit2"),("owner","owner_unit3"),("rival","rival_unit1"),("rival","rival_unit2"),("rival","rival_unit3")] {action(&state,&sid,owner,unit,ActionType::EndTurn);}
        let m=state.matches.lock().unwrap();let s=&m[&sid].state;assert_eq!(s.current_turn,"owner_unit1");assert_eq!(s.entities[3].hp,90);assert_eq!(s.entities[0].skill_cooldowns[&SkillType::FiloEstocada],1);
    }

    #[test]
    fn limited_basic_positioning_branches_with_same_pursuit_response() {
        fn branch(retreat:bool,mirror:bool)->(i32,i32,i32,i32) {
            let (state,_,sid)=setup();
            {let mut m=state.matches.lock().unwrap();let s=&mut m.get_mut(&sid).unwrap().state;
            for (i,e) in s.entities.iter_mut().enumerate(){e.x=if mirror {11-i as i32}else{i as i32};e.y=0;}
            s.entities[0].x=if mirror{6}else{5};s.entities[0].y=5;s.entities[0].hp=60;
            s.entities[3].x=if mirror{4}else{7};s.entities[3].y=5;s.entities[3].hp=60;}
            let forward=if mirror{5}else{6};let back=if mirror{6}else{5};
            action(&state,&sid,"owner","owner_unit1",ActionType::Move{x:forward,y:5});
            action(&state,&sid,"owner","owner_unit1",ActionType::Attack{target_id:"rival_unit1".into()});
            if retreat{action(&state,&sid,"owner","owner_unit1",ActionType::Move{x:back,y:5});}
            else{action(&state,&sid,"owner","owner_unit1",ActionType::EndTurn);}
            for unit in ["owner_unit2","owner_unit3"]{action(&state,&sid,"owner",unit,ActionType::EndTurn);}
            // Same written rival policy: close to cardinal adjacency, attack while affordable, then end.
            loop{
                let snapshot=state.matches.lock().unwrap()[&sid].state.clone();let actor=&snapshot.entities[3];let target=&snapshot.entities[0];
                if snapshot.current_turn!="rival_unit1"{break;}
                if (actor.x-target.x).abs()+(actor.y-target.y).abs()>1 {
                    action(&state,&sid,"rival","rival_unit1",ActionType::Move{x:actor.x+(target.x-actor.x).signum(),y:5});
                }else if actor.ap>=2{action(&state,&sid,"rival","rival_unit1",ActionType::Attack{target_id:"owner_unit1".into()});}
                else{action(&state,&sid,"rival","rival_unit1",ActionType::EndTurn);}
            }
            let m=state.matches.lock().unwrap();let s=&m[&sid].state;
            assert!(s.entities.iter().all(|e|e.x>=0&&e.x<12&&e.y>=0&&e.y<10));
            let mut occupied=std::collections::HashSet::new();assert!(s.entities.iter().all(|e|occupied.insert((e.x,e.y))));
            (s.entities[0].hp,s.entities[3].hp,s.entities[0].x,s.entities[3].x)
        }
        for mirror in [false,true] {
            let commit=branch(false,mirror);let withdraw=branch(true,mirror);
            println!("LIMITED BASIC mirror={}: commit={:?} withdraw={:?}",mirror,commit,withdraw);
            assert_eq!((commit.0,commit.1),(20,40));assert_eq!((withdraw.0,withdraw.1),(40,40));
        }
    }

    #[test]
    fn fortress_timing_t_plus_two_and_no_dormant_passives() {
        let (state,_,sid)=setup();
        {let mut m=state.matches.lock().unwrap();let s=&mut m.get_mut(&sid).unwrap().state;s.current_turn="owner_unit2".into();}
        action(&state,&sid,"owner","owner_unit2",ActionType::SkillQ{target_id:"rival_unit1".into()});
        {let m=state.matches.lock().unwrap();let e=&m[&sid].state.entities[1];assert_eq!(e.ap,2);assert_eq!(e.buffs,vec![crate::skills::Buff::DefenseUp(2)]);assert_eq!(e.skill_cooldowns[&SkillType::PlacaFortaleza],3);assert_eq!(crate::skills::fortress_damage(e,20),10);}
        action(&state,&sid,"owner","owner_unit2",ActionType::Move{x:4,y:2});
        {let m=state.matches.lock().unwrap();let e=&m[&sid].state.entities[1];assert_eq!(e.buffs,vec![crate::skills::Buff::DefenseUp(2)]);assert_eq!(e.skill_cooldowns[&SkillType::PlacaFortaleza],3);}
        for round in 1..=3 {
            for (owner,unit) in [("owner","owner_unit2"),("owner","owner_unit3"),("rival","rival_unit1"),("rival","rival_unit2"),("rival","rival_unit3"),("owner","owner_unit1")] {action(&state,&sid,owner,unit,ActionType::EndTurn);}
            let m=state.matches.lock().unwrap();let s=&m[&sid].state;assert_eq!(s.current_turn,"owner_unit2");assert_eq!(s.entities[2].ap,0); // circle spent exactly its four, never gained a fifth
            let e=&s.entities[1];if round==1 {assert_eq!(e.buffs,vec![crate::skills::Buff::DefenseUp(1)]);assert_eq!(crate::skills::fortress_damage(e,20),10);}else{assert!(e.buffs.is_empty());assert_eq!(crate::skills::fortress_damage(e,20),20);}
            assert_eq!(e.skill_cooldowns.get(&SkillType::PlacaFortaleza).copied().unwrap_or(0),3-round);
        }
    }

    #[test]
    fn cooldown_two_reusable_at_second_own_turn_circle_stays_four() {
        let (state,_,sid)=setup();
        {let mut m=state.matches.lock().unwrap();let s=&mut m.get_mut(&sid).unwrap().state;s.entities[3].x=2;s.entities[3].y=3;}
        action(&state,&sid,"owner","owner_unit1",ActionType::SkillQ{target_id:"rival_unit1".into()});
        for round in 1..=2 {
            for (owner,unit) in [("owner","owner_unit1"),("owner","owner_unit2")] {action(&state,&sid,owner,unit,ActionType::EndTurn);}
            {let m=state.matches.lock().unwrap();assert_eq!(m[&sid].state.entities[2].ap,4);}
            for (owner,unit) in [("owner","owner_unit3"),("rival","rival_unit1"),("rival","rival_unit2"),("rival","rival_unit3")] {action(&state,&sid,owner,unit,ActionType::EndTurn);}
            let m=state.matches.lock().unwrap();let e=&m[&sid].state.entities[0];assert_eq!(e.skill_cooldowns.get(&SkillType::FiloEstocada).copied().unwrap_or(0),2-round);
        }
    }

    #[test]
    fn fortress_attack_retreat_limited_contrast() {
        for mirror in [false,true] {for response in ["focus","switch"] {for plan in ["attack","fortress","retreat"] {
            let (state,_,sid)=setup();
            let flip=|x:i32|if mirror{11-x}else{x};
            {let mut m=state.matches.lock().unwrap();let s=&mut m.get_mut(&sid).unwrap().state;
                let coords=[(1,1),(5,5),(6,6),(6,5),(10,1),(10,8)];
                for (e,(x,y)) in s.entities.iter_mut().zip(coords){e.x=flip(x);e.y=y;e.hp=100;}
                s.current_turn="owner_unit2".into();s.current_team_id=s.teams[0].id.clone();
            }
            match plan {
                "attack"=>{for _ in 0..2{action(&state,&sid,"owner","owner_unit2",ActionType::Attack{target_id:"rival_unit1".into()});}},
                "fortress"=>{action(&state,&sid,"owner","owner_unit2",ActionType::SkillQ{target_id:"rival_unit1".into()});action(&state,&sid,"owner","owner_unit2",ActionType::Attack{target_id:"rival_unit1".into()});},
                _=>{for x in [4,3]{action(&state,&sid,"owner","owner_unit2",ActionType::Move{x:flip(x),y:5});}action(&state,&sid,"owner","owner_unit2",ActionType::EndTurn);}
            }
            action(&state,&sid,"owner","owner_unit3",ActionType::EndTurn);
            let target=if response=="focus" {"owner_unit2"}else{"owner_unit3"};
            for _ in 0..5 {
                let snapshot=state.matches.lock().unwrap()[&sid].state.clone();if snapshot.current_turn!="rival_unit1"{break;}
                let actor=&snapshot.entities[3];let victim=snapshot.entities.iter().find(|e|e.id==target).unwrap();
                let distance=(actor.x-victim.x).abs()+(actor.y-victim.y).abs();
                if distance>1 {action(&state,&sid,"rival","rival_unit1",ActionType::Move{x:actor.x+(victim.x-actor.x).signum(),y:actor.y});}
                else if actor.ap>=2{action(&state,&sid,"rival","rival_unit1",ActionType::Attack{target_id:target.into()});}
                else{action(&state,&sid,"rival","rival_unit1",ActionType::EndTurn);}
            }
            let m=state.matches.lock().unwrap();let s=&m[&sid].state;
            let got=(s.entities[1].hp,s.entities[2].hp,s.entities[3].hp);
            let expected=match (plan,response){("attack","focus")=>(60,100,60),("fortress","focus")=>(80,100,80),("retreat","focus")=>(80,100,100),("attack",_)=>(100,60,60),("fortress",_)=>(100,60,80),_=>(100,60,100)};
            assert_eq!(got,expected);let mut cells=std::collections::HashSet::new();assert!(s.entities.iter().all(|e|e.hp>0&&e.x>=0&&e.x<12&&e.y>=0&&e.y<10&&cells.insert((e.x,e.y))));
            println!("CONTRAST mirror={} response={} plan={} HP(square,circle,rival)={:?} positions(square,rival)=({},{})",mirror,response,plan,got,s.entities[1].x,s.entities[3].x);
        }}}
    }

    #[test]
    fn fortress_next_own_turn_horizon() {
        for response in ["focus","switch"] {for plan in ["attack","fortress","retreat"] {
            let (state,_,sid)=setup();
            {let mut m=state.matches.lock().unwrap();let s=&mut m.get_mut(&sid).unwrap().state;let coords=[(1,1),(5,5),(6,6),(6,5),(10,1),(10,8)];for(e,(x,y))in s.entities.iter_mut().zip(coords){e.x=x;e.y=y;e.hp=100;}s.current_turn="owner_unit2".into();}
            match plan {
                "attack"=>for _ in 0..2{action(&state,&sid,"owner","owner_unit2",ActionType::Attack{target_id:"rival_unit1".into()});},
                "fortress"=>{action(&state,&sid,"owner","owner_unit2",ActionType::SkillQ{target_id:"rival_unit1".into()});action(&state,&sid,"owner","owner_unit2",ActionType::Attack{target_id:"rival_unit1".into()});},
                _=>{for x in [4,3]{action(&state,&sid,"owner","owner_unit2",ActionType::Move{x,y:5});}action(&state,&sid,"owner","owner_unit2",ActionType::EndTurn);}
            }
            action(&state,&sid,"owner","owner_unit3",ActionType::EndTurn);
            let target=if response=="focus"{"owner_unit2"}else{"owner_unit3"};
            for _ in 0..6 {
                let snapshot=state.matches.lock().unwrap()[&sid].state.clone();if snapshot.current_turn!="rival_unit1"{break;}
                let a=&snapshot.entities[3];let t=snapshot.entities.iter().find(|e|e.id==target).unwrap();
                if (a.x-t.x).abs()+(a.y-t.y).abs()>1{action(&state,&sid,"rival","rival_unit1",ActionType::Move{x:a.x+(t.x-a.x).signum(),y:a.y});}
                else if a.ap>=2{action(&state,&sid,"rival","rival_unit1",ActionType::Attack{target_id:target.into()});}else{action(&state,&sid,"rival","rival_unit1",ActionType::EndTurn);}
            }
            for(owner,unit)in[("rival","rival_unit2"),("rival","rival_unit3"),("owner","owner_unit1")]{action(&state,&sid,owner,unit,ActionType::EndTurn);}
            let snapshot=state.matches.lock().unwrap()[&sid].state.clone();assert_eq!(snapshot.current_turn,"owner_unit2");
            let square=&snapshot.entities[1];let rival=&snapshot.entities[3];let dist=(square.x-rival.x).abs()+(square.y-rival.y).abs();
            assert_eq!(square.ap,4);let def=square.buffs.iter().find_map(|b|match b{crate::skills::Buff::DefenseUp(n)=>Some(*n)}).unwrap_or(0);
            assert_eq!(def,if plan=="fortress"{1}else{0});
            // Same offensive continuation for the square: close if needed, then basic attacks while affordable.
            for _ in 0..6 {
                let snapshot=state.matches.lock().unwrap()[&sid].state.clone();if snapshot.current_turn!="owner_unit2"{break;}
                let a=&snapshot.entities[1];let t=&snapshot.entities[3];if t.hp<=0{break;}
                if (a.x-t.x).abs()+(a.y-t.y).abs()>1{action(&state,&sid,"owner","owner_unit2",ActionType::Move{x:a.x+(t.x-a.x).signum(),y:a.y});}
                else if a.ap>=2{action(&state,&sid,"owner","owner_unit2",ActionType::Attack{target_id:"rival_unit1".into()});}else{action(&state,&sid,"owner","owner_unit2",ActionType::EndTurn);}
            }
            let after=state.matches.lock().unwrap()[&sid].state.clone();
            println!("HORIZON plan={} response={} T+1 HP={:?} defense={} distance={} after_square HP={:?}",plan,response,(snapshot.entities[1].hp,snapshot.entities[2].hp,snapshot.entities[3].hp),def,dist,(after.entities[1].hp,after.entities[2].hp,after.entities[3].hp));
            assert!(after.entities.iter().all(|e|e.hp>0));let mut cells=std::collections::HashSet::new();assert!(after.entities.iter().all(|e|cells.insert((e.x,e.y))));
        }}
    }

}
