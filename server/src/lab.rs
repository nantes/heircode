//! Explicit loopback-only laboratory adapter. No account authentication or economy.
use super::*;
use sqlx::Row;

pub fn enabled() -> bool { std::env::var("MEOW_LAB").as_deref() == Ok("1") }

pub async fn selectable(pool: &sqlx::PgPool, player: &str, entity: i32) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM lab_owned_units o JOIN entities e ON e.id=o.entity_id WHERE o.player_id=$1 AND e.id=$2 AND o.life_state='alive' AND NOT e.is_retired)")
        .bind(player).bind(entity).fetch_one(pool).await
}

pub(crate) async fn join(state: &AppState, player: &str) -> Result<(), String> {join_inner(state,player,None).await}
pub(crate) async fn join_selected(state:&AppState,player:&str,choices:Vec<preparation::TrialChoice>)->Result<(),String>{
    if choices.is_empty()||choices.len()>3{return Err("Trial requires one to three chosen individuals".into())}
    if state.matches.lock().unwrap().values().any(|game|game.players.iter().any(|p|p==player)){return Err("Already in a match".into())}
    preparation::prepare_saved_trial(state.pool.as_ref().ok_or("No database")?,player,choices.clone()).await?;
    join_inner(state,player,Some(choices)).await
}
async fn join_inner(state:&AppState,player:&str,choices:Option<Vec<preparation::TrialChoice>>)->Result<(),String>{
    if std::env::var("MEOW_LAB_PRACTICE_PLAYER").as_deref()==Ok(player){return Err("Configured practice opponent is reserved".into());}
    let pool=state.pool.as_ref().ok_or("no database")?;
    let known: bool=sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM lab_players WHERE id=$1)").bind(player).fetch_one(pool).await.map_err(|e| e.to_string())?;
    if !known { return Err("not a configured lab player".into()); }
    let pair={
        let mut mm=state.matchmaker.lock().unwrap();
        if mm.enrolling.contains(player){return Err("Preparation already entering a match".into());}
        if state.matches.lock().unwrap().values().any(|game|game.players.iter().any(|p|p==player)){return Err("Already in a match".into());}
        if !mm.queue.iter().any(|p|p==player) {if let Some(choices)=choices{mm.saved_choices.insert(player.into(),choices);}mm.queue.push_back(player.into());}
        let pair=(0..mm.queue.len()).find_map(|i|((i+1)..mm.queue.len()).find(|&j|mm.saved_choices.contains_key(&mm.queue[i])==mm.saved_choices.contains_key(&mm.queue[j])).map(|j|(i,j)));
        let Some((i,j))=pair else{return Ok(())};let second=mm.queue.remove(j).unwrap();let first=mm.queue.remove(i).unwrap();
        let selections=[mm.saved_choices.remove(&first),mm.saved_choices.remove(&second)];
        mm.enrolling.insert(first.clone());mm.enrolling.insert(second.clone());
        (first,second,selections)
    };
    enroll_pair(state,pair,None).await
}
async fn enroll_pair(state:&AppState,pair:(String,String,[Option<Vec<preparation::TrialChoice>>;2]),bot:Option<String>)->Result<(),String>{
    let pool=state.pool.as_ref().ok_or("no database")?;
    // RAII also releases reservations if a socket closes and aborts this future.
    struct Enrollment<'a>{state:&'a AppState,players:[String;2],finished:bool}
    impl Drop for Enrollment<'_>{fn drop(&mut self){let mut mm=self.state.matchmaker.lock().unwrap();for player in &self.players{mm.enrolling.remove(player);}drop(mm);if !self.finished{for player in &self.players{self.state.reject_action(player,"preparation","PreparationChanged");}}}}
    let mut enrollment=Enrollment{state,players:[pair.0.clone(),pair.1.clone()],finished:false};
    let outcome=async {
    let sid=format!("lab_{:032x}",rand::random::<u128>());
    let mut tx=pool.begin().await.map_err(|e|e.to_string())?;
    // Serialize enrollment by player as well as individual. Otherwise two
    // concurrent preparations could enter disjoint units of the same roster.
    let mut players=[pair.0.as_str(),pair.1.as_str()];players.sort();
    for player in players{
        sqlx::query("SELECT id FROM lab_players WHERE id=$1 FOR UPDATE").bind(player).fetch_one(&mut *tx).await.map_err(|e|e.to_string())?;
        let active:bool=sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM lab_matches m JOIN lab_match_units u ON u.match_id=m.id WHERE u.player_id=$1 AND m.state='active')").bind(player).fetch_one(&mut *tx).await.map_err(|e|e.to_string())?;
        if active{return Err("Player already has an active laboratory match".into());}
    }
    let club_a=crate::club::load_tx(&mut tx,&pair.0).await?;let club_b=crate::club::load_tx(&mut tx,&pair.1).await?;
    if let Some(c)=club_a.as_ref(){if c.competition.mode!="friendly"&&bot.is_some(){let expected=crate::club::schedule_key(&pair.0,c);if pair.1!=expected{return Err("Calendario cambió antes de confirmar el encuentro".into())}}}
    for (i,c) in [club_a.as_ref(),club_b.as_ref()].iter().enumerate(){if let Some(c)=c{if let Some(choices)=&pair.2[i]{crate::club::validate_club(c,choices)?;}}}
    sqlx::query("INSERT INTO lab_matches(id,state) VALUES($1,'active')").bind(&sid).execute(&mut *tx).await.map_err(|e|e.to_string())?;
    let mut teams=Vec::new(); let mut all=Vec::new();let mut equipment=HashMap::new();let mut combat_genes=HashMap::new();
    for (i,p) in [&pair.0,&pair.1].iter().enumerate() {
        let mut rows=sqlx::query("SELECT e.id,e.shape_type,e.hp_gen,e.speed_gen,e.power_gen,e.energy_gen FROM lab_owned_units o JOIN entities e ON e.id=o.entity_id WHERE o.player_id=$1 AND o.life_state='alive' AND NOT e.is_retired ORDER BY e.id FOR UPDATE OF o")
            .bind(p).fetch_all(&mut *tx).await.map_err(|e|e.to_string())?;
        if let Some(choices)=&pair.2[i] {
            // Recheck while ownership rows are locked; no stale preparation may enter.
            if choices.iter().any(|choice|!rows.iter().any(|row|row.get::<i32,_>("id").to_string()==choice.individual_id)){return Err("Chosen individual is no longer available".into())}
            rows.retain(|row|choices.iter().any(|choice|choice.individual_id==row.get::<i32,_>("id").to_string()));
            rows.sort_by_key(|row|choices.iter().position(|choice|choice.individual_id==row.get::<i32,_>("id").to_string()).unwrap());
            let roster=rows.iter().map(|row|{
                let shape:String=row.get("shape_type");let shape=match shape.as_str(){"triangle"=>ShapeType::Triangle,"square"=>ShapeType::Square,_=>ShapeType::Circle};
                preparation::AvailableIndividual{id:row.get::<i32,_>("id").to_string(),owner:p.to_string(),shape,alive:true,retired:false,locked:false}
            }).collect::<Vec<_>>();
            let prepared=preparation::prepare(p,&roster,choices.clone()).map_err(|e|format!("{:?}",e))?;
            if lab_equipment::enabled(){lab_equipment::snapshot(&mut tx,&sid,p,choices).await?;}
            equipment.extend(prepared.equipment());
        }
        // A fixed three-unit roster is only the fixture boundary, not a rule for depleted teams.
        if lab_equipment::enabled()&&pair.2[i].is_none(){return Err("Equipment route requires chosen individuals".into());}
        if rows.is_empty()||rows.len()>3||pair.2[i].is_none()&&rows.len()!=3 {return Err("Choose one to three living individuals; no replenishment".into());}
        let mut team=Team::new(format!("{}_team",p),p.to_string());
        let ids=rows.iter().map(|r|r.get::<i32,_>("id")).collect::<Vec<_>>();let positions=club::deployment_slots(if i==0{club_a.as_ref()}else{club_b.as_ref()},&ids);
        for (index,row) in rows.iter().enumerate() {let slot=positions[index];
            let id:i32=row.get("id"); let shape:String=row.get("shape_type"); let hp:f64=row.get("hp_gen");
            let shape=match shape.as_str(){"triangle"=>ShapeType::Triangle,"square"=>ShapeType::Square,"circle"=>ShapeType::Circle,_=>return Err("unsupported stored shape".into())};
            let (x,y)=if i==0 {(2,2)}else{(9,7)}; let offset=if i==0{[(0,0),(1,0),(0,1)][slot]}else{[(0,0),(-1,0),(0,-1)][slot]};
            let (x,y)=if std::env::var("MEOW_LAB_SCENARIO").as_deref()==Ok("fortress") {
                [[(1,1),(5,5),(6,6)],[(6,5),(10,1),(10,8)]][i][slot]
            }else{(x+offset.0,y+offset.1)};
            let life=if i==0{club_a.as_ref()}else{club_b.as_ref()};let combat_hp=life.and_then(|c|c.units.iter().find(|u|u.id==id).map(|u|u.hp(hp as i32,c.day))).unwrap_or(hp as i32);
            let genes=crate::genetics::CombatGenes::new(combat_hp,row.get("speed_gen"),row.get("power_gen"),row.get("energy_gen"),hp).with_mutation(life.and_then(|c|c.units.iter().find(|u|u.id==id).and_then(|u|u.mutation)));let ap=genes.max_ap;combat_genes.insert(id.to_string(),genes);
            let e=EntityState{id:id.to_string(),x,y,hp:combat_hp,ap,shape,buffs:vec![],skill_cooldowns:HashMap::new()};
            sqlx::query("INSERT INTO lab_unit_locks(entity_id,match_id) VALUES($1,$2)").bind(id).bind(&sid).execute(&mut *tx).await.map_err(|e|e.to_string())?;
            sqlx::query("INSERT INTO lab_match_units(match_id,entity_id,player_id,snapshot) VALUES($1,$2,$3,$4)").bind(&sid).bind(id).bind(p).bind(serde_json::to_value(&e).unwrap()).execute(&mut *tx).await.map_err(|e|e.to_string())?;
            team.entities.push(e.clone());all.push(e);
        }
        team.active_entity_id=team.entities[0].id.clone();teams.push(team);
    }
    // Local league season alternates the opening side, three starts each in six games.
    let competitive_second=club_a.as_ref().is_some_and(|c|c.competition.mode=="league"&&c.competition.played%2==1);
    let turn=if std::env::var("MEOW_LAB_SCENARIO").as_deref()==Ok("fortress") {teams[0].entities[1].id.clone()}else{teams[0].active_entity_id.clone()};
    let turn=if competitive_second{teams[1].active_entity_id.clone()}else{turn};let starting_team=if competitive_second{1}else{0};
    let mut initial=GameState{skill_log:Default::default(),rules_version:Default::default(),combat_genes,tick:0,entities:all,current_turn:turn,current_team_id:teams[starting_team].id.clone(), trial_walls:Vec::new(),trial_debris:Vec::new(),trial_pits:Vec::new(),equipped_skills: equipment,teams};
    crate::genetics::init_ap(&mut initial);
    if club_a.as_ref().is_some_and(friendly_walls_enabled)&&bot.is_some(){initial.trial_walls=friendly_walls();}
    #[cfg(any(feature="portable-lab",feature="durable-matches"))]sqlx::query("INSERT INTO lab_checkpoints(match_id,payload)VALUES($1,$2)").bind(&sid).bind(serde_json::to_value(Match{practice_player:bot.clone(),state:initial.clone(),players:vec![pair.0.clone(),pair.1.clone()]}).unwrap()).execute(&mut *tx).await.map_err(|e|e.to_string())?;
    tx.commit().await.map_err(|e|e.to_string())?;
    state.matches.lock().unwrap().insert(sid.clone(),Match{practice_player:bot.clone(),state:initial.clone(),players:vec![pair.0.clone(),pair.1.clone()]});
    for (p,other) in [(&pair.0,&pair.1),(&pair.1,&pair.0)] {let _=state.tx.send(Envelope{sender_id:p.clone(),message:GameMessage::MatchFound{session_id:sid.clone(),opponent_name:if bot.as_ref()==Some(other){"Práctica con equipo guardado".into()}else{other.clone()}}});}
    let _=state.tx.send(Envelope{sender_id:sid,message:GameMessage::GameState(initial)});Ok::<(),String>(())
    }.await;
    if let Err(error)=&outcome {for player in [&pair.0,&pair.1]{state.reject_action(player,"preparation","PreparationChanged");}tracing::warn!("Laboratory preparation rolled back: {}",error);}
    enrollment.finished=true;
    outcome
}

