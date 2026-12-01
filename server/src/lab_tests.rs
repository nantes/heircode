#[cfg(test)]
mod integration_tests {
    use super::super::*;
    async fn fixture(pool:&sqlx::PgPool, suffix:&str) -> (String,GameState,GameMessage) {
        let sid=format!("fixture_{}_{}",suffix,rand::random::<u64>());
        sqlx::query("INSERT INTO lab_matches(id,state) VALUES($1,'active')").bind(&sid).execute(pool).await.unwrap();
        let mut teams=vec![];let mut all=vec![];
        for n in 0..2 {
            let owner=format!("{}_p{}",sid,n);sqlx::query("INSERT INTO lab_players(id) VALUES($1)").bind(&owner).execute(pool).await.unwrap();
            let mut team=Team::new(format!("{}_team",owner),owner.clone());
            for _ in 0..3 {
                let id:i32=sqlx::query_scalar("INSERT INTO entities(shape_type,hp_gen,speed_gen,power_gen,energy_gen) VALUES('triangle',100,10,20,30) RETURNING id").fetch_one(pool).await.unwrap();
                sqlx::query("INSERT INTO lab_owned_units(entity_id,player_id) VALUES($1,$2)").bind(id).bind(&owner).execute(pool).await.unwrap();
                let unit=EntityState{id:id.to_string(),hp:100,ap:4,x:2,y:2,shape:ShapeType::Triangle,buffs:vec![],skill_cooldowns:HashMap::new()};
                sqlx::query("INSERT INTO lab_match_units(match_id,entity_id,player_id,snapshot) VALUES($1,$2,$3,$4)").bind(&sid).bind(id).bind(&owner).bind(serde_json::to_value(&unit).unwrap()).execute(pool).await.unwrap();
                sqlx::query("INSERT INTO lab_unit_locks(entity_id,match_id) VALUES($1,$2)").bind(id).bind(&sid).execute(pool).await.unwrap();
                team.entities.push(unit.clone());all.push(unit);
            }
            team.active_entity_id=team.entities[0].id.clone();teams.push(team);
        }
        let state=GameState{skill_log:Default::default(),rules_version:Default::default(),combat_genes:Default::default(),tick:1,current_turn:all[0].id.clone(),current_team_id:teams[0].id.clone(), trial_walls:Vec::new(),trial_debris:Vec::new(),trial_pits:Vec::new(),equipped_skills: Default::default(),entities:all,teams};
        let message=GameMessage::GameOver{winner_id:state.teams[0].player_id.clone(),score:0,surrender:Some(crate::messages::SurrenderOutcome{player_id:state.teams[1].player_id.clone(),survivors:state.entities[3..].iter().map(|e|e.id.clone()).collect(),casualties:vec![],reward_penalty_pending_balance:true,roster_persisted:false})};
        (sid,state,message)
    }
    fn receipt(state:&GameState)->GameMessage {
        let owner=state.teams[1].player_id.clone();let ids:Vec<_>=state.teams[1].entities.iter().map(|e|&e.id).collect();
        GameMessage::GameOver{winner_id:state.teams[0].player_id.clone(),score:0,surrender:Some(crate::messages::SurrenderOutcome{player_id:owner,survivors:state.entities.iter().filter(|e|ids.contains(&&e.id)&&e.hp>0).map(|e|e.id.clone()).collect(),casualties:state.entities.iter().filter(|e|ids.contains(&&e.id)&&e.hp<=0).map(|e|e.id.clone()).collect(),reward_penalty_pending_balance:true,roster_persisted:false})}
    }
    /// Independent review F-01 and F-10 (verified by reading the code first): a voided match must refuse a late terminal result,
    /// a staged terminal result must refuse a void, and one failing pending row must not leave the others unsettled.
    #[tokio::test]
    #[ignore = "requires an isolated laboratory PostgreSQL fixture"]
    async fn void_and_staged_result_exclude_each_other_and_recover_continues_past_a_failure() {
        let pool=sqlx::PgPool::connect(&std::env::var("DATABASE_URL").unwrap()).await.unwrap();
        sqlx::query("ALTER TABLE lab_matches ADD COLUMN IF NOT EXISTS ranked BOOLEAN NOT NULL DEFAULT FALSE").execute(&pool).await.unwrap();
        sqlx::query("ALTER TABLE lab_matches ADD COLUMN IF NOT EXISTS voided_at TIMESTAMPTZ").execute(&pool).await.unwrap();
        crate::hosted_encounter::migrate(&pool).await.unwrap();
        crate::rating_store::migrate(&pool).await.unwrap();
        let prep=|suffix:&'static str|{let pool=pool.clone();async move{
            let (sid,mut st,_)=fixture(&pool,suffix).await;
            st.entities[3].hp=0;st.entities[4].hp=0;st.entities[5].hp=0;let r=receipt(&st);
            sqlx::query("UPDATE lab_matches SET ranked=TRUE WHERE id=$1").bind(&sid).execute(&pool).await.unwrap();(sid,st,r)}};
        let life=|sid:String|{let pool=pool.clone();async move{sqlx::query_scalar::<_,String>("SELECT o.life_state FROM lab_owned_units o JOIN lab_match_units u ON u.entity_id=o.entity_id WHERE u.match_id=$1 ORDER BY o.entity_id").bind(sid).fetch_all(&pool).await.unwrap()}};
        let state_of=|sid:String|{let pool=pool.clone();async move{sqlx::query_scalar::<_,String>("SELECT state FROM lab_matches WHERE id=$1").bind(sid).fetch_one(&pool).await.unwrap()}};
        // A. staged result, then void: the void is refused, the staged result still settles.
        let (sa,sta,ra)=prep("f01a").await;
        stage(&pool,&sa,&sta,&ra).await.unwrap();
        assert_eq!(void_ranked(&pool,&sa,"test").await.unwrap(),false,"a staged result must not be voided");
        assert_eq!(state_of(sa.clone()).await,"active");
        recover(&pool).await.unwrap();
        assert_eq!(state_of(sa.clone()).await,"completed");
        // B. void first, then a late result: refused, units untouched, locks stay released.
        let (sb,stb,rb)=prep("f01b").await;
        assert!(void_ranked(&pool,&sb,"test").await.unwrap());
        let err=finalize(&pool,&sb,&stb,&rb,false).await;
        assert!(err.is_err(),"late result on a voided match must be refused");
        assert_eq!(state_of(sb.clone()).await,"voided");
        assert!(life(sb.clone()).await.iter().all(|l|l=="alive"),"no unit may die from a voided match");
        // C. a pending row that cannot settle (voided match) must not block a good one.
        stage(&pool,&sb,&stb,&rb).await.unwrap();
        let (sc,stc,rc)=prep("f10c").await;
        stage(&pool,&sc,&stc,&rc).await.unwrap();
        let res=recover(&pool).await;
        assert!(res.is_err(),"the failing row is still reported");
        assert_eq!(state_of(sc.clone()).await,"completed","the good row settled despite the bad one");
        sqlx::query("DELETE FROM lab_pending_results WHERE match_id=$1").bind(&sb).execute(&pool).await.unwrap();
    }

    /// Ranked settlement inside lab::finalize: exactly once, replay-safe, rolled back with the rest on failure, never for unflagged matches.
    #[tokio::test]
    #[ignore = "requires an isolated laboratory PostgreSQL fixture"]
    async fn ranked_flag_settles_both_ratings_exactly_once_inside_finalize() {
        let pool=sqlx::PgPool::connect(&std::env::var("DATABASE_URL").unwrap()).await.unwrap();
        sqlx::query("ALTER TABLE lab_matches ADD COLUMN IF NOT EXISTS ranked BOOLEAN NOT NULL DEFAULT FALSE").execute(&pool).await.unwrap();
        crate::rating_store::migrate(&pool).await.unwrap();
        let rating=|u:String|{let pool=pool.clone();async move{sqlx::query_as::<_,(f64,i64)>("SELECT visible,version FROM user_ratings WHERE user_id=$1").bind(u).fetch_optional(&pool).await.unwrap()}};
        // 1. unflagged match: no rating rows at all
        let (sid,mut state,_)=fixture(&pool,"unranked").await;
        state.entities[3].hp=0;state.entities[4].hp=0;state.entities[5].hp=0;let result=receipt(&state);
        let (w,l)=(state.teams[0].player_id.clone(),state.teams[1].player_id.clone());
        finalize(&pool,&sid,&state,&result,false).await.unwrap();
        assert!(rating(w.clone()).await.is_none()&&rating(l.clone()).await.is_none(),"unflagged match must not touch ratings");
        // 2. flagged match, failure injected: nothing persists (ratings, markers, match state)
        let (sid,mut state,_)=fixture(&pool,"ranked").await;
        state.entities[3].hp=0;state.entities[4].hp=0;state.entities[5].hp=0;let result=receipt(&state);
        let (w,l)=(state.teams[0].player_id.clone(),state.teams[1].player_id.clone());
        sqlx::query("UPDATE lab_matches SET ranked=TRUE WHERE id=$1").bind(&sid).execute(&pool).await.unwrap();
        assert!(finalize(&pool,&sid,&state,&result,true).await.is_err());
        assert!(rating(w.clone()).await.is_none()&&rating(l.clone()).await.is_none(),"rollback must include the rating rows");
        let markers:i64=sqlx::query_scalar("SELECT count(*) FROM rating_applied_matches WHERE match_id=$1").bind(&sid).fetch_one(&pool).await.unwrap();assert_eq!(markers,0);
        // 3. real finalize, twice concurrently and once more later: one application, winner up, loser down, version 1
        let (a,b)=tokio::join!(finalize(&pool,&sid,&state,&result,false),finalize(&pool,&sid,&state,&result,false));
        a.unwrap();b.unwrap();finalize(&pool,&sid,&state,&result,false).await.unwrap();
        let (rw,vw)=rating(w.clone()).await.unwrap();let (rl,vl)=rating(l.clone()).await.unwrap();
        assert!(rw>1500.0&&rl<1500.0,"winner {rw} loser {rl}");assert_eq!((vw,vl),(1,1),"applied exactly once");
        let markers:i64=sqlx::query_scalar("SELECT count(*) FROM rating_applied_matches WHERE match_id=$1").bind(&sid).fetch_one(&pool).await.unwrap();assert_eq!(markers,2);
        // 5. club semantics: a ranked result advances the day but never feeds league state; an unranked league match does.
        for flagged in [true,false] {
            let (sid3,mut st3,_)=fixture(&pool,"club").await;
            st3.entities[3].hp=0;st3.entities[4].hp=0;st3.entities[5].hp=0;let r3=receipt(&st3);
            let (w3,l3)=(st3.teams[0].player_id.clone(),st3.teams[1].player_id.clone());
            crate::club::migrate(&pool).await.expect("club migrate");for p in [&w3,&l3]{if let Err(e)=crate::club::ensure(&pool,p).await{panic!("ensure failed: {e}")}sqlx::query("UPDATE meow_clubs SET payload=jsonb_set(jsonb_set(payload,'{competition,mode}','\"league\"'),'{competition,table}','null') WHERE player_id=$1").bind(p).execute(&pool).await.map_err(|e|panic!("upd: {e}")).unwrap();}
            let snap=|p:String|{let pool=pool.clone();async move{let v:serde_json::Value=sqlx::query_scalar("SELECT payload FROM meow_clubs WHERE player_id=$1").bind(p).fetch_one(&pool).await.unwrap();(v["day"].as_i64().unwrap(),v["competition"]["played"].as_i64().unwrap(),v["competition"]["points"].as_i64().unwrap())}};
            let before=snap(w3.clone()).await;
            if flagged{sqlx::query("UPDATE lab_matches SET ranked=TRUE WHERE id=$1").bind(&sid3).execute(&pool).await.unwrap();}
            finalize(&pool,&sid3,&st3,&r3,false).await.unwrap();
            let after=snap(w3.clone()).await;
            assert_eq!(after.0,before.0+1,"the day advances either way (flagged={flagged})");
            if flagged{assert_eq!((after.1,after.2),(before.1,before.2),"ranked must not touch league counters");}
            else{assert_eq!(after.1,before.1+1,"unranked league match still counts");}
        }
        // 4. flagged match with the rating schema absent fails closed (no half settlement)
        let (sid2,mut st2,_)=fixture(&pool,"noschema").await;
        st2.entities[3].hp=0;st2.entities[4].hp=0;st2.entities[5].hp=0;let r2=receipt(&st2);
        sqlx::query("UPDATE lab_matches SET ranked=TRUE WHERE id=$1").bind(&sid2).execute(&pool).await.unwrap();
        sqlx::query("ALTER TABLE rating_applied_matches RENAME TO rating_applied_matches_hold").execute(&pool).await.unwrap();
        let err=finalize(&pool,&sid2,&st2,&r2,false).await;
        sqlx::query("ALTER TABLE rating_applied_matches_hold RENAME TO rating_applied_matches").execute(&pool).await.unwrap();
        assert!(err.is_err());
        let status:String=sqlx::query_scalar("SELECT state FROM lab_matches WHERE id=$1").bind(&sid2).fetch_one(&pool).await.unwrap();assert_eq!(status,"active");
    }
    #[tokio::test]
    #[ignore = "requires an isolated laboratory PostgreSQL fixture"]
    async fn skill_log_persists_through_finalize_and_is_reported() {
        let pool=sqlx::PgPool::connect(&std::env::var("DATABASE_URL").unwrap()).await.unwrap();
        let (sid,mut state,_)=fixture(&pool,"skilllog").await;
        let player=state.teams[0].player_id.clone();
        // A match saved before the log existed reports no events and still loads.
        let (old_sid,mut old_state,_)=fixture(&pool,"skilllog_old").await;for e in &mut old_state.entities[3..]{e.hp=0;}
        let old_player=old_state.teams[0].player_id.clone();
        let old_result=GameMessage::GameOver{winner_id:old_player.clone(),score:0,surrender:None};
        stage(&pool,&old_sid,&old_state,&old_result).await.unwrap();finalize(&pool,&old_sid,&old_state,&old_result,false).await.unwrap();
        let old_report=inspect(&pool,&old_player).await.unwrap();assert!(old_report.get("last_skill_events").is_none());
        let caster=state.teams[0].entities[0].id.clone();let target=state.teams[1].entities[0].id.clone();
        for e in &mut state.entities[3..]{e.hp=0;}
        state.skill_log.push(crate::skills::SkillEvent{tick:1,caster_id:caster.clone(),skill:SkillType::OrbeSingularidad,target_id:target.clone(),changes:vec![crate::skills::SkillChange{entity_id:target.clone(),hp_before:100,hp_after:0,from:(5,5),to:(3,5),buffs_before:vec![],buffs_after:vec![]},crate::skills::SkillChange{entity_id:caster.clone(),hp_before:90,hp_after:90,from:(1,1),to:(1,1),buffs_before:vec![],buffs_after:vec![crate::skills::Buff::DefenseUp(2)]}]});
        let result=GameMessage::GameOver{winner_id:player.clone(),score:0,surrender:None};
        stage(&pool,&sid,&state,&result).await.unwrap();finalize(&pool,&sid,&state,&result,false).await.unwrap();
        let report=inspect(&pool,&player).await.unwrap();
        let events=report["last_skill_events"].as_array().expect("events reported");assert_eq!(events.len(),1);
        assert_eq!(events[0]["caster_id"],caster.as_str());assert_eq!(events[0]["skill"],"OrbeSingularidad");assert_eq!(events[0]["changes"][0]["hp_after"],0);assert!(events[0]["changes"][0].get("buffs_after").is_none());assert_eq!(events[0]["changes"][1]["buffs_after"][0]["DefenseUp"],2);
        // Idempotent finalize keeps the same stored log.
        finalize(&pool,&sid,&state,&result,false).await.unwrap();
        let again=inspect(&pool,&player).await.unwrap();assert_eq!(again["last_skill_events"],report["last_skill_events"]);
    }
    #[tokio::test]
    #[ignore = "requires an isolated laboratory PostgreSQL fixture"]
    async fn transactional_lab_contract() {
        let pool=sqlx::PgPool::connect(&std::env::var("DATABASE_URL").unwrap()).await.unwrap();
        // Optional: replay the actual keyboard-driven match after a process/database restart. Only meaningful on a database
        // where a human already completed a 'lab_%' match; an isolated fixture database has none, which is not a failure.
        if let Some(actual)=sqlx::query("SELECT id,outcome FROM lab_matches WHERE id LIKE 'lab_%' AND state='completed' ORDER BY id DESC LIMIT 1").fetch_optional(&pool).await.unwrap(){
            let sid:String=actual.get("id");let stored:serde_json::Value=actual.get("outcome");
            let state:GameState=serde_json::from_value(stored["state"].clone()).unwrap();let result:GameMessage=serde_json::from_value(stored["message"].clone()).unwrap();
            assert_eq!(serde_json::to_value(finalize(&pool,&sid,&state,&result,false).await.unwrap()).unwrap(),stored["message"]);
        } else { println!("no keyboard-driven lab_ match in this database: replay block skipped"); }
        let (sid,mut state,_)=fixture(&pool,"rollback").await;
        state.entities[0].hp=0;state.entities[3].hp=0;let result=receipt(&state);
        assert!(finalize(&pool,&sid,&state,&result,true).await.is_err());
        let dead:i64=sqlx::query_scalar("SELECT count(*) FROM lab_owned_units WHERE life_state='dead' AND entity_id IN (SELECT entity_id FROM lab_match_units WHERE match_id=$1)").bind(&sid).fetch_one(&pool).await.unwrap();assert_eq!(dead,0);
        let count:i64=sqlx::query_scalar("SELECT count(*) FROM lab_outcome_units WHERE match_id=$1").bind(&sid).fetch_one(&pool).await.unwrap();assert_eq!(count,0);
        let status:String=sqlx::query_scalar("SELECT state FROM lab_matches WHERE id=$1").bind(&sid).fetch_one(&pool).await.unwrap();assert_eq!(status,"active");
        let (a,b)=tokio::join!(finalize(&pool,&sid,&state,&result,false),finalize(&pool,&sid,&state,&result,false));
        assert_eq!(serde_json::to_value(a.unwrap()).unwrap(),serde_json::to_value(b.unwrap()).unwrap());
        let count:i64=sqlx::query_scalar("SELECT count(*) FROM lab_outcome_units WHERE match_id=$1").bind(&sid).fetch_one(&pool).await.unwrap();assert_eq!(count,6);
        for index in [0,3] {assert!(!selectable(&pool,&state.teams[index/3].player_id,state.entities[index].id.parse().unwrap()).await.unwrap());}
        let mut conflict=state.clone();conflict.tick+=1;assert!(finalize(&pool,&sid,&conflict,&result,false).await.is_err());
        let (sid,mut state,_)=fixture(&pool,"elimination").await;for e in &mut state.entities[3..]{e.hp=0;}
        let result=GameMessage::GameOver{winner_id:state.teams[0].player_id.clone(),score:0,surrender:None};
        finalize(&pool,&sid,&state,&result,false).await.unwrap();
        let dead:i64=sqlx::query_scalar("SELECT count(*) FROM lab_owned_units WHERE life_state='dead' AND entity_id IN (SELECT entity_id FROM lab_match_units WHERE match_id=$1)").bind(&sid).fetch_one(&pool).await.unwrap();assert_eq!(dead,3);
        let (sid,state,mut result)=fixture(&pool,"reject").await;
        if let GameMessage::GameOver{surrender:Some(r),..}=&mut result{r.player_id="outsider".into();}
        assert!(finalize(&pool,&sid,&state,&result,false).await.is_err());
        let id:i32=state.entities[0].id.parse().unwrap();assert!(sqlx::query("INSERT INTO lab_unit_locks(entity_id,match_id) VALUES($1,$2)").bind(id).bind(&sid).execute(&pool).await.is_err());
        let (tx,_)=broadcast::channel(100);let app=AppState{connections:Mutex::new(HashMap::new()),tx,matches:Mutex::new(HashMap::new()),bot_matches:Mutex::new(HashMap::new()),matchmaker:Mutex::new(Matchmaker{enrolling:Default::default(),saved_choices:HashMap::new(),orders:HashMap::new(),loadouts:HashMap::new(),queue:VecDeque::new()}),#[cfg(any(feature="portable-lab",feature="durable-matches"))]checkpoint:crate::match_checkpoint::CheckpointStore::database(std::env::var("DATABASE_URL").expect("DB fixture requires DATABASE_URL")),pool:Some(pool.clone())};
        assert!(join(&app,&state.teams[0].player_id).await.is_ok());assert!(join(&app,&state.teams[1].player_id).await.is_err()); // active units cannot be enrolled twice
        let (sid,state,result)=fixture(&pool,"pending_before_effects").await;
        stage(&pool,&sid,&state,&result).await.unwrap();stage(&pool,&sid,&state,&result).await.unwrap();
        let mut conflict=state.clone();conflict.tick+=1;assert!(stage(&pool,&sid,&conflict,&result).await.is_err());
        recover(&pool).await.unwrap();recover(&pool).await.unwrap();
        let count:i64=sqlx::query_scalar("SELECT count(*) FROM lab_outcome_units WHERE match_id=$1").bind(&sid).fetch_one(&pool).await.unwrap();assert_eq!(count,6);
        let (sid,state,result)=fixture(&pool,"pending_after_effects").await;
        stage(&pool,&sid,&state,&result).await.unwrap();finalize(&pool,&sid,&state,&result,false).await.unwrap();
        // Simulate process death after effects commit but before journal marker/client reply.
        recover(&pool).await.unwrap();recover(&pool).await.unwrap();
        let count:i64=sqlx::query_scalar("SELECT count(*) FROM lab_outcome_units WHERE match_id=$1").bind(&sid).fetch_one(&pool).await.unwrap();assert_eq!(count,6);
        let applied:bool=sqlx::query_scalar("SELECT effects_applied FROM lab_pending_results WHERE match_id=$1").bind(&sid).fetch_one(&pool).await.unwrap();assert!(applied);

        let (sid,mut state,_)=fixture(&pool,"draw").await;
        let result=GameMessage::MatchDraw{score:0};
        assert!(finalize(&pool,&sid,&state,&result,false).await.is_err());
        for e in &mut state.entities{e.hp=0;e.ap=0;}
        assert!(finalize(&pool,&sid,&state,&result,true).await.is_err());
        let count:i64=sqlx::query_scalar("SELECT count(*) FROM lab_outcome_units WHERE match_id=$1").bind(&sid).fetch_one(&pool).await.unwrap();assert_eq!(count,0);
        stage(&pool,&sid,&state,&result).await.unwrap();recover(&pool).await.unwrap();
        assert!(matches!(finalize(&pool,&sid,&state,&result,false).await.unwrap(),GameMessage::MatchDraw{score:0}));
        let dead:i64=sqlx::query_scalar("SELECT count(*) FROM lab_owned_units WHERE life_state='dead' AND entity_id IN(SELECT entity_id FROM lab_match_units WHERE match_id=$1)").bind(&sid).fetch_one(&pool).await.unwrap();assert_eq!(dead,6);
        let locks:i64=sqlx::query_scalar("SELECT count(*) FROM lab_unit_locks WHERE match_id=$1").bind(&sid).fetch_one(&pool).await.unwrap();assert_eq!(locks,0);
        println!("LAB PASS: rollback, retry, concurrent duplicate, conflict, both-team casualties, elimination, outsider, durable unit lock");
    }
}