/// Commit before reporting completion. Repeated identical results return the stored receipt.
/// Caller supplies only a server-produced state and outcome, never client-supplied unit lists.
/// Test-only process-death point (compiled only into test binaries, never into a normal build). Used by the local crash-in-settlement checks.
#[cfg(test)]
fn crash_point(name: &str) { if std::env::var("MEOW_TEST_CRASH_AT").map(|v| v == name).unwrap_or(false) { eprintln!("CRASH_POINT_REACHED {name}"); std::process::abort(); } }

pub async fn finalize(pool: &sqlx::PgPool, sid: &str, final_state: &GameState, message: &GameMessage, inject_failure: bool) -> Result<GameMessage,String> {
    let (winner_id,surrender,draw)=match message{GameMessage::GameOver{winner_id,surrender,..}=>(winner_id.as_str(),surrender.as_ref(),false),GameMessage::MatchDraw{score:0}=>("",None,true),_=>return Err("not a result".into())};
    let mut tx=pool.begin().await.map_err(|e|e.to_string())?;
    let row=sqlx::query("SELECT state,outcome,COALESCE((to_jsonb(lab_matches)->>'free_practice')::boolean,false) AS free_practice FROM lab_matches WHERE id=$1 FOR UPDATE").bind(sid).fetch_one(&mut *tx).await.map_err(|e|e.to_string())?;
    let status:String=row.get("state");
    let free_practice:bool=row.get("free_practice");
    let mut receipt=message.clone();
    if !free_practice{if let GameMessage::GameOver{surrender:Some(r),..}=&mut receipt {r.roster_persisted=true;}}
    // Include the exact final state in the idempotency key, not only the winner.
    let serialized=serde_json::json!({"message":receipt,"state":final_state});
    if status=="completed" {
        let stored:serde_json::Value=row.get("outcome");
        if stored!=serialized{return Err("conflicting finalization".into());}
        return serde_json::from_value(stored["message"].clone()).map_err(|e|e.to_string());
    }
    // A voided match released its locks; applying a result now would kill units that may already be in another match.
    if status=="voided" {return Err("match was voided; terminal result refused".into());}
    let participants=sqlx::query("SELECT entity_id,player_id FROM lab_match_units WHERE match_id=$1 ORDER BY entity_id").bind(sid).fetch_all(&mut *tx).await.map_err(|e|e.to_string())?;
    if participants.len()!=final_state.entities.len(){return Err("unit snapshot mismatch".into());}
    let mut ids=std::collections::HashSet::new();let mut casualties=Vec::new();
    for row in &participants {
        let id:i32=row.get("entity_id");let owner:String=row.get("player_id");
        let unit=final_state.entities.iter().find(|e|e.id==id.to_string()).ok_or("unknown unit")?;
        if !ids.insert(id){return Err("duplicate unit".into());}
        if unit.hp<=0 {casualties.push((id,owner.clone()));}
    }
    let owners:std::collections::HashSet<String>=participants.iter().map(|r|r.get("player_id")).collect();
    if owners.len()!=2 || (!draw&&!owners.contains(winner_id)){return Err("invalid participants/winner".into());}
    let winner_alive=participants.iter().any(|r| {let owner:String=r.get("player_id");let id:i32=r.get("entity_id");owner==winner_id && final_state.entities.iter().any(|e|e.id==id.to_string() && e.hp>0)});
    if !draw&&!winner_alive {return Err("winner has no survivors".into());}
    if let Some(r)=surrender {
        if !owners.contains(&r.player_id)||r.player_id==winner_id{return Err("invalid surrendering player".into());}
        let mut living=Vec::new();let mut dead=Vec::new();
        for row in &participants {let owner:String=row.get("player_id");let id:i32=row.get("entity_id");if owner==r.player_id {if casualties.iter().any(|(x,_)|*x==id){dead.push(id.to_string());}else{living.push(id.to_string());}}}
        let mut given_living=r.survivors.clone();let mut given_dead=r.casualties.clone();living.sort();dead.sort();given_living.sort();given_dead.sort();
        if living!=given_living||dead!=given_dead{return Err("surrender receipt disagrees with authoritative state".into());}
    } else if draw {
        if casualties.len()!=participants.len()&&final_state.tick<600{return Err("draw requires simultaneous elimination or600confirmed actions".into());}
    } else {
        if participants.iter().any(|r| {let owner:String=r.get("player_id");let id:i32=r.get("entity_id");owner!=winner_id && !casualties.iter().any(|(x,_)|*x==id)}){return Err("rival team not eliminated".into());}
    }
    if free_practice {
        // Practice: record the result only. No deaths, no chip loss, no outcome units, no club settlement.
        if inject_failure {sqlx::query("SELECT 1/0").execute(&mut *tx).await.map_err(|e|e.to_string())?;}
        sqlx::query("UPDATE lab_matches SET state='completed',outcome=$2 WHERE id=$1").bind(sid).bind(serialized).execute(&mut *tx).await.map_err(|e|e.to_string())?;
        sqlx::query("DELETE FROM lab_unit_locks WHERE match_id=$1").bind(sid).execute(&mut *tx).await.map_err(|e|e.to_string())?;
        tx.commit().await.map_err(|e|e.to_string())?;return Ok(receipt);
    }
    let equipment_schema:bool=sqlx::query_scalar("SELECT to_regclass('lab_match_chips') IS NOT NULL").fetch_one(&mut *tx).await.map_err(|e|e.to_string())?;
    for row in &participants {
        let id:i32=row.get("entity_id");let owner:String=row.get("player_id");
        let unit=final_state.entities.iter().find(|e|e.id==id.to_string()).unwrap();
        let current:String=sqlx::query_scalar("SELECT life_state FROM lab_owned_units WHERE entity_id=$1 AND player_id=$2 FOR UPDATE").bind(id).bind(&owner).fetch_one(&mut *tx).await.map_err(|e|e.to_string())?;
        if current!="alive"{return Err("unit already dead before active match finalization".into());}
        sqlx::query("INSERT INTO lab_outcome_units(match_id,entity_id,classification,final_hp) VALUES($1,$2,$3,$4)").bind(sid).bind(id).bind(if unit.hp<=0{"casualty"}else{"survivor"}).bind(unit.hp).execute(&mut *tx).await.map_err(|e|e.to_string())?;
        if equipment_schema&&unit.hp<=0{sqlx::query("UPDATE lab_class_chips SET destroyed=TRUE WHERE id IN(SELECT chip_id FROM lab_match_chips WHERE match_id=$1 AND entity_id=$2)").bind(sid).bind(id).execute(&mut *tx).await.map_err(|e|e.to_string())?;sqlx::query("DELETE FROM lab_chip_assignments WHERE entity_id=$1 AND chip_id IN(SELECT chip_id FROM lab_match_chips WHERE match_id=$2 AND entity_id=$1)").bind(id).bind(sid).execute(&mut *tx).await.map_err(|e|e.to_string())?;}
        if unit.hp<=0 {sqlx::query("UPDATE lab_owned_units SET life_state='dead' WHERE entity_id=$1").bind(id).execute(&mut *tx).await.map_err(|e|e.to_string())?;}
    }
    // ranked is read before club settlement: a rated match must not feed league/cup/championship state.
    let ranked:bool=sqlx::query_scalar("SELECT COALESCE((to_jsonb(lab_matches)->>'ranked')::boolean,false) FROM lab_matches WHERE id=$1").bind(sid).fetch_one(&mut *tx).await.map_err(|e|e.to_string())?;
    crate::club::settle_mode(&mut tx,&owners.into_iter().collect::<Vec<_>>(),winner_id,draw,ranked).await?;
    // Rated PvP only: a match flagged `ranked` settles both ratings in this same transaction (exactly once, rolled back with the rest).
    // Nothing sets the flag yet, so this changes no current behaviour; bot/league matches and free practice never carry it.
    if ranked {
        let have:bool=sqlx::query_scalar("SELECT to_regclass('user_ratings') IS NOT NULL AND to_regclass('rating_applied_matches') IS NOT NULL").fetch_one(&mut *tx).await.map_err(|e|e.to_string())?;
        if !have {return Err("ranked match but rating schema is missing".into());}
        let now:i64=sqlx::query_scalar("SELECT extract(epoch from clock_timestamp())::bigint").fetch_one(&mut *tx).await.map_err(|e|e.to_string())?;
        let ids:Vec<String>=participants.iter().map(|r|r.get::<String,_>("player_id")).collect::<std::collections::BTreeSet<_>>().into_iter().collect();
        let res=if draw{crate::rating_store::PairResult::Draw}else{crate::rating_store::PairResult::Winner(winner_id)};
        crate::rating_store::settle_pair_in_tx(&mut tx,sid,&ids[0],&ids[1],res,now,&crate::rating::RatingConfig::default()).await.map_err(|e|e.to_string())?;
    }
    if inject_failure {sqlx::query("SELECT 1/0").execute(&mut *tx).await.map_err(|e|e.to_string())?;}
    sqlx::query("UPDATE lab_matches SET state='completed',outcome=$2 WHERE id=$1").bind(sid).bind(serialized).execute(&mut *tx).await.map_err(|e|e.to_string())?;
    sqlx::query("DELETE FROM lab_unit_locks WHERE match_id=$1").bind(sid).execute(&mut *tx).await.map_err(|e|e.to_string())?;
    #[cfg(test)]crash_point("settle_before_commit");
    tx.commit().await.map_err(|e|e.to_string())?;
    #[cfg(test)]crash_point("settle_after_commit");
    Ok(receipt)
}

/// Ranked encounter annulled because both humans stayed away: no winner, no rating change, nobody revived or killed,
/// no club settlement, locks released. Idempotent: only an `active` ranked match can be voided, once.
pub async fn void_ranked(pool: &sqlx::PgPool, sid: &str, reason: &str) -> Result<bool,String> {
    let mut tx=pool.begin().await.map_err(|e|e.to_string())?;
    let row:Option<(String,bool)>=sqlx::query_as("SELECT state,COALESCE((to_jsonb(lab_matches)->>'ranked')::boolean,false) FROM lab_matches WHERE id=$1 FOR UPDATE").bind(sid).fetch_optional(&mut *tx).await.map_err(|e|e.to_string())?;
    let Some((state,ranked))=row else {return Ok(false)};
    if state!="active"||!ranked {return Ok(false);}
    // A decided terminal result is already staged: it must settle, not be voided.
    let has_table:bool=sqlx::query_scalar("SELECT to_regclass('public.lab_pending_results') IS NOT NULL").fetch_one(&mut *tx).await.map_err(|e|e.to_string())?;
    if has_table{let staged:bool=sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM lab_pending_results WHERE match_id=$1)").bind(sid).fetch_one(&mut *tx).await.map_err(|e|e.to_string())?;if staged{return Ok(false);}}
    sqlx::query("UPDATE lab_matches SET state='voided',outcome=$2,voided_at=now() WHERE id=$1").bind(sid).bind(serde_json::json!({"voided":true,"reason":reason})).execute(&mut *tx).await.map_err(|e|e.to_string())?;
    sqlx::query("DELETE FROM lab_unit_locks WHERE match_id=$1").bind(sid).execute(&mut *tx).await.map_err(|e|e.to_string())?;
    tx.commit().await.map_err(|e|e.to_string())?;Ok(true)
}