#[cfg(test)]mod saved_trial_join_tests{
 use super::super::*;
 #[tokio::test]
 #[ignore="requires isolated laboratory PostgreSQL"]
 async fn selected_saved_individuals_enter_and_finalize_with_equipment(){
  let pool=sqlx::PgPool::connect(&std::env::var("DATABASE_URL").unwrap()).await.unwrap();
  let(tx,_)=broadcast::channel(100);let app=AppState{connections:Mutex::new(HashMap::new()),tx,matches:Mutex::new(HashMap::new()),bot_matches:Mutex::new(HashMap::new()),matchmaker:Mutex::new(Matchmaker{enrolling:Default::default(),queue:VecDeque::new(),orders:HashMap::new(),loadouts:HashMap::new(),saved_choices:HashMap::new()}),#[cfg(any(feature="portable-lab",feature="durable-matches"))]checkpoint:crate::match_checkpoint::CheckpointStore::database(std::env::var("DATABASE_URL").expect("DB fixture requires DATABASE_URL")),pool:Some(pool.clone())};
  let prefix=format!("selected_{}",rand::random::<u64>());let players=[format!("{}a",prefix),format!("{}b",prefix)];let mut selections=Vec::new();let mut allids=Vec::new();
  for player in &players{
   sqlx::query("INSERT INTO lab_players(id)VALUES($1)").bind(player).execute(&pool).await.unwrap();let mut choices=Vec::new();
   // Four available individuals, three selected in a different order. Two share a shape.
   for(shape,ability)in[("triangle",SkillType::FiloEstocada),("triangle",SkillType::FiloTorbellino),("circle",SkillType::OrbeTeleport),("square",SkillType::PlacaPulso)]{
    let id:i32=sqlx::query_scalar("INSERT INTO entities(shape_type,hp_gen,speed_gen,power_gen,energy_gen)VALUES($1,100,10,20,30)RETURNING id").bind(shape).fetch_one(&pool).await.unwrap();
    sqlx::query("INSERT INTO lab_owned_units(entity_id,player_id)VALUES($1,$2)").bind(id).bind(player).execute(&pool).await.unwrap();allids.push(id);choices.push(preparation::TrialChoice{individual_id:id.to_string(),ability});
   }
   choices.pop();choices.reverse();selections.push(choices);
  }
  let mut rx=app.tx.subscribe();
  join_selected(&app,&players[0],selections[0].clone()).await.unwrap();
  let stale:i32=selections[0][0].individual_id.parse().unwrap();sqlx::query("UPDATE lab_owned_units SET life_state='dead' WHERE entity_id=$1").bind(stale).execute(&pool).await.unwrap();
  assert!(join_selected(&app,&players[1],selections[1].clone()).await.is_err());assert!(app.matches.lock().unwrap().is_empty());assert!(app.matchmaker.lock().unwrap().queue.is_empty());
  let mut notified=Vec::new();while let Ok(message)=rx.try_recv(){if matches!(message.message,GameMessage::ActionRejected{code,..}if code=="PreparationChanged"){notified.push(message.sender_id);}}notified.sort();let mut expected=players.to_vec();expected.sort();assert_eq!(notified,expected);
  let locks:i64=sqlx::query_scalar("SELECT count(*) FROM lab_unit_locks WHERE entity_id=ANY($1)").bind(&allids).fetch_one(&pool).await.unwrap();assert_eq!(locks,0);
  sqlx::query("UPDATE lab_owned_units SET life_state='alive' WHERE entity_id=$1").bind(stale).execute(&pool).await.unwrap();
  join_selected(&app,&players[0],selections[0].clone()).await.unwrap();join_selected(&app,&players[1],selections[1].clone()).await.unwrap();
  let(sid,state)={let games=app.matches.lock().unwrap();let(sid,game)=games.iter().next().unwrap();(sid.clone(),game.state.clone())};
  assert_eq!(state.entities.len(),6);assert_eq!(state.equipped_skills.len(),6);assert_eq!(state.entities[0].id,selections[0][0].individual_id);
  for choices in &selections{for choice in choices{assert_eq!(state.equipped_skills[&choice.individual_id],choice.ability);}}
  assert!(join_selected(&app,&players[0],selections[0].clone()).await.is_err());
  // Separate server state cannot bypass active-player enrollment with spare units.
  let(tx,_)=broadcast::channel(100);let second=AppState{connections:Mutex::new(HashMap::new()),tx,matches:Mutex::new(HashMap::new()),bot_matches:Mutex::new(HashMap::new()),matchmaker:Mutex::new(Matchmaker{enrolling:Default::default(),queue:VecDeque::new(),orders:HashMap::new(),loadouts:HashMap::new(),saved_choices:HashMap::new()}),#[cfg(any(feature="portable-lab",feature="durable-matches"))]checkpoint:crate::match_checkpoint::CheckpointStore::database(std::env::var("DATABASE_URL").expect("DB fixture requires DATABASE_URL")),pool:Some(pool.clone())};
  let spare=|index:usize|vec![preparation::TrialChoice{individual_id:allids[index*4+3].to_string(),ability:SkillType::PlacaPulso}];
  join_selected(&second,&players[0],spare(0)).await.unwrap();assert!(join_selected(&second,&players[1],spare(1)).await.is_err());assert!(second.matches.lock().unwrap().is_empty());
  let active:i64=sqlx::query_scalar("SELECT count(DISTINCT m.id)FROM lab_matches m JOIN lab_match_units u ON u.match_id=m.id WHERE u.player_id=ANY($1)AND m.state='active'").bind(&players.to_vec()).fetch_one(&pool).await.unwrap();assert_eq!(active,1);
  let sparelocks:i64=sqlx::query_scalar("SELECT count(*)FROM lab_unit_locks WHERE entity_id=ANY($1)").bind(vec![allids[3],allids[7]]).fetch_one(&pool).await.unwrap();assert_eq!(sparelocks,0);

  let result=GameMessage::GameOver{winner_id:players[0].clone(),score:0,surrender:Some(crate::messages::SurrenderOutcome{player_id:players[1].clone(),survivors:selections[1].iter().map(|c|c.individual_id.clone()).collect(),casualties:vec![],reward_penalty_pending_balance:true,roster_persisted:false})};
  stage(&pool,&sid,&state,&result).await.unwrap();let receipt=finalize(&pool,&sid,&state,&result,false).await.unwrap();assert!(matches!(receipt,GameMessage::GameOver{surrender:Some(r),..}if r.roster_persisted));
  let outcome:serde_json::Value=sqlx::query_scalar("SELECT outcome FROM lab_matches WHERE id=$1").bind(&sid).fetch_one(&pool).await.unwrap();assert_eq!(outcome["state"]["equipped_skills"],serde_json::to_value(&state.equipped_skills).unwrap());
  // Two independent preparations race using disjoint living individuals.
  let make_app=||{let(tx,_)=broadcast::channel(100);AppState{connections:Mutex::new(HashMap::new()),tx,matches:Mutex::new(HashMap::new()),bot_matches:Mutex::new(HashMap::new()),matchmaker:Mutex::new(Matchmaker{enrolling:Default::default(),queue:VecDeque::new(),orders:HashMap::new(),loadouts:HashMap::new(),saved_choices:HashMap::new()}),#[cfg(any(feature="portable-lab",feature="durable-matches"))]checkpoint:crate::match_checkpoint::CheckpointStore::database(std::env::var("DATABASE_URL").expect("DB fixture requires DATABASE_URL")),pool:Some(pool.clone())}};
  let left=make_app();let right=make_app();
  let chosen=|owner:usize,slot:usize|vec![preparation::TrialChoice{individual_id:allids[owner*4+slot].to_string(),ability:SkillType::FiloEstocada}];
  join_selected(&left,&players[0],chosen(0,0)).await.unwrap();join_selected(&right,&players[0],chosen(0,1)).await.unwrap();
  let(a,b)=tokio::join!(join_selected(&left,&players[1],chosen(1,0)),join_selected(&right,&players[1],chosen(1,1)));
  assert_ne!(a.is_ok(),b.is_ok());
  let (race_sid,race_state)={let app=if a.is_ok(){&left}else{&right};let games=app.matches.lock().unwrap();let(id,g)=games.iter().next().unwrap();(id.clone(),g.state.clone())};
  let active:i64=sqlx::query_scalar("SELECT count(DISTINCT m.id)FROM lab_matches m JOIN lab_match_units u ON u.match_id=m.id WHERE u.player_id=ANY($1)AND m.state='active'").bind(&players.to_vec()).fetch_one(&pool).await.unwrap();assert_eq!(active,1);
  let locked:i64=sqlx::query_scalar("SELECT count(*)FROM lab_unit_locks WHERE entity_id=ANY($1)").bind(&allids).fetch_one(&pool).await.unwrap();assert_eq!(locked,2);
  let result=GameMessage::GameOver{winner_id:players[0].clone(),score:0,surrender:Some(crate::messages::SurrenderOutcome{player_id:players[1].clone(),survivors:race_state.teams[1].entities.iter().map(|e|e.id.clone()).collect(),casualties:vec![],reward_penalty_pending_balance:false,roster_persisted:false})};finalize(&pool,&race_sid,&race_state,&result,false).await.unwrap();
  for table in["lab_unit_locks","lab_outcome_units","lab_match_units","lab_pending_results"]{sqlx::query(&format!("DELETE FROM {table} WHERE match_id=$1")).bind(&race_sid).execute(&pool).await.unwrap();}sqlx::query("DELETE FROM lab_checkpoints WHERE match_id=$1").bind(&race_sid).execute(&pool).await.unwrap();sqlx::query("DELETE FROM lab_matches WHERE id=$1").bind(&race_sid).execute(&pool).await.unwrap();
  // Hold enrollment at the database boundary and repeat a request mid-pairing.
  let delayed=make_app();let mut blocker=pool.begin().await.unwrap();
  sqlx::query("SELECT id FROM lab_players WHERE id=$1 FOR UPDATE").bind(&players[0]).fetch_one(&mut *blocker).await.unwrap();
  join_selected(&delayed,&players[0],chosen(0,0)).await.unwrap();
  let pairing=join_selected(&delayed,&players[1],chosen(1,0));
  let repeat=async{
   for _ in 0..100{if delayed.matchmaker.lock().unwrap().queue.is_empty(){break;}tokio::time::sleep(std::time::Duration::from_millis(5)).await;}
   assert!(delayed.matchmaker.lock().unwrap().queue.is_empty());
   let duplicate=join_selected(&delayed,&players[0],chosen(0,1)).await;
   let residual=delayed.matchmaker.lock().unwrap().queue.len();
   blocker.commit().await.unwrap();(duplicate,residual)
  };
  let(paired,(duplicate,residual))=tokio::join!(pairing,repeat);paired.unwrap();
  assert!(duplicate.is_err(),"repeated enrollment must not requeue in-flight player");assert_eq!(residual,0);
  assert!(delayed.matchmaker.lock().unwrap().enrolling.is_empty());
  assert!(join_selected(&delayed,&players[0],chosen(0,1)).await.is_err());assert!(delayed.matchmaker.lock().unwrap().queue.is_empty());
  let delay_sid=delayed.matches.lock().unwrap().keys().next().unwrap().clone();
  for table in["lab_unit_locks","lab_match_units"]{sqlx::query(&format!("DELETE FROM {table} WHERE match_id=$1")).bind(&delay_sid).execute(&pool).await.unwrap();}sqlx::query("DELETE FROM lab_checkpoints WHERE match_id=$1").bind(&delay_sid).execute(&pool).await.unwrap();sqlx::query("DELETE FROM lab_matches WHERE id=$1").bind(&delay_sid).execute(&pool).await.unwrap();
  // Aborting the pairing future drops both reservations and rolls back SQL.
  let canceled=make_app();let mut cancellation_events=canceled.tx.subscribe();let mut blocker=pool.begin().await.unwrap();sqlx::query("SELECT id FROM lab_players WHERE id=$1 FOR UPDATE").bind(&players[0]).fetch_one(&mut *blocker).await.unwrap();
  join_selected(&canceled,&players[0],chosen(0,0)).await.unwrap();
  {
   let pending=join_selected(&canceled,&players[1],chosen(1,0));tokio::pin!(pending);
   tokio::select!{_= &mut pending=>panic!("enrollment should be blocked"),_=tokio::time::sleep(std::time::Duration::from_millis(30))=>{}}
   assert_eq!(canceled.matchmaker.lock().unwrap().enrolling.len(),2);
  }
  assert!(canceled.matchmaker.lock().unwrap().enrolling.is_empty());assert!(canceled.matchmaker.lock().unwrap().queue.is_empty());blocker.commit().await.unwrap();
  let mut notified=Vec::new();while let Ok(event)=cancellation_events.try_recv(){if matches!(event.message,GameMessage::ActionRejected{code,..}if code=="PreparationChanged"){notified.push(event.sender_id);}}notified.sort();let mut expected=players.to_vec();expected.sort();assert_eq!(notified,expected);
  // Clear this isolated fixture and its result, not any prior laboratory data.
  for table in ["lab_unit_locks","lab_outcome_units","lab_match_units","lab_pending_results"]{sqlx::query(&format!("DELETE FROM {} WHERE match_id=$1",table)).bind(&sid).execute(&pool).await.unwrap();}
  sqlx::query("DELETE FROM lab_checkpoints WHERE match_id=$1").bind(&sid).execute(&pool).await.unwrap();sqlx::query("DELETE FROM lab_matches WHERE id=$1").bind(&sid).execute(&pool).await.unwrap();
  for player in &players{sqlx::query("DELETE FROM lab_owned_units WHERE player_id=$1").bind(player).execute(&pool).await.unwrap();sqlx::query("DELETE FROM lab_players WHERE id=$1").bind(player).execute(&pool).await.unwrap();}
  for id in allids{sqlx::query("DELETE FROM entities WHERE id=$1").bind(id).execute(&pool).await.unwrap();}
 }
}

#[cfg(test)]mod depleted_squad_tests{
 use super::super::*;
 #[tokio::test]
 #[ignore="requires isolated laboratory PostgreSQL"]
 async fn depleted_saved_squads_enter_without_replacement_and_preserve_casualties(){
  let pool=sqlx::PgPool::connect(&std::env::var("DATABASE_URL").unwrap()).await.unwrap();
  let(tx,_)=broadcast::channel(100);let app=AppState{connections:Mutex::new(HashMap::new()),tx,matches:Mutex::new(HashMap::new()),bot_matches:Mutex::new(HashMap::new()),matchmaker:Mutex::new(Matchmaker{enrolling:Default::default(),queue:VecDeque::new(),orders:HashMap::new(),loadouts:HashMap::new(),saved_choices:HashMap::new()}),#[cfg(any(feature="portable-lab",feature="durable-matches"))]checkpoint:crate::match_checkpoint::CheckpointStore::database(std::env::var("DATABASE_URL").expect("DB fixture requires DATABASE_URL")),pool:Some(pool.clone())};
  let prefix=format!("depleted_{}",rand::random::<u64>());let players=[format!("{prefix}a"),format!("{prefix}b")];let mut choices=[Vec::new(),Vec::new()];let mut allids=Vec::new();let mut deadids=Vec::new();
  for(i,player)in players.iter().enumerate(){
   sqlx::query("INSERT INTO lab_players(id)VALUES($1)").bind(player).execute(&pool).await.unwrap();
   for n in 0..3{
    let id:i32=sqlx::query_scalar("INSERT INTO entities(shape_type,hp_gen,speed_gen,power_gen,energy_gen)VALUES('triangle',100,10,20,30)RETURNING id").fetch_one(&pool).await.unwrap();allids.push(id);
    let alive=n<=i;sqlx::query("INSERT INTO lab_owned_units(entity_id,player_id,life_state)VALUES($1,$2,$3)").bind(id).bind(player).bind(if alive{"alive"}else{"dead"}).execute(&pool).await.unwrap();
    if alive{choices[i].push(preparation::TrialChoice{individual_id:id.to_string(),ability:if n==0{SkillType::FiloEstocada}else{SkillType::FiloTorbellino}})}else{deadids.push(id)}
   }
  }
  assert!(join_selected(&app,&players[0],vec![]).await.is_err());let oversized=vec![choices[0][0].clone();4];assert!(join_selected(&app,&players[0],oversized).await.is_err());
  let strong:i32=choices[0][0].individual_id.parse().unwrap();sqlx::query("UPDATE entities SET hp_gen=150.75 WHERE id=$1").bind(strong).execute(&pool).await.unwrap();
  let report=inspect(&pool,&players[0]).await.unwrap();let shown=report["units"].as_array().unwrap().iter().find(|u|u["id"]==strong).unwrap();assert_eq!(shown["combat_hp"],150);assert_eq!(shown["combat_ap"],4);
  join_selected(&app,&players[0],choices[0].clone()).await.unwrap();join_selected(&app,&players[1],choices[1].clone()).await.unwrap();
  let(sid,mut state)={let games=app.matches.lock().unwrap();let(sid,g)=games.iter().next().unwrap();(sid.clone(),g.state.clone())};
  assert_eq!(state.entities.iter().find(|e|e.id==strong.to_string()).unwrap().hp,shown["combat_hp"].as_i64().unwrap()as i32);
  assert_eq!(state.teams[0].entities.len(),1);assert_eq!(state.teams[1].entities.len(),2);assert_eq!(state.entities.len(),3);assert_eq!(state.equipped_skills.len(),3);
  let locked:i64=sqlx::query_scalar("SELECT count(*)FROM lab_unit_locks WHERE match_id=$1").bind(&sid).fetch_one(&pool).await.unwrap();assert_eq!(locked,3);
  for id in &deadids{assert!(!state.entities.iter().any(|e|e.id==id.to_string()));}
  state.entities.iter_mut().find(|e|e.id==choices[1][0].individual_id).unwrap().hp=0;
  for team in &mut state.teams{for e in &mut team.entities{*e=state.entities.iter().find(|x|x.id==e.id).unwrap().clone();}}
  let result=GameMessage::GameOver{winner_id:players[0].clone(),score:0,surrender:Some(crate::messages::SurrenderOutcome{player_id:players[1].clone(),survivors:vec![choices[1][1].individual_id.clone()],casualties:vec![choices[1][0].individual_id.clone()],reward_penalty_pending_balance:false,roster_persisted:false})};
  assert!(finalize(&pool,&sid,&state,&result,true).await.is_err());let initial_living:i64=sqlx::query_scalar("SELECT count(*)FROM lab_owned_units WHERE player_id=ANY($1)AND life_state='alive'").bind(&players.to_vec()).fetch_one(&pool).await.unwrap();assert_eq!(initial_living,3);
  finalize(&pool,&sid,&state,&result,false).await.unwrap();finalize(&pool,&sid,&state,&result,false).await.unwrap();
  let living:i64=sqlx::query_scalar("SELECT count(*)FROM lab_owned_units WHERE player_id=ANY($1)AND life_state='alive'").bind(&players.to_vec()).fetch_one(&pool).await.unwrap();assert_eq!(living,2);
  let total:i64=sqlx::query_scalar("SELECT count(*)FROM lab_owned_units WHERE player_id=ANY($1)").bind(&players.to_vec()).fetch_one(&pool).await.unwrap();assert_eq!(total,6);
  let outcomes:i64=sqlx::query_scalar("SELECT count(*)FROM lab_outcome_units WHERE match_id=$1").bind(&sid).fetch_one(&pool).await.unwrap();assert_eq!(outcomes,3);
  let locks:i64=sqlx::query_scalar("SELECT count(*)FROM lab_unit_locks WHERE match_id=$1").bind(&sid).fetch_one(&pool).await.unwrap();assert_eq!(locks,0);
  for table in["lab_unit_locks","lab_outcome_units","lab_match_units","lab_pending_results"]{sqlx::query(&format!("DELETE FROM {table} WHERE match_id=$1")).bind(&sid).execute(&pool).await.unwrap();}
  sqlx::query("DELETE FROM lab_checkpoints WHERE match_id=$1").bind(&sid).execute(&pool).await.unwrap();sqlx::query("DELETE FROM lab_matches WHERE id=$1").bind(&sid).execute(&pool).await.unwrap();for p in &players{sqlx::query("DELETE FROM lab_owned_units WHERE player_id=$1").bind(p).execute(&pool).await.unwrap();sqlx::query("DELETE FROM lab_players WHERE id=$1").bind(p).execute(&pool).await.unwrap();}for id in allids{sqlx::query("DELETE FROM entities WHERE id=$1").bind(id).execute(&pool).await.unwrap();}
 }
}

#[cfg(test)]mod saved_cooperation_tests{
 use super::super::*;
 #[tokio::test]
 #[ignore="requires isolated laboratory PostgreSQL"]
 async fn repeated_saved_circles_keep_distinct_equipment_through_cooperation_and_result(){
  let pool=sqlx::PgPool::connect(&std::env::var("DATABASE_URL").unwrap()).await.unwrap();
  let prefix=format!("coop_{}",rand::random::<u64>());let players=[format!("{prefix}a"),format!("{prefix}b")];let mut ids=Vec::new();
  for player in &players{sqlx::query("INSERT INTO lab_players(id)VALUES($1)").bind(player).execute(&pool).await.unwrap();}
  // The two circles are different saved individuals, not interchangeable slots.
  for(owner,shape)in[(0,"circle"),(0,"circle"),(0,"triangle"),(1,"triangle"),(1,"square"),(1,"circle")]{
   let id:i32=sqlx::query_scalar("INSERT INTO entities(shape_type,hp_gen,speed_gen,power_gen,energy_gen)VALUES($1,100,10,20,30)RETURNING id").bind(shape).fetch_one(&pool).await.unwrap();ids.push(id);
   sqlx::query("INSERT INTO lab_owned_units(entity_id,player_id)VALUES($1,$2)").bind(id).bind(&players[owner]).execute(&pool).await.unwrap();
  }
  let skills=[SkillType::OrbeTeleport,SkillType::OrbeSingularidad,SkillType::FiloEstocada,SkillType::FiloEstocada,SkillType::PlacaFortaleza,SkillType::OrbeSingularidad];
  // Reverse the circles relative to insertion order. Equipment stays keyed to ID.
  let own=vec![1,0,2].into_iter().map(|i|preparation::TrialChoice{individual_id:ids[i].to_string(),ability:skills[i]}).collect::<Vec<_>>();
  let rival=(3..6).map(|i|preparation::TrialChoice{individual_id:ids[i].to_string(),ability:skills[i]}).collect::<Vec<_>>();
  for pull in [false,true]{
   let(tx,_)=broadcast::channel(100);let app=AppState{connections:Mutex::new(HashMap::new()),tx,matches:Mutex::new(HashMap::new()),bot_matches:Mutex::new(HashMap::new()),matchmaker:Mutex::new(Matchmaker{enrolling:Default::default(),queue:VecDeque::new(),orders:HashMap::new(),loadouts:HashMap::new(),saved_choices:HashMap::new()}),#[cfg(any(feature="portable-lab",feature="durable-matches"))]checkpoint:crate::match_checkpoint::CheckpointStore::database(std::env::var("DATABASE_URL").expect("DB fixture requires DATABASE_URL")),pool:Some(pool.clone())};
   join_selected(&app,&players[0],own.clone()).await.unwrap();join_selected(&app,&players[1],rival.clone()).await.unwrap();
   let sid=app.matches.lock().unwrap().keys().next().unwrap().clone();
   assert!(app.matches.lock().unwrap()[&sid].state.entities.iter().all(|e|e.hp==100));
   {let mut games=app.matches.lock().unwrap();let s=&mut games.get_mut(&sid).unwrap().state;
    assert_eq!(s.entities.iter().map(|e|e.id.clone()).collect::<Vec<_>>(),[1,0,2,3,4,5].map(|i|ids[i].to_string()));
    // Test-only placement, not a new deployment rule or a client-controlled setup.
    let positions=[(2,5),(3,3),(1,4),(6,3),(10,7),(9,8)];for e in &mut s.entities{let i=ids.iter().position(|id|id.to_string()==e.id).unwrap();(e.x,e.y)=positions[i];}
    for t in &mut s.teams{for e in &mut t.entities{*e=s.entities.iter().find(|u|u.id==e.id).unwrap().clone();}}
   }
   let act=|i:usize,kind:crate::messages::ActionType|app.process_action(Envelope{sender_id:players[0].clone(),message:GameMessage::Action(crate::messages::Action{entity_id:ids[i].to_string(),action_type:kind})},&sid);
   let snapshot=||app.matches.lock().unwrap()[&sid].state.clone();let target=ids[3].to_string();
   if pull{act(1,crate::messages::ActionType::SkillQ{target_id:target.clone()});}
   act(1,crate::messages::ActionType::EndTurn);
   // Wrong circle's Q is not silently treated as the other circle's equipment.
   let before=serde_json::to_value(snapshot()).unwrap();act(0,crate::messages::ActionType::SkillQ{target_id:target.clone()});assert_eq!(before,serde_json::to_value(snapshot()).unwrap());
   act(0,crate::messages::ActionType::SkillE{target_id:target.clone()});let swapped=snapshot();
   let enemy=swapped.entities.iter().find(|e|e.id==target).unwrap();assert_eq!((enemy.x,enemy.y),if pull{(2,5)}else{(6,3)});
   assert_eq!(swapped.entities.iter().find(|e|e.id==ids[0].to_string()).unwrap().ap,if pull{2}else{4});
   act(0,crate::messages::ActionType::EndTurn);act(2,crate::messages::ActionType::Move{x:1,y:5});act(2,crate::messages::ActionType::SkillQ{target_id:target.clone()});
   let state=snapshot();assert_eq!(state.entities.iter().find(|e|e.id==target).unwrap().hp,if pull{if std::env::var("MEOW_SYN_OFF").is_ok(){25}else{33}}else{100}); /* 75 base damage -10% from saved-team pair synergies */
   for(i,id)in ids.iter().enumerate(){assert_eq!(state.equipped_skills[&id.to_string()],skills[i]);}
   let result=GameMessage::GameOver{winner_id:players[0].clone(),score:0,surrender:Some(crate::messages::SurrenderOutcome{player_id:players[1].clone(),survivors:ids[3..].iter().map(|id|id.to_string()).collect(),casualties:vec![],reward_penalty_pending_balance:false,roster_persisted:false})};
   stage(&pool,&sid,&state,&result).await.unwrap();let receipt=finalize(&pool,&sid,&state,&result,false).await.unwrap();assert!(matches!(receipt,GameMessage::GameOver{surrender:Some(r),..}if r.roster_persisted));
   let saved:serde_json::Value=sqlx::query_scalar("SELECT outcome FROM lab_matches WHERE id=$1").bind(&sid).fetch_one(&pool).await.unwrap();assert_eq!(saved["state"],serde_json::to_value(&state).unwrap());
   let locks:i64=sqlx::query_scalar("SELECT count(*) FROM lab_unit_locks WHERE match_id=$1").bind(&sid).fetch_one(&pool).await.unwrap();assert_eq!(locks,0);
   for table in["lab_unit_locks","lab_outcome_units","lab_match_units","lab_pending_results"]{sqlx::query(&format!("DELETE FROM {table} WHERE match_id=$1")).bind(&sid).execute(&pool).await.unwrap();}sqlx::query("DELETE FROM lab_checkpoints WHERE match_id=$1").bind(&sid).execute(&pool).await.unwrap();sqlx::query("DELETE FROM lab_matches WHERE id=$1").bind(&sid).execute(&pool).await.unwrap();
  }
  // Normal deployment, no position/stat rewrite. Walk both supporting individuals
  // into place over complete rounds, with legal opponent passes.
  let(tx,mut events)=broadcast::channel(100);let app=AppState{connections:Mutex::new(HashMap::new()),tx,matches:Mutex::new(HashMap::new()),bot_matches:Mutex::new(HashMap::new()),matchmaker:Mutex::new(Matchmaker{enrolling:Default::default(),queue:VecDeque::new(),orders:HashMap::new(),loadouts:HashMap::new(),saved_choices:HashMap::new()}),#[cfg(any(feature="portable-lab",feature="durable-matches"))]checkpoint:crate::match_checkpoint::CheckpointStore::database(std::env::var("DATABASE_URL").expect("DB fixture requires DATABASE_URL")),pool:Some(pool.clone())};
  join_selected(&app,&players[0],own.clone()).await.unwrap();join_selected(&app,&players[1],rival.clone()).await.unwrap();let sid=app.matches.lock().unwrap().keys().next().unwrap().clone();
  use crate::messages::{Action,ActionType};
  let snapshot=||app.matches.lock().unwrap()[&sid].state.clone();
  let act=|i:usize,kind:ActionType|{let before=snapshot();app.process_action(Envelope{sender_id:players[if i<3{0}else{1}].clone(),message:GameMessage::Action(Action{entity_id:ids[i].to_string(),action_type:kind})},&sid);let after=snapshot();assert!(after.tick>before.tick,"rejected normal-deployment action by individual {i}");};
  let initial=snapshot();assert_eq!((initial.entities[0].x,initial.entities[0].y),(2,2));assert_eq!((initial.entities[3].x,initial.entities[3].y),(9,7));
  for (teleport_path,filo_path)in[(vec![(4,2),(5,2),(6,2),(7,2)],vec![(3,3),(4,3),(5,3),(6,3)]),(vec![(8,2),(8,3),(8,4),(8,5)],vec![(7,3),(7,4),(7,5)])]{
   act(1,ActionType::EndTurn);for(x,y)in teleport_path{act(0,ActionType::Move{x,y});}for(x,y)in filo_path{act(2,ActionType::Move{x,y});}if snapshot().current_turn==ids[2].to_string(){act(2,ActionType::EndTurn);}for i in 3..6{act(i,ActionType::EndTurn);}
  }
  act(1,ActionType::EndTurn);let target=ids[3].to_string();
  // Counterfactual from exactly the reached state, not another hand-placed board.
  let reached=snapshot();let(tx,_)=broadcast::channel(100);let mut games=HashMap::new();games.insert(sid.clone(),Match{practice_player:None,state:reached.clone(),players:players.to_vec()});
  let control=AppState{connections:Mutex::new(HashMap::new()),tx,matches:Mutex::new(games),bot_matches:Mutex::new(HashMap::new()),matchmaker:Mutex::new(Matchmaker{enrolling:Default::default(),queue:VecDeque::new(),orders:HashMap::new(),loadouts:HashMap::new(),saved_choices:HashMap::new()}),#[cfg(any(feature="portable-lab",feature="durable-matches"))]checkpoint:crate::match_checkpoint::CheckpointStore::memory_fixture(),pool:None};
  for(i,kind)in[(0,ActionType::EndTurn),(2,ActionType::SkillQ{target_id:target.clone()})]{control.process_action(Envelope{sender_id:players[0].clone(),message:GameMessage::Action(Action{entity_id:ids[i].to_string(),action_type:kind})},&sid);}
  assert_eq!(control.matches.lock().unwrap()[&sid].state.entities.iter().find(|e|e.id==target).unwrap().hp,100);
  act(0,ActionType::SkillE{target_id:target.clone()});act(0,ActionType::EndTurn);act(2,ActionType::SkillQ{target_id:target.clone()});
  let final_state=snapshot();let enemy=final_state.entities.iter().find(|e|e.id==target).unwrap();assert_eq!((enemy.x,enemy.y,enemy.hp),(9,5,if std::env::var("MEOW_SYN_OFF").is_ok(){65}else{69}));assert_eq!(final_state.equipped_skills,reached.equipped_skills);
  while let Ok(event)=events.try_recv(){assert!(!matches!(event.message,GameMessage::ActionRejected{..}),"normal walk must contain only accepted actions");}
  // Finish through the ordinary action engine, rather than submitting a forged result.
  for _ in 0..600{
   let before=snapshot();let owner=before.teams.iter().find(|t|t.entities.iter().any(|e|e.id==before.current_turn)).unwrap().player_id.clone();let(entity,kind)=trial_practice::choose(&before,&owner).unwrap();
   app.process_action(Envelope{sender_id:owner.clone(),message:GameMessage::Action(Action{entity_id:entity.clone(),action_type:kind})},&sid);
   if !app.matches.lock().unwrap().contains_key(&sid){break;}
   if snapshot().tick==before.tick{app.process_action(Envelope{sender_id:owner,message:GameMessage::Action(Action{entity_id:entity,action_type:ActionType::EndTurn})},&sid);}
  }
  assert!(!app.matches.lock().unwrap().contains_key(&sid),"encounter must finish within regression budget");
  let mut end=None;let mut last=None;while let Ok(event)=events.try_recv(){match event.message{GameMessage::GameState(state)=>last=Some(state),message@GameMessage::GameOver{..}|message@GameMessage::MatchDraw{..}=>end=Some(message),_=>{}}}
  let result=end.unwrap();let last=last.unwrap();println!("Normal deployment: cooperation reached at tick {}, encounter ended at tick {}, result {:?}",final_state.tick,last.tick,result);stage(&pool,&sid,&last,&result).await.unwrap();finalize(&pool,&sid,&last,&result,false).await.unwrap();
  let saved:serde_json::Value=sqlx::query_scalar("SELECT outcome FROM lab_matches WHERE id=$1").bind(&sid).fetch_one(&pool).await.unwrap();assert_eq!(saved["state"]["equipped_skills"],serde_json::to_value(&last.equipped_skills).unwrap());
  let locks:i64=sqlx::query_scalar("SELECT count(*)FROM lab_unit_locks WHERE match_id=$1").bind(&sid).fetch_one(&pool).await.unwrap();assert_eq!(locks,0);
  for table in["lab_unit_locks","lab_outcome_units","lab_match_units","lab_pending_results"]{sqlx::query(&format!("DELETE FROM {table} WHERE match_id=$1")).bind(&sid).execute(&pool).await.unwrap();}sqlx::query("DELETE FROM lab_checkpoints WHERE match_id=$1").bind(&sid).execute(&pool).await.unwrap();sqlx::query("DELETE FROM lab_matches WHERE id=$1").bind(&sid).execute(&pool).await.unwrap();
  for player in &players{sqlx::query("DELETE FROM lab_owned_units WHERE player_id=$1").bind(player).execute(&pool).await.unwrap();sqlx::query("DELETE FROM lab_players WHERE id=$1").bind(player).execute(&pool).await.unwrap();}for id in ids{sqlx::query("DELETE FROM entities WHERE id=$1").bind(id).execute(&pool).await.unwrap();}
 }
}

#[cfg(test)]mod active_saved_opposition_tests{
 use super::super::*;
 use crate::messages::{Action,ActionType};
 fn followup_reachable(state:&GameState,filo:&str,target:&str)->bool{
  let a=state.entities.iter().find(|e|e.id==filo).unwrap();let b=state.entities.iter().find(|e|e.id==target).unwrap();
  if a.hp<=0||b.hp<=0||a.skill_cooldowns.get(&SkillType::FiloEstocada).copied().unwrap_or(0)>1{return false;}
  // Exact legal movement search, retaining two AP for Estocada on activation.
  let mut seen=std::collections::HashSet::from([(a.x,a.y)]);let mut q=VecDeque::from([(a.x,a.y,0)]);
  while let Some((x,y,cost))=q.pop_front(){if(x-b.x).abs()+(y-b.y).abs()==1{return true;}if cost==2{continue;}
   for(nx,ny)in[(x+1,y),(x-1,y),(x,y+1),(x,y-1)]{if(0..12).contains(&nx)&&(0..10).contains(&ny)&&!trial_terrain::blocked(state,nx,ny)&&!state.trial_pits.contains(&(nx,ny))&&!state.entities.iter().any(|e|e.hp>0&&e.id!=filo&&e.x==nx&&e.y==ny)&&seen.insert((nx,ny)){q.push_back((nx,ny,cost+1));}}
  }false
 }
 #[tokio::test]
 #[ignore="requires isolated laboratory PostgreSQL"]
 async fn normal_saved_roster_with_active_opposition_records_cooperation_opportunities(){
  let pool=sqlx::PgPool::connect(&std::env::var("DATABASE_URL").unwrap()).await.unwrap();
  for policy in 0..3{let exploit=policy==1;let suppress=policy==2;
   let prefix=format!("active_{}",rand::random::<u64>());let players=[format!("{prefix}a"),format!("{prefix}b")];let mut ids=Vec::new();let mut choices=[Vec::new(),Vec::new()];
   for player in &players{sqlx::query("INSERT INTO lab_players(id)VALUES($1)").bind(player).execute(&pool).await.unwrap();}
   for(owner,shape,ability)in[(0,"circle",SkillType::OrbeSingularidad),(0,"circle",SkillType::OrbeTeleport),(0,"triangle",SkillType::FiloEstocada),(1,"triangle",SkillType::FiloEstocada),(1,"square",SkillType::PlacaFortaleza),(1,"circle",SkillType::OrbeSingularidad)]{
    let id:i32=sqlx::query_scalar("INSERT INTO entities(shape_type,hp_gen,speed_gen,power_gen,energy_gen)VALUES($1,100,10,20,30)RETURNING id").bind(shape).fetch_one(&pool).await.unwrap();ids.push(id);sqlx::query("INSERT INTO lab_owned_units(entity_id,player_id)VALUES($1,$2)").bind(id).bind(&players[owner]).execute(&pool).await.unwrap();choices[owner].push(preparation::TrialChoice{individual_id:id.to_string(),ability});
   }
   let(tx,mut events)=broadcast::channel(100);let app=AppState{connections:Mutex::new(HashMap::new()),tx,matches:Mutex::new(HashMap::new()),bot_matches:Mutex::new(HashMap::new()),matchmaker:Mutex::new(Matchmaker{enrolling:Default::default(),queue:VecDeque::new(),orders:HashMap::new(),loadouts:HashMap::new(),saved_choices:HashMap::new()}),#[cfg(any(feature="portable-lab",feature="durable-matches"))]checkpoint:crate::match_checkpoint::CheckpointStore::database(std::env::var("DATABASE_URL").expect("DB fixture requires DATABASE_URL")),pool:Some(pool.clone())};
   join_selected(&app,&players[0],choices[0].clone()).await.unwrap();join_selected(&app,&players[1],choices[1].clone()).await.unwrap();let sid=app.matches.lock().unwrap().keys().next().unwrap().clone();
   let equipment=app.matches.lock().unwrap()[&sid].state.equipped_skills.clone();let mut opportunities=0;let mut used=0;let mut followups=0;let mut planned:Option<String>=None;let mut accepted=0;let mut rejected=0;let mut last=None;let mut result=None;
   for _ in 0..600{
    let Some(state)=app.matches.lock().unwrap().get(&sid).map(|g|g.state.clone())else{break;};
    let owner=state.teams.iter().find(|t|t.entities.iter().any(|e|e.id==state.current_turn)).unwrap().player_id.clone();let(actor,mut kind)=trial_practice::choose(&state,&owner).unwrap();
    if actor==ids[1].to_string(){
     for enemy in &state.teams[1].entities{
      if followup_reachable(&state,&ids[2].to_string(),&enemy.id){continue;}
      let mut after=state.clone();if execute_skill(&mut after,&actor,&enemy.id,SkillType::OrbeTeleport).is_ok()&&followup_reachable(&after,&ids[2].to_string(),&enemy.id){
       opportunities+=1;println!("Opportunity policy={policy} tick={} enemy={} before=({},{}), after=({},{})",state.tick,enemy.id,enemy.x,enemy.y,after.entities.iter().find(|e|e.id==enemy.id).unwrap().x,after.entities.iter().find(|e|e.id==enemy.id).unwrap().y);
       if exploit{kind=ActionType::SkillE{target_id:enemy.id.clone()};planned=Some(enemy.id.clone());used+=1;}if suppress{kind=ActionType::EndTurn;}break;
      }
     }
    }
    if actor==ids[2].to_string(){if let Some(target)=planned.clone(){
     let a=state.entities.iter().find(|e|e.id==actor).unwrap();let b=state.entities.iter().find(|e|e.id==target).unwrap();
     if b.hp>0&&a.ap>=2{let mut q=VecDeque::from([(a.x,a.y,None,0)]);let mut seen=std::collections::HashSet::from([(a.x,a.y)]);
      while let Some((x,y,first,cost))=q.pop_front(){if(x-b.x).abs()+(y-b.y).abs()==1{kind=if let Some((x,y))=first{ActionType::Move{x,y}}else{planned=None;followups+=1;ActionType::SkillQ{target_id:target.clone()}};break;}if cost>=a.ap-2{continue;}
       for(nx,ny)in[(x+1,y),(x-1,y),(x,y+1),(x,y-1)]{if(0..12).contains(&nx)&&(0..10).contains(&ny)&&!state.entities.iter().any(|e|e.hp>0&&e.id!=actor&&e.x==nx&&e.y==ny)&&seen.insert((nx,ny)){q.push_back((nx,ny,first.or(Some((nx,ny))),cost+1));}}
      }
     }
    }}
    if actor==ids[1].to_string()&&state.tick==28{println!("Actual Orbe choice policy={policy}: {kind:?}");}
    let followup_target=if actor==ids[2].to_string(){if let ActionType::SkillQ{target_id}=&kind{Some(target_id.clone())}else{None}}else{None};
    app.process_action(Envelope{sender_id:owner.clone(),message:GameMessage::Action(Action{entity_id:actor.clone(),action_type:kind})},&sid);
    if let Some(target)=followup_target{if let Some(after)=app.matches.lock().unwrap().get(&sid){let before_hp=state.entities.iter().find(|e|e.id==target).unwrap().hp;let after_hp=after.state.entities.iter().find(|e|e.id==target).unwrap().hp;println!("Filo hit policy={policy} tick={} target={target} hp={before_hp}->{after_hp}",state.tick);}}
    if let Some(after)=app.matches.lock().unwrap().get(&sid){assert_eq!(after.state.equipped_skills,equipment);if after.state.tick>state.tick{accepted+=1;}else{rejected+=1;}}
    let stalled=app.matches.lock().unwrap().get(&sid).is_some_and(|g|g.state.tick==state.tick);if stalled{app.process_action(Envelope{sender_id:owner,message:GameMessage::Action(Action{entity_id:actor,action_type:ActionType::EndTurn})},&sid);}
    while let Ok(event)=events.try_recv(){match event.message{GameMessage::GameState(s)=>last=Some(s),message@GameMessage::GameOver{..}|message@GameMessage::MatchDraw{..}=>result=Some(message),_=>{}}}
   }
   if exploit{assert!(used>0&&followups>0);}
   assert!(!app.matches.lock().unwrap().contains_key(&sid));let result=result.unwrap();let last=last.unwrap();println!("Active opposition policy={policy}: opportunities={opportunities}, used={used}, followups={followups}, accepted={accepted}, rejected={rejected}, ticks={}, result={result:?}",last.tick);
   stage(&pool,&sid,&last,&result).await.unwrap();finalize(&pool,&sid,&last,&result,false).await.unwrap();
   let saved:serde_json::Value=sqlx::query_scalar("SELECT outcome FROM lab_matches WHERE id=$1").bind(&sid).fetch_one(&pool).await.unwrap();assert_eq!(saved["state"],serde_json::to_value(&last).unwrap());
   let locks:i64=sqlx::query_scalar("SELECT count(*)FROM lab_unit_locks WHERE match_id=$1").bind(&sid).fetch_one(&pool).await.unwrap();assert_eq!(locks,0);
   for table in["lab_unit_locks","lab_outcome_units","lab_match_units","lab_pending_results"]{sqlx::query(&format!("DELETE FROM {table} WHERE match_id=$1")).bind(&sid).execute(&pool).await.unwrap();}sqlx::query("DELETE FROM lab_checkpoints WHERE match_id=$1").bind(&sid).execute(&pool).await.unwrap();sqlx::query("DELETE FROM lab_matches WHERE id=$1").bind(&sid).execute(&pool).await.unwrap();
   for player in &players{sqlx::query("DELETE FROM lab_owned_units WHERE player_id=$1").bind(player).execute(&pool).await.unwrap();sqlx::query("DELETE FROM lab_players WHERE id=$1").bind(player).execute(&pool).await.unwrap();}for id in ids{sqlx::query("DELETE FROM entities WHERE id=$1").bind(id).execute(&pool).await.unwrap();}
  }
 }

}