#[cfg(test)]
#[path = "lab_tests.rs"]
mod lab_tests;

/// Durable intent for an already decided authoritative result, not a combat checkpoint.
pub async fn stage(pool:&sqlx::PgPool,sid:&str,state:&GameState,message:&GameMessage)->Result<(),String>{
    let state=serde_json::to_value(state).map_err(|e|e.to_string())?;
    let message=serde_json::to_value(message).map_err(|e|e.to_string())?;
    let mut tx=pool.begin().await.map_err(|e|e.to_string())?;
    sqlx::query("INSERT INTO lab_pending_results(match_id,final_state,message) VALUES($1,$2,$3) ON CONFLICT(match_id) DO NOTHING").bind(sid).bind(&state).bind(&message).execute(&mut *tx).await.map_err(|e|e.to_string())?;
    let row=sqlx::query("SELECT final_state,message FROM lab_pending_results WHERE match_id=$1 FOR UPDATE").bind(sid).fetch_one(&mut *tx).await.map_err(|e|e.to_string())?;
    if row.get::<serde_json::Value,_>("final_state")!=state || row.get::<serde_json::Value,_>("message")!=message {return Err("conflicting pending result".into());}
    tx.commit().await.map_err(|e|e.to_string())?;Ok(())
}

async fn finalize_pending_row(pool:&sqlx::PgPool,sid:&str,final_state:serde_json::Value,message:serde_json::Value)->Result<(),String>{
    let state:GameState=serde_json::from_value(final_state).map_err(|e|e.to_string())?;
    let message:GameMessage=serde_json::from_value(message).map_err(|e|e.to_string())?;
    finalize(pool,sid,&state,&message,false).await?;
    sqlx::query("UPDATE lab_pending_results SET effects_applied=TRUE WHERE match_id=$1").bind(sid).execute(pool).await.map_err(|e|e.to_string())?;
    Ok(())
}

pub async fn recover(pool:&sqlx::PgPool)->Result<usize,String>{
    let rows=sqlx::query("SELECT match_id,final_state,message FROM lab_pending_results WHERE NOT effects_applied ORDER BY match_id").fetch_all(pool).await.map_err(|e|e.to_string())?;
    let mut count=0;let mut first_err:Option<String>=None;
    // One failing row must not leave the others unsettled: try all, then report the first failure.
    for row in rows {
        let sid:String=row.get("match_id");
        match finalize_pending_row(pool,&sid,row.get("final_state"),row.get("message")).await{Ok(())=>count+=1,Err(e)=>{if first_err.is_none(){first_err=Some(format!("{sid}: {e}"));}}}
    }
    match first_err{Some(e)=>Err(e),None=>Ok(count)}
}

/// Settle a single pending terminal match if present in `lab_pending_results`.
/// Returns `Ok(true)` if the match has a durable terminal decision (and must not be resumed as active).
pub async fn recover_one(pool:&sqlx::PgPool,sid:&str)->Result<bool,String>{
    let has_pending:bool=sqlx::query_scalar("SELECT to_regclass('public.lab_pending_results') IS NOT NULL").fetch_one(pool).await.map_err(|e|e.to_string())?;
    if !has_pending{return Ok(false);}
    let row=sqlx::query("SELECT final_state,message,effects_applied FROM lab_pending_results WHERE match_id=$1").bind(sid).fetch_optional(pool).await.map_err(|e|e.to_string())?;
    let Some(row)=row else{return Ok(false);};
    if !row.get::<bool,_>("effects_applied"){
        finalize_pending_row(pool,sid,row.get("final_state"),row.get("message")).await?;
    }
    Ok(true)
}

pub async fn inspect(pool:&sqlx::PgPool,player:&str)->Result<serde_json::Value,String>{
    let mut tx=pool.begin().await.map_err(|e|e.to_string())?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY").execute(&mut *tx).await.map_err(|e|e.to_string())?;
    let known:bool=sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM lab_players WHERE id=$1)").bind(player).fetch_one(&mut *tx).await.map_err(|e|e.to_string())?;
    if !known{return Err("Jugador no configurado en laboratorio".into());}
    let rows=sqlx::query("SELECT e.id,e.shape_type,e.hp_gen,e.speed_gen,e.power_gen,e.energy_gen,e.generation,e.parent_a_id,e.parent_b_id,o.life_state,e.is_retired,EXISTS(SELECT 1 FROM lab_unit_locks l WHERE l.entity_id=e.id) AS locked FROM lab_owned_units o JOIN entities e ON e.id=o.entity_id WHERE o.player_id=$1 ORDER BY e.id").bind(player).fetch_all(&mut *tx).await.map_err(|e|e.to_string())?;
    let units:Vec<serde_json::Value>=rows.iter().map(|r|serde_json::json!({"id":r.get::<i32,_>("id"),"shape":r.get::<String,_>("shape_type"),"combat_hp":r.get::<f64,_>("hp_gen") as i32,"combat_ap":4,"generation":r.get::<i32,_>("generation"),"parent_a_id":r.get::<Option<i32>,_>("parent_a_id"),"parent_b_id":r.get::<Option<i32>,_>("parent_b_id"),"life":r.get::<String,_>("life_state"),"retired":r.get::<bool,_>("is_retired"),"locked":r.get::<bool,_>("locked")})).collect();
    let last=sqlx::query("SELECT m.id,m.outcome FROM lab_matches m WHERE m.state='completed' AND NOT COALESCE((to_jsonb(m)->>'free_practice')::boolean,false) AND EXISTS(SELECT 1 FROM lab_match_units u WHERE u.match_id=m.id AND u.player_id=$1) ORDER BY m.created_at DESC,m.id DESC LIMIT 1").bind(player).fetch_optional(&mut *tx).await.map_err(|e|e.to_string())?;
    let active:i64=sqlx::query_scalar("SELECT count(DISTINCT m.id) FROM lab_matches m JOIN lab_match_units u ON u.match_id=m.id WHERE u.player_id=$1 AND m.state='active'").bind(player).fetch_one(&mut *tx).await.map_err(|e|e.to_string())?;
    let last=last.map(|r|serde_json::json!({"id":r.get::<String,_>("id"),"outcome":r.get::<serde_json::Value,_>("outcome")}));
    let mut report=serde_json::json!({"player":player,"units":units,"last":last,"active_matches":active});
    // Additive: whether the last consequential match was a ranked human encounter (client wording only; no rule depends on it).
    let last_ranked:bool=match report["last"]["id"].as_str().map(str::to_owned){Some(id)=>sqlx::query_scalar("SELECT COALESCE((to_jsonb(m)->>'ranked')::boolean,false) FROM lab_matches m WHERE m.id=$1").bind(id).fetch_one(&mut *tx).await.map_err(|e|e.to_string())?,None=>false};
    report["last_ranked"]=serde_json::json!(last_ranked);
    // Most recent completed match of any kind, so the client can tell a consequence-free practice apart after a reload.
    let latest=sqlx::query("SELECT m.id,COALESCE((to_jsonb(m)->>'free_practice')::boolean,false) AS fp FROM lab_matches m WHERE m.state='completed' AND EXISTS(SELECT 1 FROM lab_match_units u WHERE u.match_id=m.id AND u.player_id=$1) ORDER BY m.created_at DESC,m.id DESC LIMIT 1").bind(player).fetch_optional(&mut *tx).await.map_err(|e|e.to_string())?;
    if let Some(r)=latest{report["latest_match_id"]=r.get::<String,_>("id").into();report["latest_match_free_practice"]=r.get::<bool,_>("fp").into();}
    // Read-only comparison of this player's enrolled snapshots and committed final state.
    // Current roster HP/equipment can differ after progression and is never substituted.
    if let Some(sid)=report["last"]["id"].as_str().map(str::to_owned){
        let snapshots=sqlx::query("SELECT entity_id,snapshot FROM lab_match_units WHERE match_id=$1 AND player_id=$2 ORDER BY entity_id").bind(&sid).bind(player).fetch_all(&mut *tx).await.map_err(|e|e.to_string())?;
        let final_state:GameState=serde_json::from_value(report["last"]["outcome"]["state"].clone()).map_err(|_|"Invalid committed result state")?;
        let mut comparison=Vec::new();
        for row in snapshots{let id:i32=row.get("entity_id");let initial:EntityState=serde_json::from_value(row.get("snapshot")).map_err(|_|"Invalid enrolled snapshot")?;
            if initial.id!=id.to_string(){return Err("Enrolled snapshot identity mismatch".into());}
            let end=final_state.entities.iter().find(|u|u.id==initial.id).ok_or("Committed result missing enrolled individual")?;
            comparison.push(serde_json::json!({"entity_id":id,"initial":initial,"final":end,"ability":final_state.equipped_skills.get(&id.to_string())}));
        }
        report["last_units"]=comparison.into();
        if !final_state.skill_log.is_empty(){report["last_skill_events"]=serde_json::to_value(&final_state.skill_log).map_err(|_|"Invalid skill log")?;}
    }
    if lab_equipment::enabled(){let chips=sqlx::query("SELECT c.id,c.class,c.destroyed,a.entity_id,a.ability FROM lab_class_chips c LEFT JOIN lab_chip_assignments a ON a.chip_id=c.id WHERE c.player_id=$1 ORDER BY c.id").bind(player).fetch_all(&mut *tx).await.map_err(|e|e.to_string())?;let history=sqlx::query("SELECT mc.entity_id,mc.chip_id,mc.ability,c.destroyed FROM lab_match_chips mc JOIN lab_class_chips c ON c.id=mc.chip_id WHERE mc.match_id=(SELECT m.id FROM lab_matches m JOIN lab_match_units u ON u.match_id=m.id WHERE u.player_id=$1 AND m.state='completed' AND NOT COALESCE((to_jsonb(m)->>'free_practice')::boolean,false) ORDER BY m.created_at DESC,m.id DESC LIMIT 1) AND c.player_id=$1 ORDER BY mc.entity_id").bind(player).fetch_all(&mut *tx).await.map_err(|e|e.to_string())?;report["last_equipment"]=history.iter().map(|r|serde_json::json!({"entity_id":r.get::<i32,_>("entity_id"),"chip_id":r.get::<String,_>("chip_id"),"ability":r.get::<String,_>("ability"),"destroyed":r.get::<bool,_>("destroyed")})).collect::<Vec<_>>().into();report["equipment_mode"]=true.into();report["practice_available"]=(std::env::var("MEOW_LAB_PRACTICE_PLAYER").is_ok()&&std::env::var("MEOW_LOADOUT_EXPERIMENT").as_deref()==Ok("1")).into();report["chips"]=chips.iter().map(|r|serde_json::json!({"id":r.get::<String,_>("id"),"class":r.get::<String,_>("class"),"destroyed":r.get::<bool,_>("destroyed"),"entity_id":r.get::<Option<i32>,_>("entity_id"),"ability":r.get::<Option<String>,_>("ability")})).collect::<Vec<_>>().into();}
    if let Some(units)=report["units"].as_array_mut(){for (u,row) in units.iter_mut().zip(rows.iter()){let g=crate::genetics::CombatGenes::new(row.get::<f64,_>("hp_gen")as i32,row.get("speed_gen"),row.get("power_gen"),row.get("energy_gen"),row.get("hp_gen"));u["combat_ap"]=g.max_ap.into();u["power_percent"]=g.power_percent.into();u["move_range"]=g.move_range.into();u["genes"]=serde_json::to_value(g).unwrap();}}
    if let Some(club)=crate::club::snapshot(&mut tx,player).await?{if let Some(units)=report["units"].as_array_mut(){for u in units{if let Some(life)=club.units.iter().find(|l|Some(l.id as i64)==u["id"].as_i64()){if let Some(hp)=u["combat_hp"].as_i64(){u["combat_hp"]=life.hp(hp as i32,club.day).into();}}}}report["club"]=serde_json::to_value(club).unwrap();}
    tx.commit().await.map_err(|e|e.to_string())?;
    Ok(report)
}

/// Explicit configured fixture opponent, never an arbitrary queued player.
pub(crate) async fn practice(state:&AppState,player:&str,choices:Vec<preparation::TrialChoice>)->Result<(),String>{
 if !lab_equipment::enabled()||std::env::var("MEOW_LOADOUT_EXPERIMENT").as_deref()!=Ok("1"){return Err("Equipment practice disabled".into())}
 let default_bot=std::env::var("MEOW_LAB_PRACTICE_PLAYER").map_err(|_|"No fixture opponent configured")?;
 let bot=if let Some(pool)=state.pool.as_ref(){if let Some(scheduled)=crate::club::scheduled_opponent(pool,player).await?{scheduled}else{crate::club::load(pool,player).await?.and_then(|c|c.competition.opponent).unwrap_or(default_bot)}}else{default_bot};
 if bot==player{return Err("Fixture opponent is not a player identity".into())}
 let pool=state.pool.as_ref().ok_or("No database")?;preparation::prepare_saved_trial(pool,player,choices.clone()).await?;
 let report=inspect(pool,&bot).await?;let units=report["units"].as_array().ok_or("Missing fixture roster")?;let chips=report["chips"].as_array().ok_or("Missing fixture equipment")?;let mut other=Vec::new();
 for u in units{if u["life"]!="alive"||u["retired"]==true||u["locked"]==true{continue;}if let Some(c)=chips.iter().find(|c|c["entity_id"]==u["id"]&&c["destroyed"]==false){let ability=serde_json::from_value(c["ability"].clone()).map_err(|_|"Fixture ability invalid")?;other.push(preparation::TrialChoice{individual_id:u["id"].to_string(),ability});}}
 if other.is_empty()||other.len()>3{return Err("Fixture opponent has no usable equipped squad; no replenishment".into())}
 {let mut mm=state.matchmaker.lock().unwrap();for p in [player,bot.as_str()]{if mm.enrolling.contains(p)||mm.queue.iter().any(|x|x==p)||state.matches.lock().unwrap().values().any(|m|m.players.iter().any(|x|x==p)){return Err("Player or fixture opponent busy".into())}}for p in[player,bot.as_str()]{mm.enrolling.insert(p.into());}}
 enroll_pair(state,(player.into(),bot.clone(),[Some(choices),Some(other)]),Some(bot)).await
}

/// A single opt-in symmetric friendly map, not a ranked map pool.
pub(crate) fn friendly_walls_enabled(c:&club::Club)->bool{c.friendly_walls&&c.competition.mode=="friendly"}
pub(crate) fn friendly_walls()->Vec<trial_terrain::TrialWall>{[(4,2),(7,7),(5,4),(6,5)].into_iter().map(|(x,y)|trial_terrain::TrialWall{x,y,hp:30}).collect()}
#[cfg(test)]mod friendly_map_tests{use super::*;#[test]fn opt_in_never_changes_ranked_modes(){let mut c=club::Club::default();assert!(!friendly_walls_enabled(&c));c.friendly_walls=true;assert!(friendly_walls_enabled(&c));for mode in["league","cup"]{c.competition.mode=mode.into();assert!(!friendly_walls_enabled(&c));}}#[test]fn old_club_save_defaults_to_open_map(){let value=serde_json::json!({"day":0,"units":[],"journal":[]});let c:club::Club=serde_json::from_value(value).unwrap();assert!(!c.friendly_walls);}#[test]fn walls_are_mirrored_unique_and_clear_of_spawn(){let walls=friendly_walls();assert_eq!(walls.len(),4);for w in &walls{assert!(walls.iter().any(|v|v.x==11-w.x&&v.y==9-w.y));assert!(![(2,2),(3,2),(2,3),(9,7),(8,7),(9,6)].contains(&(w.x,w.y)));assert_eq!(w.hp,30);}}}
