#[cfg(any(test, feature="portable-extraction"))]
mod trial_extraction;
#[cfg(feature="portable-extraction")]
mod portable_extraction;
#[cfg(feature="portable-lab")]
mod portable_lab;
mod preview_host;
mod web_boundary;
mod web_identity;
#[cfg(any(test,feature="local-hosted"))]
mod pg_session_verifier;
#[cfg(any(test,feature="local-hosted"))]
mod private_session_exchange;
mod provisioning;
#[cfg(feature="private-hosted")]
mod private_password;
#[cfg(any(test,feature="local-hosted"))]
mod existing_match_admission;
#[cfg(any(test,feature="local-hosted"))]
mod hosted_encounter;
#[cfg(feature="dev-hosted-runner")]
mod dev_hosted_runner;
#[cfg(feature="private-hosted")]
mod private_hosted_runner;
#[cfg(any(test,feature="local-hosted"))]
mod private_access;
#[cfg(any(feature="portable-lab",feature="durable-matches"))]
mod match_checkpoint;
mod trial_practice;
mod trial_terrain;
pub mod benchmark;
pub mod bot;
pub mod economy;
pub mod load_test;
pub mod lab;
mod lab_equipment;
mod rating;
mod season;
mod rating_store;
mod rating_queue;
mod queue_service;
mod ranked_presence;
mod club;
mod league;
mod shared_league;
#[cfg(test)]mod duel_probe;
mod championship;
mod genetics;
pub mod messages;
pub mod preparation;
pub mod models;
#[cfg(test)]
mod protocol_tests;
pub mod ranked;
pub mod security;
pub mod skills;
pub mod social;
pub mod spectator;
pub mod teams;
pub mod terrain;

use crate::messages::Envelope;
use crate::models::Entity;
use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        State,
    },
    routing::{get, post},
    Json, Router,
};
use futures_util::{SinkExt, StreamExt};
use std::sync::Arc;
use tokio::sync::broadcast;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

use crate::bot::BotTier;
use crate::messages::{ActionType, EntityState, GameMessage, GameState, ShapeType};
use crate::skills::{execute_skill, SkillType, Team};
use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;

fn skill_for_key(shape: ShapeType, alternate: bool) -> SkillType {
    match (shape,alternate) {
        (ShapeType::Triangle,false)=>SkillType::FiloEstocada,(ShapeType::Triangle,true)=>SkillType::FiloTorbellino,
        (ShapeType::Square,false)=>SkillType::PlacaFortaleza,(ShapeType::Square,true)=>SkillType::PlacaPulso,
        (ShapeType::Circle,false)=>SkillType::OrbeSingularidad,(ShapeType::Circle,true)=>SkillType::OrbeTeleport,
    }
}
fn trial_shape(skill:SkillType)->ShapeType{match skill{
 SkillType::FiloEstocada|SkillType::FiloTorbellino=>ShapeType::Triangle,
 SkillType::PlacaFortaleza|SkillType::PlacaPulso=>ShapeType::Square,
 SkillType::OrbeSingularidad|SkillType::OrbeTeleport=>ShapeType::Circle,
}}
fn configure_trial_shapes(team:&mut Team,entities:&mut [EntityState],skills:[SkillType;3]){
 for(unit,skill)in team.entities.iter_mut().zip(skills){unit.shape=trial_shape(skill);if let Some(entity)=entities.iter_mut().find(|e|e.id==unit.id){entity.shape=unit.shape;}}
}

fn valid_trial_order(order:Option<[u8;3]>)->bool{order.is_none_or(|mut o|{o.sort();o==[0,1,2]})}
fn apply_trial_order(team:&mut Team,entities:&mut Vec<EntityState>,order:[u8;3]){
 let original=team.entities.clone();let positions=original.iter().map(|e|(e.x,e.y)).collect::<Vec<_>>();
 team.entities=order.iter().enumerate().map(|(slot,i)|{let mut e=original[*i as usize].clone();(e.x,e.y)=positions[slot];e}).collect();
 team.active_entity_id=team.entities[0].id.clone();
 for e in &team.entities{if let Some(global)=entities.iter_mut().find(|g|g.id==e.id){*global=e.clone();}}
 // Keep both state representations in the same activation order.
 let ids=team.entities.iter().map(|e|e.id.clone()).collect::<Vec<_>>();let slots=entities.iter().enumerate().filter(|(_,e)|ids.contains(&e.id)).map(|(i,_)|i).collect::<Vec<_>>();
 for(slot,e)in slots.into_iter().zip(team.entities.iter()){entities[slot]=e.clone();}
}

fn apply_trial_pits(state:&mut GameState,before:&[(String,i32,i32)])->Vec<String>{
    let mut casualties=Vec::new();
    if state.equipped_skills.is_empty(){return casualties;}
    for entity in &mut state.entities{
        let entered=before.iter().any(|(id,x,y)|id==&entity.id&&(*x,*y)!=(entity.x,entity.y));
        if entity.hp>0&&entered&&state.trial_pits.contains(&(entity.x,entity.y)){entity.hp=0;entity.ap=0;casualties.push(entity.id.clone());}
    }
    casualties
}

fn create_player_team(player_id: &str, start_x: i32, start_y: i32) -> (Team, Vec<EntityState>) {
    let shapes = [ShapeType::Triangle, ShapeType::Square, ShapeType::Circle];
    let positions = [(0, 0), (1, 0), (0, 1)];

    let mut team = Team::new(format!("{}_team", player_id), player_id.to_string());
    let mut entities = Vec::new();

    for (i, shape) in shapes.iter().enumerate() {
        let entity_id = format!("{}_unit{}", player_id, i + 1);
        let (dx, dy) = positions[i];

        let entity = EntityState {
            id: entity_id.clone(),
            x: start_x + dx,
            y: start_y + dy,
            hp: 100,
            ap: 4,
            shape: *shape,
            buffs: Vec::new(),
            skill_cooldowns: std::collections::HashMap::new(),
        };

        team.entities.push(entity.clone());
        entities.push(entity);
    }

    if let Some(first) = team.entities.first() {
        team.active_entity_id = first.id.clone();
    }

    (team, entities)
}

struct Matchmaker {
    enrolling: std::collections::HashSet<String>,
    queue: VecDeque<String>,
    loadouts: HashMap<String, [SkillType; 3]>,
    orders: HashMap<String,[u8;3]>,
    saved_choices: HashMap<String,Vec<preparation::TrialChoice>>,
}

#[derive(Clone,serde::Serialize,serde::Deserialize)]
struct Match {
    practice_player:Option<String>,
    state: GameState,
    #[allow(dead_code)]
    players: Vec<String>,
}

#[allow(dead_code)]
struct BotMatch {
    state: GameState,
    player_id: String,
    bot_tier: BotTier,
}

struct AppState {
    connections: Mutex<HashMap<String,usize>>,
    tx: broadcast::Sender<Envelope>,
    matches: Mutex<HashMap<String, Match>>,
    #[allow(dead_code)]
    bot_matches: Mutex<HashMap<String, BotMatch>>,
    matchmaker: Mutex<Matchmaker>,
    pool: Option<sqlx::PgPool>,
    #[cfg(any(feature="portable-lab",feature="durable-matches"))]checkpoint:match_checkpoint::CheckpointStore,
}

impl AppState {
    fn start_practice(&self,player:&str,loadout:[SkillType;3],order:Option<[u8;3]>){
      #[cfg(any(feature="portable-lab",feature="durable-matches"))]if self.checkpoint.writes_blocked(){self.reject_action(player,"preparation","CheckpointUnavailable");return;}
      if !valid_trial_order(order)||lab::enabled(){return;}
      let mut games=self.matches.lock().unwrap();if games.values().any(|g|g.players.iter().any(|p|p==player)){return;}
      let bot=format!("practica_{:08x}",rand::random::<u32>());let sid=format!("practice_match_{:032x}",rand::random::<u128>());
      let(mut t1,e1)=create_player_team(player,2,2);let(t2,e2)=create_player_team(&bot,9,7);let mut entities=[e1,e2].concat();
      configure_trial_shapes(&mut t1,&mut entities,loadout);
      let mut equipment=HashMap::new();for(team,skills)in[(&t1,loadout),(&t2,[SkillType::FiloEstocada,SkillType::PlacaFortaleza,SkillType::OrbeSingularidad])]{for(e,skill)in team.entities.iter().zip(skills){equipment.insert(e.id.clone(),skill);}}
      let mut teams=vec![t1,t2];apply_trial_order(&mut teams[0],&mut entities,order.unwrap_or([0,1,2]));
      let mut state=GameState{skill_log:Default::default(),rules_version:Default::default(),combat_genes:Default::default(),tick:0,current_turn:teams[0].active_entity_id.clone(),current_team_id:teams[0].id.clone(),teams,entities,equipped_skills:equipment,trial_pits:Vec::new(),trial_walls:Vec::new(),trial_debris:Vec::new()};
      if std::env::var("MEOW_TRIAL_WALLS").as_deref()==Ok("1"){state.trial_walls=vec![(2,1),(5,4),(6,6),(8,8)].into_iter().map(|(x,y)|trial_terrain::TrialWall{x,y,hp:30}).collect();}
      if std::env::var("MEOW_TRIAL_PITS").as_deref()==Ok("1"){state.trial_pits=vec![(1,2),(6,4),(6,5),(10,6)];}
      games.insert(sid.clone(),Match{practice_player:Some(bot.clone()),state:state.clone(),players:vec![player.into(),bot]});drop(games);
      self.process_matchmaking(Envelope{sender_id:player.into(),message:GameMessage::MatchmakingLeave});
      let _=self.tx.send(Envelope{sender_id:player.into(),message:GameMessage::MatchFound{session_id:sid.clone(),opponent_name:"Práctica automática local".into()}});let _=self.tx.send(Envelope{sender_id:sid,message:GameMessage::GameState(state)});
    }

    fn reject_action(&self, player:&str, entity:&str, code:&str) {
        let _=self.tx.send(Envelope{sender_id:player.into(),message:GameMessage::ActionRejected{entity_id:entity.into(),code:code.into()}});
    }

    fn process_matchmaking(&self, envelope: Envelope) {
        let sender_id = envelope.sender_id.clone();
        match envelope.message {
            GameMessage::MatchmakingJoin { mode, tier, loadout, order } => {
                #[cfg(any(feature="portable-lab",feature="durable-matches"))]if self.checkpoint.writes_blocked(){self.reject_action(&sender_id,"preparation","CheckpointUnavailable");return;}
                if !valid_trial_order(order)||order.is_some()&&mode!="experiment"{return;}
                if mode == "experiment" && (loadout.is_none() || lab::enabled() || std::env::var("MEOW_LOADOUT_EXPERIMENT").as_deref()!=Ok("1")) { return; }
                if loadout.is_some() && mode != "experiment" { return; }
                if self.matches.lock().unwrap().values().any(|game|game.players.contains(&sender_id)){return;}
                tracing::info!("Player {} joining queue in mode: {:?}", sender_id, mode);

                if mode == "bot" {
                    let bot_tier = match tier.unwrap_or(1) {
                        1 => BotTier::Tier1,
                        2 => BotTier::Tier2,
                        3 => BotTier::Tier3,
                        4 => BotTier::Tier4,
                        _ => BotTier::Tier1,
                    };

                    let session_id = format!("bot_match_{}", sender_id);
                    let bot_name = format!("Bot-T{}", bot_tier_to_num(&bot_tier));

                    let (player_team, player_entities) = create_player_team(&sender_id, 2, 2);
                    let (bot_team, bot_entities) = create_player_team(&bot_name, 9, 9);

                    let all_entities = [&player_entities[..], &bot_entities[..]].concat();
                    let current_turn = player_team.active_entity_id.clone();

                    let initial_state = GameState {
                        skill_log:Default::default(),rules_version:Default::default(),combat_genes:Default::default(),tick: 0,
                        entities: all_entities,
                        current_turn: current_turn.clone(),
                        teams: vec![player_team, bot_team],
                        current_team_id: format!("{}_team", sender_id), trial_walls:Vec::new(),trial_debris:Vec::new(),trial_pits:Vec::new(),equipped_skills: Default::default(),
                    };

                    let bot_match = BotMatch {
                        state: initial_state,
                        player_id: sender_id.clone(),
                        bot_tier,
                    };

                    {
                        let mut bot_matches = self.bot_matches.lock().unwrap();
                        bot_matches.insert(session_id.clone(), bot_match);
                    }

                    let msg = Envelope {
                        sender_id: sender_id.clone(),
                        message: GameMessage::MatchFound {
                            session_id: session_id.clone(),
                            opponent_name: bot_name,
                        },
                    };
                    let _ = self.tx.send(msg);
                } else {
                    let mut mm = self.matchmaker.lock().unwrap();
                    if !mm.queue.contains(&sender_id) {
                        if let Some(skills)=loadout {mm.loadouts.insert(sender_id.clone(),skills);mm.orders.insert(sender_id.clone(),order.unwrap_or([0,1,2]));}
                        mm.queue.push_back(sender_id);
                    }

                    if mm.queue.len() >= 2 {
                        let pair=(0..mm.queue.len()).find_map(|i|((i+1)..mm.queue.len()).find(|&j|mm.loadouts.contains_key(&mm.queue[i])==mm.loadouts.contains_key(&mm.queue[j])).map(|j|(i,j)));
                        let Some((i,j))=pair else {return;};
                        let p2=mm.queue.remove(j).unwrap();
                        let p1=mm.queue.remove(i).unwrap();

                        let session_id = format!("match_{:032x}", rand::random::<u128>());

                        let (team1, entities1) = create_player_team(&p1, 2, 2);
                        let (team2, entities2) = create_player_team(&p2, 9, 7);

                        let all_entities = [&entities1[..], &entities2[..]].concat();
                        let current_turn = team1.active_entity_id.clone();

                        let mut initial_state = GameState {
                            skill_log:Default::default(),rules_version:Default::default(),combat_genes:Default::default(),tick: 0,
                            entities: all_entities,
                            current_turn: current_turn.clone(),
                            teams: vec![team1, team2],
                            current_team_id: format!("{}_team", p1), trial_walls:Vec::new(),trial_debris:Vec::new(),trial_pits:Vec::new(),equipped_skills: Default::default(),
                        };

                        for player in [&p1,&p2] {
                            if let Some(skills)=mm.loadouts.remove(player) {
                                let team=initial_state.teams.iter_mut().find(|team|&team.player_id==player).unwrap();
                                configure_trial_shapes(team,&mut initial_state.entities,skills);
                                let roster=initial_state.teams.iter().find(|team|&team.player_id==player).unwrap().entities.iter().map(|unit|preparation::AvailableIndividual{id:unit.id.clone(),owner:player.to_string(),shape:unit.shape,alive:unit.hp>0,retired:false,locked:false}).collect::<Vec<_>>();
                                let choices=roster.iter().zip(skills).map(|(unit,ability)|preparation::TrialChoice{individual_id:unit.id.clone(),ability}).collect();
                                let prepared=preparation::prepare(player,&roster,choices).expect("validated fixed trial roster");
                                initial_state.equipped_skills.extend(prepared.equipment());
                            }
                        }
                        for team in &mut initial_state.teams{if let Some(order)=mm.orders.remove(&team.player_id){apply_trial_order(team,&mut initial_state.entities,order);}}
                        initial_state.current_turn=initial_state.teams[0].active_entity_id.clone();
                        if !initial_state.equipped_skills.is_empty() && std::env::var("MEOW_TRIAL_WALLS").as_deref()==Ok("1"){initial_state.trial_walls=vec![(2,1),(5,4),(6,6),(8,8)].into_iter().map(|(x,y)|trial_terrain::TrialWall{x,y,hp:30}).collect();}
                        if !initial_state.equipped_skills.is_empty() && std::env::var("MEOW_TRIAL_PITS").as_deref()==Ok("1"){initial_state.trial_pits=vec![(1,2),(6,4),(6,5),(10,6)];}
                        let new_match = Match {
                            practice_player:None,
                            state: initial_state.clone(),
                            players: vec![p1.clone(), p2.clone()],
                        };

                        {
                            let mut matches = self.matches.lock().unwrap();
                            matches.insert(session_id.clone(), new_match);
                        }

                        let msg_p1 = Envelope {
                            sender_id: p1.clone(),
                            message: GameMessage::MatchFound {
                                session_id: session_id.clone(),
                                opponent_name: p2.clone(),
                            },
                        };
                        let _ = self.tx.send(msg_p1);

                        let msg_p2 = Envelope {
                            sender_id: p2.clone(),
                            message: GameMessage::MatchFound {
                                session_id: session_id.clone(),
                                opponent_name: p1.clone(),
                            },
                        };
                        let _ = self.tx.send(msg_p2);
                        let _ = self.tx.send(Envelope { sender_id: session_id, message: GameMessage::GameState(initial_state) });
                    }
                }
            }
            GameMessage::MatchmakingLeave => {
                let mut mm = self.matchmaker.lock().unwrap();
                mm.queue.retain(|id| id != &sender_id);
                mm.loadouts.remove(&sender_id);mm.orders.remove(&sender_id);mm.saved_choices.remove(&sender_id);
            }
            _ => {}
        }
    }

    #[allow(dead_code)]
    fn process_bot_match(&self, _envelope: Envelope, _session_id: &str) {
        unimplemented!("Bot matchmaking requires additional implementation");
    }

    #[allow(dead_code)]
    fn execute_bot_turn(&self, _session_id: &str) {
        unimplemented!("Bot matchmaking requires additional implementation");
    }

    #[allow(dead_code)]
    fn check_game_over_bot(&self, _state: &GameState) -> Option<(String, i32)> {
        None
    }

    fn publish_lab_result(&self, sid: &str, final_state: GameState, message: GameMessage) {
        let Some(pool) = self.pool.clone() else { return; };
        let tx = self.tx.clone(); let sid = sid.to_string();
        #[cfg(any(test,feature="local-hosted"))]
        let hosted_registry = self.checkpoint.hosted_writer_registry();
        tokio::spawn(async move {
            // Journal the already decided result before applying life/death effects.
            loop {
                match lab::stage(&pool,&sid,&final_state,&message).await {
                    Ok(())=>break,
                    Err(e)=>{
                        tracing::error!("Lab decision not durable yet: {}",e);
                        if pool.is_closed() { tracing::warn!("Stopping lab::stage retry for {}: pool closed", sid); return; }
                        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                    }
                }
            }
            // Explicit lab-only crash-test boundary. Never used outside opt-in lab.
            if std::env::var("MEOW_LAB_PAUSE_AFTER_JOURNAL").as_deref()==Ok("1") {
                tracing::info!("LAB_JOURNAL_DURABLE {}",sid);
                std::future::pending::<()>().await;
            }
            loop {
                match lab::finalize(&pool, &sid, &final_state, &message, false).await {
                    Ok(receipt) => {
                        if std::env::var("MEOW_LAB_PAUSE_AFTER_EFFECTS").as_deref()==Ok("1") {
                            tracing::info!("LAB_EFFECTS_DURABLE {}",sid);
                            std::future::pending::<()>().await;
                        }
                        // This flag means effects have been applied, NOT a client delivery receipt.
                        if let Err(e)=sqlx::query("UPDATE lab_pending_results SET effects_applied=TRUE WHERE match_id=$1").bind(&sid).execute(&pool).await {
                            tracing::error!("Lab result committed but marker pending: {}",e);
                        }
                        #[cfg(any(test,feature="local-hosted"))]
                        if let Some(registry) = &hosted_registry {
                            registry.release_one(&pool, &sid).await;
                        }
                        let _=tx.send(Envelope {sender_id:sid,message:receipt}); break;
                    },
                    Err(e) => {
                        tracing::error!("Laboratory result pending, not acknowledged: {}",e);
                        if pool.is_closed() { tracing::warn!("Stopping lab::finalize retry for {}: pool closed", sid); break; }
                        let deterministic = e.contains("conflicting finalization")
                            || e.contains("not a result")
                            || e.contains("unit snapshot mismatch")
                            || e.contains("invalid participants")
                            || e.contains("unit already dead");
                        if deterministic {
                            tracing::error!("Stopping permanent finalize error for {}: {}", sid, e);
                            #[cfg(any(test,feature="local-hosted"))]
                            if let Some(registry) = &hosted_registry {
                                registry.release_one(&pool, &sid).await;
                            }
                            break;
                        }
                        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                    }
                }
            }
        });
    }

    fn process_surrender(&self, envelope: Envelope, session_id: &str) {
        #[cfg(any(feature="portable-lab",feature="durable-matches"))]if self.checkpoint.writes_blocked(){self.reject_action(&envelope.sender_id,"checkpoint","CheckpointUnavailable");return;}
        if !matches!(envelope.message, GameMessage::Surrender) { return; }
        let mut matches = self.matches.lock().unwrap();
        let Some(game) = matches.get(session_id) else { return; };
        if !game.players.contains(&envelope.sender_id) { return; }
        let Some(team) = game.state.teams.iter().find(|t| t.player_id == envelope.sender_id) else { return; };
        let Some(winner) = game.state.teams.iter().find(|t| t.player_id != envelope.sender_id && t.entities.iter().any(|e| e.hp > 0)) else { return; };
        let receipt = crate::messages::SurrenderOutcome {
            player_id: envelope.sender_id.clone(),
            survivors: game.state.entities.iter().filter(|e| e.hp > 0 && team.entities.iter().any(|t| t.id == e.id)).map(|e| e.id.clone()).collect(),
            casualties: game.state.entities.iter().filter(|e| e.hp <= 0 && team.entities.iter().any(|t| t.id == e.id)).map(|e| e.id.clone()).collect(),
            reward_penalty_pending_balance: game.state.equipped_skills.is_empty(),
            roster_persisted: false,
        };
        // Do not kill survivors, revive casualties, award currency or alter rankings.
        // Those integrations need a real roster link and an explicit balance policy.
        let result=GameMessage::GameOver { winner_id: winner.player_id.clone(), score: 0, surrender: Some(receipt) };
        #[cfg(any(feature="portable-lab",feature="durable-matches"))]if let Err(error)=self.checkpoint.checkpoint_typed(session_id,game,Some(&result)){#[cfg(any(test,feature="local-hosted"))]if self.checkpoint.ownership_lost(&error){let players=game.players.clone();self.checkpoint.hosted_forget_match(session_id);self.checkpoint.hosted_revoke_players(&players);matches.remove(session_id);return;}if matches!(error,crate::match_checkpoint::CheckpointError::NotCommitted(_)){self.reject_action(&envelope.sender_id,"surrender","CheckpointUnavailable");tracing::warn!("Surrender checkpoint not committed, writes stay open: {}",error);return;}self.checkpoint.block_writes();self.reject_action(&envelope.sender_id,"surrender","CheckpointUnavailable");tracing::error!("Surrender checkpoint failed: {}",error);return;}
        let _=self.tx.send(Envelope{sender_id:session_id.into(),message:GameMessage::GameState(game.state.clone())});
        if lab::enabled() && session_id.starts_with("lab_") {self.publish_lab_result(session_id, game.state.clone(), result);} else {
            let _ = self.tx.send(Envelope { sender_id: session_id.into(), message: result });
        }
        matches.remove(session_id);
    }

    fn process_action(&self, envelope: Envelope, session_id: &str) {
        self.process_action_at(envelope,session_id,None);
    }
    fn process_action_at(&self, envelope: Envelope, session_id: &str, expected_tick: Option<u64>) {
        #[cfg(any(feature="portable-lab",feature="durable-matches"))]if self.checkpoint.writes_blocked(){self.reject_action(&envelope.sender_id,"checkpoint","CheckpointUnavailable");return;}
        if let GameMessage::Action(action) = envelope.message {
            let mut matches = self.matches.lock().unwrap();
            let current_match = match matches.get_mut(session_id) {
                Some(m) => m,
                None => return,
            };
            if ranked_presence::frozen(session_id) {
                self.reject_action(&envelope.sender_id,&action.entity_id,"OpponentDisconnected");return;
            }

            if expected_tick.is_some_and(|tick|tick!=current_match.state.tick) {
                self.reject_action(&envelope.sender_id,&action.entity_id,"StaleTick");return;
            }
            #[cfg(any(feature="portable-lab",feature="durable-matches"))]let before_match=current_match.clone();
            if !current_match.players.contains(&envelope.sender_id)
                || !current_match.state.teams.iter().any(|team|
                    team.player_id == envelope.sender_id && team.entities.iter().any(|e| e.id == action.entity_id)) {
                return;
            }
            if let Some(equipped)=current_match.state.equipped_skills.get(&action.entity_id) {
                let Some(actor)=current_match.state.entities.iter().find(|e|e.id==action.entity_id) else {self.reject_action(&envelope.sender_id,&action.entity_id,"InvalidStoredState");return;};
                let shape=actor.shape;
                let requested=match action.action_type {ActionType::SkillQ{..}=>Some(skill_for_key(shape,false)),ActionType::SkillE{..}=>Some(skill_for_key(shape,true)),_=>None};
                if requested.is_some_and(|requested|requested!=*equipped) {self.reject_action(&envelope.sender_id,&action.entity_id,"NotEquipped");return;}
            }
            #[cfg(any(feature="portable-lab",feature="durable-matches"))]let mut durable_events:Vec<Envelope>=Vec::new();
            let (game_over_msg, should_remove) = {
                let current_state = &mut current_match.state;

                // Simple authoritative logic: check if it is the entity's turn
                if action.entity_id != current_state.current_turn || current_state.entities.iter().find(|e| e.id == action.entity_id).map_or(true, |e| e.hp <= 0) {
                    if !current_state.equipped_skills.is_empty(){self.reject_action(&envelope.sender_id,&action.entity_id,"NotYourTurnOrDead");}return;
                }

                let mut entity_idx = None;
                let mut target_idx = None;

                for (i, e) in current_state.entities.iter().enumerate() {
                    if e.id == action.entity_id {
                        entity_idx = Some(i);
                    }
                    if let ActionType::Attack { ref target_id } = action.action_type {
                        if e.id == *target_id {
                            target_idx = Some(i);
                        }
                    }
                }

                if let Some(e_idx) = entity_idx {
                    let ap = current_state.entities[e_idx].ap;
                    let before_positions=current_state.entities.iter().map(|e|(e.id.clone(),e.x,e.y)).collect::<Vec<_>>();
                    let before_walls=current_state.trial_walls.clone();
                    let before_hp=current_state.entities.iter().map(|e|(e.id.clone(),e.x,e.y,e.hp)).collect::<Vec<_>>();
                    match action.action_type {
                        ActionType::AttackTerrain{x,y}=>{if let Err(reason)=trial_terrain::strike(current_state,e_idx,x,y){self.reject_action(&envelope.sender_id,&action.entity_id,reason);return;}}
                        ActionType::Move { x, y } => {
                            let cur_x = current_state.entities[e_idx].x;
                            let cur_y = current_state.entities[e_idx].y;
                            let dist = ((cur_x - x).abs() + (cur_y - y).abs()) as u32;

                            if !current_state.equipped_skills.is_empty() && (trial_terrain::blocked(current_state,x,y)||!(0..12).contains(&x)||!(0..10).contains(&y)||current_state.entities.iter().any(|e|e.id!=action.entity_id&&e.hp>0&&e.x==x&&e.y==y)) {self.reject_action(&envelope.sender_id,&action.entity_id,"BlockedOrOutside");return;}
                            if !current_state.equipped_skills.is_empty()&&(ap<1||dist<1||dist>genetics::movement(current_state,&action.entity_id) as u32||(x!=cur_x&&y!=cur_y)||dist>=2&&(1..dist as i32).any(|st|{let(mx,my)=(cur_x+(x-cur_x).signum()*st,cur_y+(y-cur_y).signum()*st);current_state.trial_pits.contains(&(mx,my))||trial_terrain::blocked(current_state,mx,my)||current_state.entities.iter().any(|e|e.hp>0&&e.x==mx&&e.y==my)})){self.reject_action(&envelope.sender_id,&action.entity_id,"InvalidMoveOrAP");return;}
                            if ap >= 1 && dist>=1 && dist<=genetics::movement(current_state,&action.entity_id)as u32 {
                                current_state.entities[e_idx].x = x;
                                current_state.entities[e_idx].y = y;
                                current_state.entities[e_idx].ap -= 1;
                            }
                        }
                        ActionType::Attack { .. } => {
                            if !current_state.equipped_skills.is_empty() {
                                let target=target_idx.and_then(|i|current_state.entities.get(i));
                                let reason=if ap<2 {Some("InsufficientAP")}else if target.is_none(){Some("InvalidTarget")}else{
                                    let t=target.unwrap();let actor=&current_state.entities[e_idx];
                                    if t.hp<=0{Some("TargetDead")}else if current_state.teams.iter().any(|team|team.entities.iter().any(|e|e.id==actor.id)&&team.entities.iter().any(|e|e.id==t.id)){Some("InvalidTarget")}else if (actor.x-t.x).abs()+(actor.y-t.y).abs()>1{Some("OutOfRange")}else{None}
                                };
                                if let Some(reason)=reason{self.reject_action(&envelope.sender_id,&action.entity_id,reason);return;}
                            }
                            if ap >= 2 {
                                if let Some(t_idx) = target_idx {
                                    if current_state.entities[t_idx].hp <= 0 { return; }
                                    let friendly = current_state.teams.iter().any(|team|
                                        team.entities.iter().any(|e| e.id == action.entity_id)
                                        && team.entities.iter().any(|e| e.id == current_state.entities[t_idx].id));
                                    if friendly { return; }
                                    let cur_x = current_state.entities[e_idx].x;
                                    let cur_y = current_state.entities[e_idx].y;
                                    let tar_x = current_state.entities[t_idx].x;
                                    let tar_y = current_state.entities[t_idx].y;
                                    let dist =
                                        ((cur_x - tar_x).abs() + (cur_y - tar_y).abs()) as u32;

                                    if dist <= 1 {
                                        let base=genetics::damage(current_state,&action.entity_id,20);let damage=crate::skills::fortress_damage(&current_state.entities[t_idx],base);
                                        current_state.entities[t_idx].hp -= damage;
                                        current_state.entities[e_idx].ap -= 2;
                                    }
                                }
                            }
                        }
                        ActionType::EndTurn => {
                            current_state.entities[e_idx].ap = 0;
                        }
                        ActionType::SkillQ { ref target_id } => {
                            if let Some(caster) = current_state
                                .entities
                                .iter()
                                .find(|e| e.id == action.entity_id)
                            {
                                let skill_type = match caster.shape {
                                    ShapeType::Triangle => SkillType::FiloEstocada,
                                    ShapeType::Square => SkillType::PlacaFortaleza,
                                    ShapeType::Circle => SkillType::OrbeSingularidad,
                                };
                                match execute_skill(
                                    current_state,
                                    &action.entity_id,
                                    target_id,
                                    skill_type,
                                ) {
                                    Ok(_) => {}
                                    Err(e) => {
                                        tracing::debug!("Skill Q failed: {:?}", e);if !current_state.equipped_skills.is_empty(){self.reject_action(&envelope.sender_id,&action.entity_id,&format!("{:?}",e));} return;
                                    }
                                }
                            }
                        }
                        ActionType::SkillE { ref target_id } => {
                            if let Some(caster) = current_state
                                .entities
                                .iter()
                                .find(|e| e.id == action.entity_id)
                            {
                                let skill_type = match caster.shape {
                                    ShapeType::Triangle => SkillType::FiloTorbellino,
                                    ShapeType::Square => SkillType::PlacaPulso,
                                    ShapeType::Circle => SkillType::OrbeTeleport,
                                };
                                match execute_skill(
                                    current_state,
                                    &action.entity_id,
                                    target_id,
                                    skill_type,
                                ) {
                                    Ok(_) => {}
                                    Err(e) => {
                                        tracing::debug!("Skill E failed: {:?}", e);if !current_state.equipped_skills.is_empty(){self.reject_action(&envelope.sender_id,&action.entity_id,&format!("{:?}",e));} return;
                                    }
                                }
                            }
                        }
                    }

                    for old in before_walls{if let Some(wall)=current_state.trial_walls.iter().find(|w|w.x==old.x&&w.y==old.y){if wall.hp!=old.hp{let cause=if matches!(action.action_type,ActionType::AttackTerrain{..}){"attack"}else{"push"};let event=Envelope{sender_id:session_id.into(),message:GameMessage::WallConsequence{x:wall.x,y:wall.y,hp:wall.hp,cause:cause.into()}};#[cfg(any(feature="portable-lab",feature="durable-matches"))]durable_events.push(event.clone());#[cfg(not(any(feature="portable-lab",feature="durable-matches")))]let _=self.tx.send(event);}}}
                    trial_terrain::cover(current_state,&before_hp);
                    if !current_state.equipped_skills.is_empty(){for e in &mut current_state.entities{if e.hp<=0{e.hp=0;e.ap=0;}}}
                    let terrain_deaths=apply_trial_pits(current_state,&before_positions);
                    for id in terrain_deaths{let unit=current_state.entities.iter().find(|e|e.id==id).unwrap();let cause=if matches!(action.action_type,ActionType::Move{..}){"movement"}else if id==action.entity_id{"teleport"}else{"displacement"};let event=Envelope{sender_id:session_id.into(),message:GameMessage::TerrainConsequence{entity_id:id,terrain:"pit".into(),x:unit.x,y:unit.y,cause:cause.into()}};#[cfg(any(feature="portable-lab",feature="durable-matches"))]durable_events.push(event.clone());#[cfg(not(any(feature="portable-lab",feature="durable-matches")))]let _=self.tx.send(event);}
                    // Turn logic: rotate through all living entities
                    if current_state.entities[e_idx].ap == 0 || current_state.entities[e_idx].hp<=0 {
                        let current_idx = e_idx;
                        let next_idx = (1..=current_state.entities.len())
                            .map(|offset| (current_idx + offset) % current_state.entities.len())
                            .find(|&idx| current_state.entities[idx].hp > 0)
                            .unwrap_or(current_idx);
                        let next_id = current_state.entities[next_idx].id.clone();

                        current_state.current_turn = next_id.clone();
                        // Reset AP for the next entity
                        current_state.entities[next_idx].ap = genetics::max_ap(current_state,&next_id);
                        crate::skills::advance_approved_clocks(&mut current_state.entities[next_idx]);
                    }

                    // Keep nested team snapshots consistent with the authoritative entity vector.
                    for team in &mut current_state.teams {
                        for entity in &mut team.entities {
                            if let Some(updated) = current_state.entities.iter().find(|e| e.id == entity.id) { *entity = updated.clone(); }
                        }
                        if team.entities.iter().any(|e| e.id == current_state.current_turn) {
                            team.active_entity_id = current_state.current_turn.clone();
                            current_state.current_team_id = team.id.clone();
                        }
                    }
                    current_state.tick += 1;

                    // A casualty removes only that unit from the turn rotation.
                    // Victory requires eliminating all living units of the opponent team.
                    let all_eliminated=!current_state.teams.is_empty()&&current_state.entities.iter().all(|e|e.hp<=0);
                    let defeated_team = current_state.teams.iter().find(|team|
                        !team.entities.is_empty() && team.entities.iter().all(|e| e.hp <= 0));
                    if all_eliminated && !current_state.equipped_skills.is_empty(){
                        for e in &mut current_state.entities{e.ap=0;}
                        for team in &mut current_state.teams{for e in &mut team.entities{e.ap=0;}}
                        #[cfg(not(any(feature="portable-lab",feature="durable-matches")))]let _=self.tx.send(Envelope{sender_id:session_id.into(),message:GameMessage::GameState(current_state.clone())});
                        (Envelope{sender_id:session_id.into(),message:GameMessage::MatchDraw{score:0}},true)
                    }else if let Some(defeated) = defeated_team {
                        let winner_player_id = match current_state.teams.iter().find(|t|
                            t.player_id != defeated.player_id && t.entities.iter().any(|e| e.hp > 0)) {
                            Some(t) => t.player_id.clone(), None => return,
                        };
                        let remaining_hp = current_state.teams.iter()
                            .find(|t| t.player_id == winner_player_id)
                            .and_then(|t| t.entities.iter().find(|e| e.hp > 0))
                            .map(|e| e.hp).unwrap_or(0);
                        let ticks = current_state.tick;
                        let final_score = if current_state.equipped_skills.is_empty() {calculate_score(remaining_hp, ticks)} else {0};

                        // Deliver final HP/AP before the result, not the preceding action's view.
                        #[cfg(not(any(feature="portable-lab",feature="durable-matches")))]let _ = self.tx.send(Envelope { sender_id: session_id.to_string(), message: GameMessage::GameState(current_state.clone()) });
                        let game_over = Envelope {
                            sender_id: session_id.to_string(),
                            message: GameMessage::GameOver {
                                winner_id: winner_player_id,
                                score: final_score,
                                surrender: None,
                            },
                        };
                        (game_over, true)
                    } else if !current_state.equipped_skills.is_empty()&&current_state.tick>=600 {
                        #[cfg(not(any(feature="portable-lab",feature="durable-matches")))]let _=self.tx.send(Envelope{sender_id:session_id.into(),message:GameMessage::GameState(current_state.clone())});
                        (Envelope{sender_id:session_id.into(),message:GameMessage::MatchDraw{score:0}},true)
                    } else {
                        // Broadcast new state
                        let state_update = Envelope {
                            sender_id: session_id.to_string(),
                            message: GameMessage::GameState(current_state.clone()),
                        };
                        (state_update, false)
                    }
                } else {
                    return;
                }
            };

            #[cfg(any(feature="portable-lab",feature="durable-matches"))]
            {if let Err(error)=self.checkpoint.checkpoint_typed(session_id,current_match,if should_remove{Some(&game_over_msg.message)}else{None}){*current_match=before_match;#[cfg(any(test,feature="local-hosted"))]if self.checkpoint.ownership_lost(&error){tracing::warn!("Match ownership lost at checkpoint: players revoked and match removed from memory (match {})",session_id);let players=current_match.players.clone();self.checkpoint.hosted_forget_match(session_id);self.checkpoint.hosted_revoke_players(&players);matches.remove(session_id);return;}if matches!(error,crate::match_checkpoint::CheckpointError::NotCommitted(_)){self.reject_action(&envelope.sender_id,&action.entity_id,"CheckpointUnavailable");tracing::warn!("Checkpoint not committed, action rejected, writes stay open: {}",error);return;}self.checkpoint.block_writes();self.reject_action(&envelope.sender_id,&action.entity_id,"CheckpointUnavailable");tracing::error!("Checkpoint failed: {}",error);return;}for event in durable_events{let _=self.tx.send(event);}if should_remove{let _=self.tx.send(Envelope{sender_id:session_id.into(),message:GameMessage::GameState(current_match.state.clone())});}}
            // Ranking effects follow successful checkpoint confirmation, never precede it.
            if should_remove && !lab::enabled() && current_match.state.equipped_skills.is_empty() {
                if let (Some(pool),GameMessage::GameOver{winner_id,score,..})=(self.pool.as_ref(),&game_over_msg.message){let pool=pool.clone();let winner_id=winner_id.clone();let score=*score;tokio::spawn(async move{let _=sqlx::query("INSERT INTO rankings (player_id,score,season)VALUES($1,$2,$3)").bind(winner_id).bind(score).bind(1).execute(&pool).await;});}
            }
            if should_remove && lab::enabled() && session_id.starts_with("lab_") {
                self.publish_lab_result(session_id, current_match.state.clone(), game_over_msg.message);
            } else { let _ = self.tx.send(game_over_msg); }
            if should_remove {
                matches.remove(session_id);
            }
        }
    }
}

#[cfg(not(feature="portable-extraction"))]
#[tokio::main]
async fn main() {
    #[cfg(feature="portable-lab")]
    std::panic::set_hook(Box::new(|info|portable_lab::startup_failure(&format!("Fallo no recuperable: {info}"))));
    #[cfg(feature="portable-lab")]
    let portable=match portable_lab::Runtime::start().await{Ok(runtime)=>runtime,Err(error)=>{portable_lab::startup_failure(&error.to_string());std::process::exit(1);}};
    #[cfg(not(feature="portable-lab"))]
    dotenvy::dotenv().ok();
    #[cfg(not(feature="portable-lab"))]
    let bind_address = web_boundary::local_bind_address(std::env::var("MEOW_BIND_ADDR").ok().as_deref())
        .expect("Unsafe or invalid network configuration");
    #[cfg(not(feature="portable-lab"))]
    tracing_subscriber::registry().with(tracing_subscriber::fmt::layer()).init();
    #[cfg(feature="portable-lab")]
    {
      use tracing_subscriber::layer::SubscriberExt;
      use tracing_subscriber::Layer;
      let path=std::env::current_exe().unwrap().parent().unwrap().join("servidor.log");
      let log=std::fs::OpenOptions::new().create(true).append(true).open(path).expect("No se pudo crear servidor.log");
      tracing_subscriber::registry().with(tracing_subscriber::fmt::layer().with_ansi(false).with_writer(log).with_filter(tracing_subscriber::filter::LevelFilter::INFO)).init();
    }

    #[cfg(feature="private-hosted")]
    if std::env::args().any(|a| a == "--private-hosted" || a == "--private-issue" || a == "--private-provision" || a == "--private-close-season" || a == "--private-set-password") {
        private_hosted_runner::run().await;
        return;
    }

    #[cfg(feature="dev-hosted-runner")]
    if std::env::args().any(|a| a == "--dev-synthetic-hosted") {
        dev_hosted_runner::run().await;
        return;
    }

    if let Ok(value)=std::env::var("MEOW_LOCAL_HOSTED"){assert!(value=="0"||value=="1","MEOW_LOCAL_HOSTED must be 0 or 1");}
    #[cfg(not(feature="local-hosted"))]
    assert!(std::env::var("MEOW_LOCAL_HOSTED").as_deref()!=Ok("1"),"MEOW_LOCAL_HOSTED requested but local-hosted feature not compiled");
    #[cfg(feature="local-hosted")]
    if std::env::var("MEOW_LOCAL_HOSTED").as_deref()==Ok("1") {
        assert!(lab::enabled() && lab_equipment::enabled(),"Local hosted requires persistent equipment laboratory");
        let url=std::env::var("DATABASE_URL").expect("Local hosted requires explicit DATABASE_URL");
        let service=experimental_hosted_service::HostedService::restore(url).await.expect("Local hosted restore failed");
        let sessions=web_identity::SessionRegistry::locked(&format!("http://{bind_address}"));
        let listener=tokio::net::TcpListener::bind(bind_address).await.expect("Local bind failed");
        tracing::info!("Local hosted lifecycle at {}; no account verifier configured, all authenticated routes deny access",bind_address);
        service.serve_until(listener,sessions,async{let _=tokio::signal::ctrl_c().await;}).await.expect("Local hosted service failed");
        return;
    }

    let ephemeral=std::env::var("MEOW_TRIAL_EPHEMERAL").as_deref()==Ok("1");
    if ephemeral&&(lab::enabled()||std::env::var("MEOW_LOADOUT_EXPERIMENT").as_deref()!=Ok("1")){panic!("Ephemeral mode requires loadout experiment and forbids saved laboratory");}
    #[cfg(feature="portable-lab")]
    let pool=Some(portable.pool.clone());
    #[cfg(not(feature="portable-lab"))]
    let pool=if ephemeral{tracing::info!("Temporary experiment: database disabled, no saved individuals or rewards");None}else{
      let database_url=std::env::var("DATABASE_URL").unwrap_or_else(|_|"postgres://user:password@localhost:5432/proyectopoligono".into());
      Some(sqlx::PgPool::connect(&database_url).await.expect("Failed to connect to database"))
    };

    #[cfg(all(feature="durable-matches",not(feature="portable-lab")))]
    {
        assert!(!ephemeral && lab::enabled(),"Durable match adapter requires persistent scoped laboratory data");
        match_checkpoint::migrate(pool.as_ref().expect("Durable matches require PostgreSQL")).await.expect("Checkpoint migration failed");
    }
    if lab::enabled() {
        let count=lab::recover(pool.as_ref().unwrap()).await.expect("Laboratory pending results could not be recovered; refusing service");
        tracing::info!("Recovered {} decided laboratory results",count);
    }
    let (tx, _rx) = broadcast::channel(100);

    let app_state = Arc::new(AppState {
        connections: Mutex::new(HashMap::new()),
        tx,
        matches: Mutex::new(HashMap::new()),
        bot_matches: Mutex::new(HashMap::new()),
        matchmaker: Mutex::new(Matchmaker {enrolling:Default::default(),
            saved_choices: HashMap::new(),orders: HashMap::new(),loadouts: HashMap::new(), queue: VecDeque::new(),
        }),
        pool,
        #[cfg(feature="portable-lab")]checkpoint:portable.checkpoint_store(),
        #[cfg(all(feature="durable-matches",not(feature="portable-lab")))]checkpoint:match_checkpoint::CheckpointStore::database(std::env::var("DATABASE_URL").expect("Durable matches require explicit DATABASE_URL")),
    });

    #[cfg(all(feature="durable-matches",not(feature="portable-lab")))]
    match_checkpoint::restore(app_state.pool.as_ref().unwrap(),&app_state).await.expect("Active match recovery failed; refusing service");
    #[cfg(feature="portable-lab")]portable.restore(&app_state).await.expect("No se pudo recuperar el encuentro; datos conservados");
    if std::env::var("MEOW_LOADOUT_EXPERIMENT").as_deref()==Ok("1")&&(!lab::enabled()||lab_equipment::enabled()){
      let practice=app_state.clone();tokio::spawn(async move{let mut timer=tokio::time::interval(std::time::Duration::from_millis(650));loop{timer.tick().await;let jobs={#[cfg(feature="portable-lab")]let connected=practice.connections.lock().unwrap().keys().cloned().collect::<Vec<_>>();let matches=practice.matches.lock().unwrap();matches.iter().filter_map(|(sid,game)|{let bot=game.practice_player.as_ref()?;if std::env::var("MEOW_LAB_HOTSEAT").as_deref()==Ok("1"){return None}#[cfg(feature="portable-lab")]if !game.players.iter().filter(|p|*p!=bot).any(|p|connected.contains(p)){return None;}let(entity,action_type)=trial_practice::choose(&game.state,bot)?;Some((sid.clone(),game.state.tick,Envelope{sender_id:bot.clone(),message:GameMessage::Action(crate::messages::Action{entity_id:entity,action_type})}))}).collect::<Vec<_>>()};for(sid,tick,action)in jobs{let fallback=match &action.message{GameMessage::Action(a)=>Some((action.sender_id.clone(),a.entity_id.clone())),_=>None};practice.process_action(action,&sid);let stalled=practice.matches.lock().unwrap().get(&sid).is_some_and(|g|g.state.tick==tick);if stalled{if let Some((sender_id,entity_id))=fallback{practice.process_action(Envelope{sender_id,message:GameMessage::Action(crate::messages::Action{entity_id,action_type:ActionType::EndTurn})},&sid);}}}}});
    }

    let preview=std::env::var("MEOW_PREVIEW_LOCAL").as_deref()==Ok("1");
    if preview{assert!(ephemeral&&!lab::enabled(),"Preview requires ephemeral mode without lab");}
    let base=Router::new().route("/health",get(||async{"OK"})).route("/ws",get(ws_handler));
    let base=if preview{base}else{base.route("/breed",post(breed_handler)).route("/roster/breed",post(roster_breed_handler)).route("/rankings",get(get_rankings))};
    let mut app=base.with_state(app_state.clone());
    if preview{app=preview_host::configure(app,std::env::var("MEOW_PREVIEW_DIST").expect("Preview dist required"),std::env::var("MEOW_PREVIEW_ORIGIN").expect("Preview origin required"),std::env::var("MEOW_PREVIEW_KEY_FILE").expect("Preview key file required"));}
    if lab::enabled() {
        let pool=app_state.pool.clone().unwrap();
        app=app.route("/lab/roster/:player", get(move |axum::extract::Path(player): axum::extract::Path<String>| {let pool=pool.clone();async move {
            let rows=sqlx::query_as::<_,(i32,String,String)>("SELECT e.id,e.shape_type,o.life_state FROM lab_owned_units o JOIN entities e ON e.id=o.entity_id WHERE o.player_id=$1 ORDER BY e.id").bind(player).fetch_all(&pool).await;
            match rows {Ok(rows)=>Ok(Json(rows)),Err(_)=>Err(axum::http::StatusCode::SERVICE_UNAVAILABLE)}
        }}));
    }

    #[cfg(feature="portable-lab")]
    {portable.serve(app,app_state).await.expect("Meow se detuvo con un error");}
    #[cfg(not(feature="portable-lab"))]
    {
    let addr = bind_address;
    tracing::info!("Server listening on {}", addr);

    let listener = tokio::net::TcpListener::bind(&addr).await.unwrap();
    axum::serve(listener, app).await.unwrap();
    }
}

async fn ws_handler(
    ws: WebSocketUpgrade,
    State(state): State<Arc<AppState>>,
) -> impl axum::response::IntoResponse {
    ws.on_upgrade(|socket| handle_socket(socket, state, None))
}

async fn handle_socket(socket: WebSocket, state: Arc<AppState>, verified: Option<web_identity::VerifiedPlayer>) {
    let (mut sender, mut receiver) = socket.split();
    let mut rx = state.tx.subscribe();

    let current_session_id = Arc::new(Mutex::new(None));
    let initial_user = verified.as_ref().map(|player| player.id().to_string());
    if let Some(player) = &initial_user {
        *state.connections.lock().unwrap().entry(player.clone()).or_default() += 1;
    }
    let current_user_id = Arc::new(Mutex::new(initial_user));

    let session_id_for_send = current_session_id.clone();
    let user_id_for_send = current_user_id.clone();

    #[cfg(any(test,feature="local-hosted"))]let hosted_epoch=verified.as_ref().map(|p|state.checkpoint.hosted_player_epoch(p.id()));
    #[cfg(any(test,feature="local-hosted"))]let hosted_send_state=state.clone();
    let verified_for_send = verified.clone();
    // Task to send messages from broadcast to websocket
    let mut send_task = tokio::spawn(async move {
        loop {
            match rx.recv().await {
                Ok(envelope) => {
                    #[cfg(any(test,feature="local-hosted"))]if hosted_send_state.checkpoint.is_hosted_writer()&&(hosted_send_state.checkpoint.writes_blocked()||verified_for_send.as_ref().is_some_and(|p|hosted_send_state.checkpoint.hosted_player_revoked(p.id())||Some(hosted_send_state.checkpoint.hosted_player_epoch(p.id()))!=hosted_epoch)){break;}
                    if verified_for_send.as_ref().is_some_and(|p| !p.is_active()) { break; }
                    let should_send = match &envelope.message {
                        GameMessage::LabReport(_) | GameMessage::ActionRejected{..} => user_id_for_send.lock().unwrap().as_ref()==Some(&envelope.sender_id),
                        GameMessage::MatchFound { session_id, .. } => {
                            let uid = user_id_for_send.lock().unwrap();
                            if let Some(uid) = uid.as_ref() {
                                if uid == &envelope.sender_id {
                                    let mut sid = session_id_for_send.lock().unwrap();
                                    *sid = Some(session_id.clone());
                                    true
                                } else {
                                    false
                                }
                            } else {
                                false
                            }
                        }
                        GameMessage::GameState(_) | GameMessage::GameOver { .. } | GameMessage::MatchDraw{..} | GameMessage::WallConsequence{..} | GameMessage::TerrainConsequence{..} => {
                            let mut sid = session_id_for_send.lock().unwrap();
                            let permitted=sid.as_ref()==Some(&envelope.sender_id);
                            if permitted&&matches!(&envelope.message,GameMessage::GameOver{..}|GameMessage::MatchDraw{..}){*sid=None;}
                            permitted
                        }
                        _ => verified_for_send.is_none(),
                    };

                    if should_send {
                        if let Ok(text) = serde_json::to_string(&envelope) {
                            if sender.send(Message::Text(text)).await.is_err() {
                                break;
                            }
                        }
                    }
                }
                Err(broadcast::error::RecvError::Lagged(count)) => {
                    tracing::warn!("Client lagged by {} messages", count);
                    if verified_for_send.is_some() {
                        break;
                    }
                    continue;
                }
                Err(broadcast::error::RecvError::Closed) => {
                    break;
                }
            }
        }
    });

    let session_id_for_recv = current_session_id.clone();
    let user_id_for_recv = current_user_id.clone();

    #[cfg(any(test,feature="local-hosted"))]let hosted_lifetime_user=current_user_id.clone();
    #[cfg(any(test,feature="local-hosted"))]let hosted_lifetime_state=state.clone();
    let identity_for_lifetime=verified.clone();
    let state_for_cleanup=state.clone();
    let user_for_cleanup=current_user_id.clone();
    // Task to receive messages from websocket and send them to broadcast
    let mut recv_task = tokio::spawn(async move {
        while let Some(msg) = receiver.next().await {
            match msg {
                Ok(Message::Text(text)) => {
                    if verified.as_ref().is_some_and(|p| !p.is_active()) { break; }
                    #[cfg(any(test,feature="local-hosted"))]if state.checkpoint.is_hosted_writer()&&(state.checkpoint.writes_blocked()||verified.as_ref().is_some_and(|p|state.checkpoint.hosted_player_revoked(p.id())||Some(state.checkpoint.hosted_player_epoch(p.id()))!=hosted_epoch)){break;}
                    if let Ok(envelope) = serde_json::from_str::<Envelope>(&text) {
                        {
                            let mut uid = user_id_for_recv.lock().unwrap();
                            if uid.is_none() {
                                *state.connections.lock().unwrap().entry(envelope.sender_id.clone()).or_default() += 1;
                                *uid = Some(envelope.sender_id.clone());
                            }
                        }

                        // A connection cannot change identity in later envelopes.
                        if user_id_for_recv.lock().unwrap().as_ref() != Some(&envelope.sender_id) { continue; }
                        if std::env::var("MEOW_PREVIEW_LOCAL").as_deref()==Ok("1"){
                          let permitted=matches!(&envelope.message,GameMessage::PracticeJoin{..}|GameMessage::Action(_)|GameMessage::Surrender|GameMessage::MatchmakingLeave)||matches!(&envelope.message,GameMessage::MatchmakingJoin{mode,loadout:Some(_),..}if mode=="experiment");
                          if !permitted{continue;}
                        }
                        if lab_equipment::enabled()&&std::env::var("MEOW_LAB_PRACTICE_PLAYER").as_deref()==Ok(envelope.sender_id.as_str()){continue;}
                        #[cfg(any(feature="portable-lab",feature="durable-matches"))]if state.checkpoint.writes_blocked()&&matches!(&envelope.message,GameMessage::SaveLineup{..}|GameMessage::ClubAction{..}|GameMessage::LabEquip{..}|GameMessage::LabPractice{..}|GameMessage::TrialJoin{..}|GameMessage::MatchmakingJoin{..}|GameMessage::PracticeJoin{..}){state.reject_action(&envelope.sender_id,"checkpoint","CheckpointUnavailable");continue;}
                        #[cfg(any(test,feature="local-hosted"))]if state.checkpoint.is_hosted_writer()&&!matches!(&envelope.message,GameMessage::LabInspect|GameMessage::TurnAction{..}){state.reject_action(&envelope.sender_id,"hosted","HostedOperationUnavailable");continue;}
                        match envelope.message {
                            GameMessage::MatchmakingJoin { .. } | GameMessage::MatchmakingLeave => {
                                tracing::debug!(
                                    "Received matchmaking message from {}",
                                    envelope.sender_id
                                );
                                if lab::enabled() {
                                    if matches!(envelope.message, GameMessage::MatchmakingJoin{..}) {
                                        if let Err(e)=lab::join(&state,&envelope.sender_id).await {tracing::error!("Lab join rejected: {}",e);}
                                    } else {state.process_matchmaking(envelope);}
                                } else {state.process_matchmaking(envelope);}
                            }
                            GameMessage::PracticeJoin{loadout,order} if !lab::enabled()&&std::env::var("MEOW_LOADOUT_EXPERIMENT").as_deref()==Ok("1")=>{
                                state.start_practice(&envelope.sender_id,loadout,order);
                            }
                            GameMessage::SaveLineup{expected_day,ref choices} if lab_equipment::enabled()=>{if state.pool.is_none(){state.reject_action(&envelope.sender_id,"preparation","DatabaseUnavailable");continue;}let error=club::save_lineup(state.pool.as_ref().unwrap(),&envelope.sender_id,choices.clone(),expected_day).await.err();let mut report=lab::inspect(state.pool.as_ref().unwrap(),&envelope.sender_id).await.unwrap_or_else(|e|serde_json::json!({"error":e}));if let Some(error)=error{report["equipment_error"]=error.into();}let _=state.tx.send(Envelope{sender_id:envelope.sender_id,message:GameMessage::LabReport(report)});},
                            GameMessage::ClubAction{ref deployment_order,expected_day,ref action,first,second,ability} if lab_equipment::enabled()=>{
                                if let Some(pool)=state.pool.as_ref(){let error=club::act_with_deployment(pool,&envelope.sender_id,action,first,second,ability,expected_day,deployment_order.as_deref()).await.err();let mut report=lab::inspect(pool,&envelope.sender_id).await.unwrap_or_else(|e|serde_json::json!({"error":e}));if let Some(error)=error{report["equipment_error"]=error.into();}let _=state.tx.send(Envelope{sender_id:envelope.sender_id,message:GameMessage::LabReport(report)});}
                            }
                            GameMessage::LabEquip{entity_id,ref chip_id,ability} if lab_equipment::enabled()=>{
                                if let Some(pool)=state.pool.as_ref(){let error=lab_equipment::edit(pool,&envelope.sender_id,entity_id,chip_id.as_deref(),ability).await.err();if state.matches.lock().unwrap().values().any(|m|m.players.contains(&envelope.sender_id)){state.reject_action(&envelope.sender_id,"equipment",error.as_deref().unwrap_or("Equipment locked during encounter"));continue;}let mut report=lab::inspect(pool,&envelope.sender_id).await.unwrap_or_else(|e|serde_json::json!({"error":e}));if let Some(error)=error{report["equipment_error"]=error.into();}let _=state.tx.send(Envelope{sender_id:envelope.sender_id,message:GameMessage::LabReport(report)});}
                            }
                            GameMessage::LabPractice{ref choices} if lab_equipment::enabled()=>{if let Err(error)=lab::practice(&state,&envelope.sender_id,choices.clone()).await{if let Some(pool)=state.pool.as_ref(){let mut report=lab::inspect(pool,&envelope.sender_id).await.unwrap_or_else(|e|serde_json::json!({"error":e}));report["equipment_error"]=error.into();let _=state.tx.send(Envelope{sender_id:envelope.sender_id,message:GameMessage::LabReport(report)});}}}
                            GameMessage::TrialJoin {ref choices} if lab::enabled() && std::env::var("MEOW_LOADOUT_EXPERIMENT").as_deref()==Ok("1") => {
                                if let Err(error)=lab::join_selected(&state,&envelope.sender_id,choices.clone()).await {state.reject_action(&envelope.sender_id,"preparation",&error);}
                            }
                            GameMessage::TrialJoin{..}|GameMessage::LabInspect if std::env::var("MEOW_TRIAL_EPHEMERAL").as_deref()==Ok("1")=>{let _=state.tx.send(Envelope{sender_id:envelope.sender_id,message:GameMessage::LabReport(serde_json::json!({"error":"Modo temporal sin base: no hay roster guardado. Abrí el ensayo sin saved_trial ni lab_view."}))});}
                            GameMessage::LabInspect if lab::enabled() => {
                                // Saved practice survives a tab closing. Reattach without enrolling
                                // again, refilling resources, or leaving its individuals locked forever.
                                let active={let games=state.matches.lock().unwrap();games.iter().find(|(_,g)|(verified.is_some()||g.practice_player.is_some())&&g.players.contains(&envelope.sender_id)).map(|(sid,g)|(sid.clone(),g.state.clone()))};
                                if let Some((sid,snapshot))=active{#[cfg(any(test,feature="local-hosted"))]if state.checkpoint.is_hosted_writer(){if let Some(pool)=&state.pool{if !state.checkpoint.hosted_route(pool,&sid).await{if let Some(game)=state.matches.lock().unwrap().remove(&sid){state.checkpoint.hosted_revoke_players(&game.players);}break;}}}if ranked_presence::mark_present(&sid,&envelope.sender_id){let others:Vec<String>=state.matches.lock().unwrap().get(&sid).map(|g|g.players.iter().filter(|p|**p!=envelope.sender_id).cloned().collect()).unwrap_or_default();for o in others{let _=state.tx.send(Envelope{sender_id:o,message:GameMessage::ActionRejected{entity_id:"opponent".into(),code:"OpponentReconnected".into()}});}for o in state.matches.lock().unwrap().get(&sid).map(|g|g.players.iter().filter(|p|**p!=envelope.sender_id&&ranked_presence::is_absent(&sid,p)).cloned().collect::<Vec<String>>()).unwrap_or_default(){let _=o;let _=state.tx.send(Envelope{sender_id:envelope.sender_id.clone(),message:GameMessage::ActionRejected{entity_id:"opponent".into(),code:"OpponentDisconnected".into()}});}}let _=state.tx.send(Envelope{sender_id:envelope.sender_id,message:GameMessage::MatchFound{session_id:sid.clone(),opponent_name:if verified.is_some(){"Encuentro recuperado".into()}else{"Práctica con equipo guardado".into()}}});let _=state.tx.send(Envelope{sender_id:sid,message:GameMessage::GameState(snapshot)});continue;}
                                if let Some(pool)=state.pool.as_ref() {
                                    // Persistent result for someone who comes back after an annulled ranked encounter (kept 24 h, then silent).
                                    let voided:Option<String>=sqlx::query_scalar("SELECT (SELECT to_regclass('lab_matches') IS NOT NULL AND EXISTS(SELECT 1 FROM information_schema.columns WHERE table_name='lab_matches' AND column_name='voided_at') AND EXISTS(SELECT 1 FROM lab_matches m JOIN lab_match_units u ON u.match_id=m.id WHERE u.player_id=$1 AND m.state='voided' AND (to_jsonb(m)->>'voided_at')::timestamptz > now()-interval '24 hours') THEN (SELECT m.outcome->>'reason' FROM lab_matches m JOIN lab_match_units u ON u.match_id=m.id WHERE u.player_id=$1 AND m.state='voided' ORDER BY (to_jsonb(m)->>'voided_at')::timestamptz DESC LIMIT 1) END)").bind(&envelope.sender_id).fetch_one(pool).await.ok().flatten();
                                    if let Some(reason)=voided {let _=state.tx.send(Envelope{sender_id:envelope.sender_id.clone(),message:GameMessage::ActionRejected{entity_id:"match".into(),code:if reason=="server_restart_nobody_returned"{"MatchVoidedRestart".into()}else{"MatchVoided".into()}}});}
                                }
                                if let Some(pool)=state.pool.as_ref() {
                                    let report=match lab::inspect(pool,&envelope.sender_id).await {Ok(v)=>v,Err(e)=>serde_json::json!({"error":e})};
                                    let _=state.tx.send(Envelope{sender_id:envelope.sender_id,message:GameMessage::LabReport(report)});
                                }
                            }
                            GameMessage::Surrender => {
                                let sid = session_id_for_recv.lock().unwrap();
                                if let Some(sid) = sid.as_ref() { state.process_surrender(envelope, sid); }
                            }
                            GameMessage::TurnAction{ref match_id,expected_tick,ref action} if verified.is_some() => {
                                let sid=session_id_for_recv.lock().unwrap().clone();
                                if sid.as_ref()!=Some(match_id){state.reject_action(&envelope.sender_id,&action.entity_id,"WrongMatch");continue;}
                                let acting=if std::env::var("MEOW_LAB_HOTSEAT").as_deref()==Ok("1")&&lab::enabled(){hotseat_owner(&state,match_id,&envelope.sender_id,&action.entity_id).unwrap_or_else(||envelope.sender_id.clone())}else{envelope.sender_id.clone()};
                                state.process_action_at(Envelope{sender_id:acting,message:GameMessage::Action(action.clone())},match_id,Some(expected_tick));
                            }
                            GameMessage::Action(_) if verified.is_some() => {
                                state.reject_action(&envelope.sender_id,"action","SequencedActionRequired");
                            }
                            GameMessage::Action(_) => {
                                let sid = session_id_for_recv.lock().unwrap();
                                if let Some(sid) = sid.as_ref() {
                                    if sid.starts_with("bot_match_") {
                                        state.process_bot_match(envelope, sid);
                                    } else {
                                        state.process_action(envelope, sid);
                                    }
                                }
                            }
                            _ => {}
                        }
                    } else {
                        tracing::warn!("Invalid text message: {}", text);
                    }
                }
                Ok(Message::Close(_)) => break,
                Ok(_) => continue, // Ignore Ping, Pong, Binary, etc.
                Err(_) => break,
            }
        }
    });

    // If one task ends, abort the other
    tokio::select! {
        _ = async{#[cfg(any(test,feature="local-hosted"))]loop{if hosted_lifetime_state.checkpoint.is_hosted_writer()&&(hosted_lifetime_state.checkpoint.writes_blocked()||hosted_lifetime_user.lock().unwrap().as_ref().is_some_and(|p|hosted_lifetime_state.checkpoint.hosted_player_revoked(p)||Some(hosted_lifetime_state.checkpoint.hosted_player_epoch(p))!=hosted_epoch)){break;}tokio::time::sleep(std::time::Duration::from_millis(50)).await;}#[cfg(not(any(test,feature="local-hosted")))]std::future::pending::<()>().await;} => {send_task.abort();recv_task.abort();},
        _ = web_identity::wait_inactive(identity_for_lifetime) => {send_task.abort();recv_task.abort();},
        _ = portable_closed() => {send_task.abort();recv_task.abort();},
        _ = preview_host::wait_closed() => {send_task.abort();recv_task.abort();},
        _ = (&mut send_task) => recv_task.abort(),
        _ = (&mut recv_task) => send_task.abort(),
    };
    let departed=user_for_cleanup.lock().unwrap().clone();
    if let Some(player)=departed{
        // A sibling tab still owns this player's queue/practice session.
        // Hold the registry through cleanup so a new socket cannot slip between
        // the last-disconnect decision and removal.
        let mut connections=state_for_cleanup.connections.lock().unwrap();
        if let Some(count)=connections.get_mut(&player){*count-=1;if *count>0{return;}}
        connections.remove(&player);
        state_for_cleanup.matches.lock().unwrap().retain(|_,game|!(game.practice_player.is_some()&&!lab::enabled()&&game.players.contains(&player)));
        // Ranked human encounter: freeze, then surrender when the window ends (only if this human is still absent).
        #[cfg(any(test,feature="local-hosted"))]{
            let sids:Vec<String>=state_for_cleanup.matches.lock().unwrap().iter().filter(|(_,g)|g.practice_player.is_none()&&g.players.contains(&player)).map(|(sid,_)|sid.clone()).collect();
            if !sids.is_empty()&&state_for_cleanup.pool.is_some(){
                let st=state_for_cleanup.clone();let who=player.clone();
                tokio::spawn(async move{for sid in sids{
                    let Some(pool)=st.pool.as_ref() else{return};
                    let ranked:bool=sqlx::query_scalar("SELECT COALESCE((to_jsonb(lab_matches)->>'ranked')::boolean,false) FROM lab_matches WHERE id=$1 AND state='active'").bind(&sid).fetch_optional(pool).await.ok().flatten().unwrap_or(false);
                    if !ranked{continue;}
                    let others:Vec<String>=st.matches.lock().unwrap().get(&sid).map(|g|g.players.iter().filter(|p|**p!=who).cloned().collect()).unwrap_or_default();for o in others{let _=st.tx.send(Envelope{sender_id:o,message:GameMessage::ActionRejected{entity_id:"opponent".into(),code:"OpponentDisconnected".into()}});}
                    ranked_presence::arm_absence(st.clone(),sid.clone(),who.clone());
                }});
            }
        }
        state_for_cleanup.process_matchmaking(Envelope{sender_id:player,message:GameMessage::MatchmakingLeave});
    }
}

#[derive(serde::Deserialize)]
struct BreedRequest {
    parent_a: Entity,
    parent_b: Entity,
    score: f32,
}

#[derive(serde::Deserialize)]
struct RosterBreedRequest {
    player_id: String,
    parent_a_id: String,
    parent_b_id: String,
    score: f32,
}

#[derive(serde::Serialize)]
struct RosterBreedResponse {
    success: bool,
    child: Option<Entity>,
    error: Option<String>,
}

fn calculate_score(remaining_hp: i32, ticks: u64) -> i32 {
    // Basic scoring formula
    (1000 + remaining_hp * 10 - (ticks as i32 * 2)).max(0)
}

#[derive(serde::Serialize)]
struct RankingEntry {
    player_id: String,
    score: i32,
    season: i32,
}

async fn get_rankings(State(state): State<Arc<AppState>>) -> Json<Vec<RankingEntry>> {
    use sqlx::Row;
    let pool = match &state.pool {
        Some(p) => p,
        None => return Json(vec![]),
    };
    let rows =
        sqlx::query("SELECT player_id, score, season FROM rankings ORDER BY score DESC LIMIT 10")
            .fetch_all(pool)
            .await
            .unwrap_or_default();

    let rankings = rows
        .into_iter()
        .map(|row| RankingEntry {
            player_id: row.get("player_id"),
            score: row.get("score"),
            season: row.get("season"),
        })
        .collect();

    Json(rankings)
}

async fn breed_handler(Json(payload): Json<BreedRequest>) -> Json<Entity> {
    let bonus = if payload.score > 50000.0 {
        0.20
    } else if payload.score > 10000.0 {
        0.12
    } else if payload.score > 2000.0 {
        0.05
    } else {
        0.0
    };

    let child = Entity::breed(&payload.parent_a, &payload.parent_b, bonus);
    Json(child)
}

async fn roster_breed_handler(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<RosterBreedRequest>,
) -> Json<RosterBreedResponse> {
    use crate::teams::{TeamManager, MAX_ROSTER_SIZE};

    let team_manager = TeamManager::new(state.pool.clone());

    if payload.parent_a_id == payload.parent_b_id {
        return Json(RosterBreedResponse {
            success: false,
            child: None,
            error: Some("Cannot breed entity with itself".to_string()),
        });
    }

    let roster = team_manager.get_player_roster(&payload.player_id).await;

    if lab::enabled() {
        for id in [&payload.parent_a_id,&payload.parent_b_id] {
            let allowed=match (id.parse::<i32>(),state.pool.as_ref()) {(Ok(id),Some(pool))=>lab::selectable(pool,&payload.player_id,id).await.unwrap_or(false),_=>false};
            if !allowed {return Json(RosterBreedResponse{success:false,child:None,error:Some("Dead or unavailable laboratory parent".into())});}
        }
        return Json(RosterBreedResponse{success:false,child:None,error:Some("Breeding is outside the laboratory persistence cut".into())});
    }
    let parent_a_exists = roster.iter().any(|r| r.entity_id == payload.parent_a_id);
    let parent_b_exists = roster.iter().any(|r| r.entity_id == payload.parent_b_id);

    if !parent_a_exists || !parent_b_exists {
        return Json(RosterBreedResponse {
            success: false,
            child: None,
            error: Some("One or both parents not in roster".to_string()),
        });
    }

    if !team_manager.can_add_to_roster(&payload.player_id).await {
        return Json(RosterBreedResponse {
            success: false,
            child: None,
            error: Some(format!("Roster full (max {} units)", MAX_ROSTER_SIZE)),
        });
    }

    let parent_a = Entity {
        id: None,
        shape: crate::models::ShapeType::Triangle,
        genes: crate::models::Genes {
            hp: 100.0,
            speed: 10.0,
            power: 20.0,
            energy: 30.0,
        },
        stability: 0.9,
        generation: 1,
        mutations: Vec::new(),
    };
    let parent_b = Entity {
        id: None,
        shape: crate::models::ShapeType::Square,
        genes: crate::models::Genes {
            hp: 120.0,
            speed: 12.0,
            power: 22.0,
            energy: 28.0,
        },
        stability: 0.85,
        generation: 2,
        mutations: Vec::new(),
    };

    let bonus = if payload.score > 50000.0 {
        0.20
    } else if payload.score > 10000.0 {
        0.12
    } else if payload.score > 2000.0 {
        0.05
    } else {
        0.0
    };

    let child = Entity::breed(&parent_a, &parent_b, bonus);

    let child_id = format!(
        "{}_{}",
        payload.player_id,
        chrono::Utc::now().timestamp_millis()
    );

    let next_slot = roster.len() as i32;
    if team_manager
        .add_to_roster(&payload.player_id, &child_id, next_slot)
        .await
    {
        Json(RosterBreedResponse {
            success: true,
            child: Some(child),
            error: None,
        })
    } else {
        Json(RosterBreedResponse {
            success: false,
            child: None,
            error: Some("Failed to add child to roster".to_string()),
        })
    }
}

fn bot_tier_to_num(tier: &BotTier) -> u8 {
    match tier {
        BotTier::Tier1 => 1,
        BotTier::Tier2 => 2,
        BotTier::Tier3 => 3,
        BotTier::Tier4 => 4,
    }
}


#[cfg(test)]
mod baseline_tests;

#[cfg(test)]
mod loadout_integration_tests {
    use super::*;
    fn app() -> AppState {
        std::env::set_var("MEOW_LOADOUT_EXPERIMENT","1");
        let (tx,_)=broadcast::channel(100);
        AppState{connections:Mutex::new(HashMap::new()),tx,matches:Mutex::new(HashMap::new()),bot_matches:Mutex::new(HashMap::new()),matchmaker:Mutex::new(Matchmaker{enrolling:Default::default(),queue:VecDeque::new(),orders:HashMap::new(),loadouts:HashMap::new(),saved_choices:HashMap::new()}),#[cfg(any(feature="portable-lab",feature="durable-matches"))]checkpoint:crate::match_checkpoint::CheckpointStore::memory_fixture(),pool:None}
    }
    fn join(app:&AppState,id:&str,loadout:Option<[SkillType;3]>,mode:&str) {
        app.process_matchmaking(Envelope{sender_id:id.into(),message:GameMessage::MatchmakingJoin{mode:mode.into(),tier:None,order:None,loadout}});
    }
    fn kit()->[SkillType;3] {[SkillType::FiloTorbellino,SkillType::PlacaPulso,SkillType::OrbeTeleport]}
    #[test] fn temporary_composition_accepts_repeated_shapes_without_moving_equipment(){
        let app=app();let skills=[SkillType::OrbeTeleport,SkillType::OrbeSingularidad,SkillType::FiloEstocada];join(&app,"a",Some(skills),"experiment");join(&app,"b",Some(kit()),"experiment");let games=app.matches.lock().unwrap();let s=&games.values().next().unwrap().state;assert_eq!(s.entities[0].shape,ShapeType::Circle);assert_eq!(s.entities[1].shape,ShapeType::Circle);assert_eq!(s.entities[2].shape,ShapeType::Triangle);assert_eq!(s.equipped_skills["a_unit1"],SkillType::OrbeTeleport);assert_eq!(s.equipped_skills["a_unit2"],SkillType::OrbeSingularidad);
    }
    #[test] fn normal_mode_rejects_loadout_and_old_protocol_still_parses(){
        let app=app();join(&app,"a",Some(kit()),"season");assert!(app.matchmaker.lock().unwrap().queue.is_empty());
        let msg:GameMessage=serde_json::from_str(r#"{"type":"matchmaking_join","payload":{"mode":"season"}}"#).unwrap();assert!(matches!(msg,GameMessage::MatchmakingJoin{loadout:None,..}));
    }
    #[test] fn modes_do_not_mix_and_cancel_drops_selection(){
        let app=app();join(&app,"old",None,"season");join(&app,"a",Some(kit()),"experiment");assert!(app.matches.lock().unwrap().is_empty());
        app.process_matchmaking(Envelope{sender_id:"a".into(),message:GameMessage::MatchmakingLeave});assert!(!app.matchmaker.lock().unwrap().loadouts.contains_key("a"));
        join(&app,"b",None,"season");let games=app.matches.lock().unwrap();assert_eq!(games.len(),1);assert!(games.values().next().unwrap().state.equipped_skills.is_empty());
    }
    #[test] fn occupied_and_outside_move_rejected_without_tick_or_cost(){
        let app=app();join(&app,"a",Some(kit()),"experiment");join(&app,"b",Some(kit()),"experiment");
        let sid=app.matches.lock().unwrap().keys().next().unwrap().clone();let sid=sid.as_str();
        for (from,to) in [((2,2),(3,2)),((0,2),(-1,2))] {
            {let mut games=app.matches.lock().unwrap();let e=&mut games.get_mut(sid).unwrap().state.entities[0];e.x=from.0;e.y=from.1;}
            let before=serde_json::to_value(&app.matches.lock().unwrap()[sid].state).unwrap();
            app.process_action(Envelope{sender_id:"a".into(),message:GameMessage::Action(crate::messages::Action{entity_id:"a_unit1".into(),action_type:ActionType::Move{x:to.0,y:to.1}})},sid);
            assert_eq!(before,serde_json::to_value(&app.matches.lock().unwrap()[sid].state).unwrap());
        }
    }
    #[test] fn failed_equipped_recast_has_no_tick_or_cost(){
        let app=app();join(&app,"a",Some(kit()),"experiment");join(&app,"b",Some(kit()),"experiment");let sid=app.matches.lock().unwrap().keys().next().unwrap().clone();let sid=sid.as_str();
        let action=Envelope{sender_id:"a".into(),message:GameMessage::Action(crate::messages::Action{entity_id:"a_unit1".into(),action_type:ActionType::SkillE{target_id:"a_unit1".into()}})};
        app.process_action(action.clone(),sid);let before=serde_json::to_value(&app.matches.lock().unwrap()[sid].state).unwrap();app.process_action(action,sid);assert_eq!(before,serde_json::to_value(&app.matches.lock().unwrap()[sid].state).unwrap());
    }
    #[test] fn failed_attack_reports_reason_and_keeps_full_state(){
        let app=app();let mut rx=app.tx.subscribe();join(&app,"a",Some(kit()),"experiment");join(&app,"b",Some(kit()),"experiment");while rx.try_recv().is_ok(){}
        let sid=app.matches.lock().unwrap().keys().next().unwrap().clone();let sid=sid.as_str();let before=serde_json::to_value(&app.matches.lock().unwrap()[sid].state).unwrap();
        app.process_action(Envelope{sender_id:"a".into(),message:GameMessage::Action(crate::messages::Action{entity_id:"a_unit1".into(),action_type:ActionType::Attack{target_id:"b_unit1".into()}})},sid);
        assert_eq!(before,serde_json::to_value(&app.matches.lock().unwrap()[sid].state).unwrap());let receipt=rx.try_recv().unwrap();assert_eq!(receipt.sender_id,"a");assert!(matches!(receipt.message,GameMessage::ActionRejected{code,..}if code=="OutOfRange"));assert!(rx.try_recv().is_err());
    }
    #[test] fn active_player_cannot_enter_queue_again(){let app=app();join(&app,"a",Some(kit()),"experiment");join(&app,"b",Some(kit()),"experiment");join(&app,"a",Some(kit()),"experiment");assert!(app.matchmaker.lock().unwrap().queue.is_empty());assert_eq!(app.matches.lock().unwrap().len(),1);}
    #[test] fn cancelled_player_cannot_form_a_ghost_pair(){let app=app();join(&app,"gone",Some(kit()),"experiment");app.process_matchmaking(Envelope{sender_id:"gone".into(),message:GameMessage::MatchmakingLeave});join(&app,"live",Some(kit()),"experiment");assert!(app.matches.lock().unwrap().is_empty());assert_eq!(app.matchmaker.lock().unwrap().queue.len(),1);join(&app,"back",Some(kit()),"experiment");assert_eq!(app.matches.lock().unwrap().len(),1);}
    #[test] fn authoritative_equipment_survives_and_excluded_action_has_zero_effect(){
        let app=app();join(&app,"a",Some(kit()),"experiment");join(&app,"b",Some(kit()),"experiment");let sid=app.matches.lock().unwrap().keys().next().unwrap().clone();let sid=sid.as_str();
        let before={let games=app.matches.lock().unwrap();let s=&games[sid].state;assert_eq!(s.equipped_skills.len(),6);serde_json::to_value(s).unwrap()};
        app.process_action(Envelope{sender_id:"a".into(),message:GameMessage::Action(crate::messages::Action{entity_id:"a_unit1".into(),action_type:ActionType::SkillQ{target_id:"b_unit1".into()}})},sid);
        assert_eq!(before,serde_json::to_value(&app.matches.lock().unwrap()[sid].state).unwrap());
        app.process_action(Envelope{sender_id:"a".into(),message:GameMessage::Action(crate::messages::Action{entity_id:"a_unit1".into(),action_type:ActionType::SkillE{target_id:"a_unit1".into()}})},sid);
        let games=app.matches.lock().unwrap();let s=&games[sid].state;assert_eq!(s.tick,1);assert_eq!(s.entities[0].ap,1);assert_eq!(s.equipped_skills.len(),6);assert_eq!(s.equipped_skills["a_unit1"],SkillType::FiloTorbellino);
    }
}

#[cfg(test)]mod trial_pit_tests{
 use super::*;
 pub(crate) fn fixture()->AppState{std::env::set_var("MEOW_LOADOUT_EXPERIMENT","1");let(tx,_)=broadcast::channel(100);let app=AppState{connections:Mutex::new(HashMap::new()),tx,matches:Mutex::new(HashMap::new()),bot_matches:Mutex::new(HashMap::new()),matchmaker:Mutex::new(Matchmaker{enrolling:Default::default(),queue:VecDeque::new(),orders:HashMap::new(),loadouts:HashMap::new(),saved_choices:HashMap::new()}),#[cfg(any(feature="portable-lab",feature="durable-matches"))]checkpoint:crate::match_checkpoint::CheckpointStore::memory_fixture(),pool:None};for player in["pit-a","pit-b"]{app.process_matchmaking(Envelope{sender_id:player.into(),message:GameMessage::MatchmakingJoin{mode:"experiment".into(),tier:None,order:None,loadout:Some([SkillType::FiloEstocada,SkillType::PlacaPulso,SkillType::OrbeSingularidad])}})}app}
 fn action(app:&AppState,kind:ActionType){let sid=app.matches.lock().unwrap().keys().next().unwrap().clone();let sid=sid.as_str();app.process_action(Envelope{sender_id:"pit-a".into(),message:GameMessage::Action(crate::messages::Action{entity_id:"pit-a_unit1".into(),action_type:kind})},sid)}
 #[test]fn walk_into_pit_dies_and_rotation_skips_it_without_ending_team(){let app=fixture();let sid=app.matches.lock().unwrap().keys().next().unwrap().clone();let sid=sid.as_str();{let mut m=app.matches.lock().unwrap();m.get_mut(sid).unwrap().state.trial_pits=vec![(1,2)];}action(&app,ActionType::Move{x:1,y:2});let m=app.matches.lock().unwrap();let s=&m[sid].state;assert_eq!(s.entities[0].hp,0);assert_eq!(s.entities[0].ap,0);assert_eq!(s.current_turn,"pit-a_unit2");assert_eq!(s.teams[0].entities[0].hp,0);}
 #[test]fn push_into_pit_kills_only_displaced_target(){let app=fixture();let sid=app.matches.lock().unwrap().keys().next().unwrap().clone();let sid=sid.as_str();{let mut m=app.matches.lock().unwrap();let s=&mut m.get_mut(sid).unwrap().state;s.entities[3].x=1;s.entities[3].y=2;s.trial_pits=vec![(0,2)];}action(&app,ActionType::SkillQ{target_id:"pit-b_unit1".into()});let m=app.matches.lock().unwrap();let s=&m[sid].state;assert_eq!((s.entities[3].x,s.entities[3].hp),(0,0));assert_eq!(s.entities[0].hp,100);assert_eq!(s.entities[0].ap,2);assert_eq!(s.teams[1].entities[0].hp,0);}
 #[test]fn hazard_last_enemy_ends_match_but_keeps_no_rewards(){let app=fixture();let sid=app.matches.lock().unwrap().keys().next().unwrap().clone();let sid=sid.as_str();let mut rx=app.tx.subscribe();{let mut m=app.matches.lock().unwrap();let s=&mut m.get_mut(sid).unwrap().state;s.entities[3].x=1;s.entities[3].y=2;s.entities[4].hp=0;s.entities[5].hp=0;s.trial_pits=vec![(0,2)];}action(&app,ActionType::SkillQ{target_id:"pit-b_unit1".into()});assert!(app.matches.lock().unwrap().is_empty());let mut found=false;while let Ok(received)=rx.try_recv(){if matches!(received.message,GameMessage::GameOver{score:0,..}){found=true}}assert!(found);}
 #[test]fn stationary_unit_and_disabled_map_do_not_receive_fabricated_damage(){let app=fixture();let sid=app.matches.lock().unwrap().keys().next().unwrap().clone();let sid=sid.as_str();let mut m=app.matches.lock().unwrap();let s=&mut m.get_mut(sid).unwrap().state;s.trial_pits=vec![(2,2)];let before=s.entities.iter().map(|e|(e.id.clone(),e.x,e.y)).collect::<Vec<_>>();apply_trial_pits(s,&before);assert_eq!(s.entities[0].hp,100);}
 #[test]fn rejected_move_does_not_trigger_pit_or_event(){let app=fixture();let sid=app.matches.lock().unwrap().keys().next().unwrap().clone();let sid=sid.as_str();let mut rx=app.tx.subscribe();{let mut m=app.matches.lock().unwrap();m.get_mut(sid).unwrap().state.trial_pits=vec![(2,2)];}action(&app,ActionType::Move{x:10,y:2});let m=app.matches.lock().unwrap();assert_eq!(m[sid].state.entities[0].hp,100);while let Ok(e)=rx.try_recv(){assert!(!matches!(e.message,GameMessage::TerrainConsequence{..}));}}
 #[test]fn terrain_event_precedes_snapshot_and_names_movement(){let app=fixture();let sid=app.matches.lock().unwrap().keys().next().unwrap().clone();let sid=sid.as_str();let mut rx=app.tx.subscribe();{let mut m=app.matches.lock().unwrap();m.get_mut(sid).unwrap().state.trial_pits=vec![(1,2)];}action(&app,ActionType::Move{x:1,y:2});assert!(matches!(rx.try_recv().unwrap().message,GameMessage::TerrainConsequence{cause,entity_id,..}if cause=="movement"&&entity_id=="pit-a_unit1"));assert!(matches!(rx.try_recv().unwrap().message,GameMessage::GameState(_)));}

 #[test]fn already_dead_arrival_is_not_reported_as_terrain_kill(){let app=fixture();let sid=app.matches.lock().unwrap().keys().next().unwrap().clone();let sid=sid.as_str();let mut m=app.matches.lock().unwrap();let s=&mut m.get_mut(sid).unwrap().state;let before=s.entities.iter().map(|e|(e.id.clone(),e.x,e.y)).collect::<Vec<_>>();s.entities[0].x=1;s.entities[0].hp=0;s.trial_pits=vec![(1,2)];assert!(apply_trial_pits(s,&before).is_empty());}
 #[test]fn pull_stops_at_first_pit_instead_of_crossing_it(){let app=fixture();let sid=app.matches.lock().unwrap().keys().next().unwrap().clone();let sid=sid.as_str();{let mut m=app.matches.lock().unwrap();let s=&mut m.get_mut(sid).unwrap().state;s.current_turn="pit-a_unit3".into();s.entities[2].x=3;s.entities[2].y=5;s.entities[3].x=6;s.entities[3].y=5;s.trial_pits=vec![(5,5)];}app.process_action(Envelope{sender_id:"pit-a".into(),message:GameMessage::Action(crate::messages::Action{entity_id:"pit-a_unit3".into(),action_type:ActionType::SkillQ{target_id:"pit-b_unit1".into()}})},sid);let m=app.matches.lock().unwrap();let s=&m[sid].state;assert_eq!((s.entities[3].x,s.entities[3].hp),(5,0));}

 #[test]fn teleport_does_not_cross_intermediate_pits(){let app=fixture();let sid=app.matches.lock().unwrap().keys().next().unwrap().clone();let sid=sid.as_str();{let mut m=app.matches.lock().unwrap();let s=&mut m.get_mut(sid).unwrap().state;s.current_turn="pit-a_unit3".into();s.equipped_skills.insert("pit-a_unit3".into(),SkillType::OrbeTeleport);s.entities[2].x=3;s.entities[2].y=5;s.entities[3].x=6;s.entities[3].y=5;s.trial_pits=vec![(5,5)];}app.process_action(Envelope{sender_id:"pit-a".into(),message:GameMessage::Action(crate::messages::Action{entity_id:"pit-a_unit3".into(),action_type:ActionType::SkillE{target_id:"pit-b_unit1".into()}})},sid);let m=app.matches.lock().unwrap();let s=&m[sid].state;assert_eq!((s.entities[2].x,s.entities[2].hp),(6,100));assert_eq!((s.entities[3].x,s.entities[3].hp),(3,100));}
 #[test]fn disabled_terrain_keeps_moved_unit_alive(){let app=fixture();let sid=app.matches.lock().unwrap().keys().next().unwrap().clone();let sid=sid.as_str();{let mut m=app.matches.lock().unwrap();m.get_mut(sid).unwrap().state.trial_pits.clear();}action(&app,ActionType::Move{x:1,y:2});let m=app.matches.lock().unwrap();assert_eq!(m[sid].state.entities[0].hp,100);}

 #[test]fn simultaneous_pulse_elimination_finishes_as_draw_with_final_snapshot(){let app=fixture();let sid=app.matches.lock().unwrap().keys().next().unwrap().clone();let sid=sid.as_str();let mut rx=app.tx.subscribe();{let mut m=app.matches.lock().unwrap();let s=&mut m.get_mut(sid).unwrap().state;for e in &mut s.entities{e.hp=0;}s.current_turn="pit-a_unit2".into();s.entities[1].x=5;s.entities[1].y=5;s.entities[1].hp=20;s.entities[3].x=6;s.entities[3].y=5;s.entities[3].hp=20;}app.process_action(Envelope{sender_id:"pit-a".into(),message:GameMessage::Action(crate::messages::Action{entity_id:"pit-a_unit2".into(),action_type:ActionType::SkillE{target_id:"pit-b_unit1".into()}})},sid);assert!(app.matches.lock().unwrap().is_empty());let final_state=rx.try_recv().unwrap();assert!(matches!(final_state.message,GameMessage::GameState(s)if s.entities.iter().all(|e|e.hp<=0&&e.ap==0)));assert!(matches!(rx.try_recv().unwrap().message,GameMessage::MatchDraw{score:0}));}

 #[test]fn wall_blocks_walk_without_any_cost(){let app=fixture();let sid=app.matches.lock().unwrap().keys().next().unwrap().clone();let sid=sid.as_str();{let mut m=app.matches.lock().unwrap();m.get_mut(sid).unwrap().state.trial_walls=vec![trial_terrain::TrialWall{x:1,y:2,hp:30}];}action(&app,ActionType::Move{x:1,y:2});let m=app.matches.lock().unwrap();let s=&m[sid].state;assert_eq!((s.tick,s.entities[0].x,s.entities[0].ap),(0,2,4));}
 #[test]fn attacking_wall_twice_makes_passable_debris(){let app=fixture();let sid=app.matches.lock().unwrap().keys().next().unwrap().clone();let sid=sid.as_str();{let mut m=app.matches.lock().unwrap();m.get_mut(sid).unwrap().state.trial_walls=vec![trial_terrain::TrialWall{x:1,y:2,hp:30}];}action(&app,ActionType::AttackTerrain{x:1,y:2});{let m=app.matches.lock().unwrap();let s=&m[sid].state;assert_eq!(s.trial_walls[0].hp,10);assert_eq!(s.entities[0].ap,2);}action(&app,ActionType::AttackTerrain{x:1,y:2});let m=app.matches.lock().unwrap();let s=&m[sid].state;assert!(!trial_terrain::blocked(s,1,2));assert_eq!(s.trial_debris,vec![(1,2)]);assert_eq!(s.entities[0].ap,0);}
 #[test]fn push_collision_destroys_wall_and_adds_half_applied_damage(){let app=fixture();let sid=app.matches.lock().unwrap().keys().next().unwrap().clone();let sid=sid.as_str();{let mut m=app.matches.lock().unwrap();let s=&mut m.get_mut(sid).unwrap().state;s.entities[3].x=1;s.entities[3].y=2;s.trial_walls=vec![trial_terrain::TrialWall{x:0,y:2,hp:30}];}action(&app,ActionType::SkillQ{target_id:"pit-b_unit1".into()});let m=app.matches.lock().unwrap();let s=&m[sid].state;assert_eq!((s.entities[3].x,s.entities[3].hp),(1,47));assert_eq!(s.trial_walls[0].hp,0);assert_eq!(s.trial_debris,vec![(0,2)]);}
 #[test]fn rubble_reduces_direct_damage_but_not_pit_death(){let app=fixture();let sid=app.matches.lock().unwrap().keys().next().unwrap().clone();let sid=sid.as_str();{let mut m=app.matches.lock().unwrap();let s=&mut m.get_mut(sid).unwrap().state;s.entities[3].x=1;s.entities[3].y=2;s.trial_debris=vec![(1,2)];}action(&app,ActionType::Attack{target_id:"pit-b_unit1".into()});let m=app.matches.lock().unwrap();assert_eq!(m[sid].state.entities[3].hp,86);}

 #[test]fn terrain_attack_out_of_range_is_atomic(){let app=fixture();let sid=app.matches.lock().unwrap().keys().next().unwrap().clone();let sid=sid.as_str();let before=serde_json::to_value(&app.matches.lock().unwrap()[sid].state).unwrap();action(&app,ActionType::AttackTerrain{x:10,y:9});assert_eq!(before,serde_json::to_value(&app.matches.lock().unwrap()[sid].state).unwrap());}
 #[test]fn cover_does_not_save_unit_entering_pit(){let app=fixture();let sid=app.matches.lock().unwrap().keys().next().unwrap().clone();let sid=sid.as_str();{let mut m=app.matches.lock().unwrap();let s=&mut m.get_mut(sid).unwrap().state;s.trial_debris=vec![(2,2)];s.trial_pits=vec![(1,2)];}action(&app,ActionType::Move{x:1,y:2});assert_eq!(app.matches.lock().unwrap()[sid].state.entities[0].hp,0);}

 #[test]fn rubble_is_walkable_for_one_ap(){let app=fixture();let sid=app.matches.lock().unwrap().keys().next().unwrap().clone();let sid=sid.as_str();{let mut m=app.matches.lock().unwrap();let s=&mut m.get_mut(sid).unwrap().state;s.trial_debris=vec![(1,2)];s.trial_walls=vec![trial_terrain::TrialWall{x:1,y:2,hp:0}];}action(&app,ActionType::Move{x:1,y:2});let m=app.matches.lock().unwrap();let e=&m[sid].state.entities[0];assert_eq!((e.x,e.ap,e.hp),(1,3,100));}
 #[test]fn pull_is_blocked_by_wall_without_destroying_or_extra_damage(){let app=fixture();let sid=app.matches.lock().unwrap().keys().next().unwrap().clone();let sid=sid.as_str();{let mut m=app.matches.lock().unwrap();let s=&mut m.get_mut(sid).unwrap().state;s.current_turn="pit-a_unit3".into();s.entities[2].x=3;s.entities[2].y=5;s.entities[3].x=6;s.entities[3].y=5;s.trial_walls=vec![trial_terrain::TrialWall{x:5,y:5,hp:30}];}app.process_action(Envelope{sender_id:"pit-a".into(),message:GameMessage::Action(crate::messages::Action{entity_id:"pit-a_unit3".into(),action_type:ActionType::SkillQ{target_id:"pit-b_unit1".into()}})},sid);let m=app.matches.lock().unwrap();let s=&m[sid].state;assert_eq!((s.entities[3].x,s.entities[3].hp,s.trial_walls[0].hp),(6,60,30));}

 #[test]fn changed_wall_receipt_names_cause_before_state(){let app=fixture();let sid=app.matches.lock().unwrap().keys().next().unwrap().clone();let sid=sid.as_str();let mut rx=app.tx.subscribe();{let mut m=app.matches.lock().unwrap();m.get_mut(sid).unwrap().state.trial_walls=vec![trial_terrain::TrialWall{x:1,y:2,hp:30}];}action(&app,ActionType::AttackTerrain{x:1,y:2});assert!(matches!(rx.try_recv().unwrap().message,GameMessage::WallConsequence{x:1,y:2,hp:10,cause}if cause=="attack"));assert!(matches!(rx.try_recv().unwrap().message,GameMessage::GameState(_)));}

 #[test]fn lethal_overkill_clamps_health_and_clears_casualty_ap(){let app=fixture();let sid=app.matches.lock().unwrap().keys().next().unwrap().clone();let sid=sid.as_str();{let mut m=app.matches.lock().unwrap();let s=&mut m.get_mut(sid).unwrap().state;s.entities[3].x=1;s.entities[3].y=2;s.entities[3].hp=1;s.entities[3].ap=4;}action(&app,ActionType::Attack{target_id:"pit-b_unit1".into()});let m=app.matches.lock().unwrap();let s=&m[sid].state;assert_eq!((s.entities[3].hp,s.entities[3].ap),(0,0));assert_eq!((s.teams[1].entities[0].hp,s.teams[1].entities[0].ap),(0,0));}

 #[test]fn practice_uses_equipment_without_taking_waiting_player(){let app=fixture();let sid=app.matches.lock().unwrap().keys().next().unwrap().clone();let sid=sid.as_str();app.matches.lock().unwrap().clear();app.process_matchmaking(Envelope{sender_id:"waiting".into(),message:GameMessage::MatchmakingJoin{mode:"experiment".into(),tier:None,order:None,loadout:Some([SkillType::FiloEstocada,SkillType::PlacaPulso,SkillType::OrbeTeleport])}});app.start_practice("solo",[SkillType::FiloTorbellino,SkillType::PlacaPulso,SkillType::OrbeTeleport],None);let m=app.matches.lock().unwrap();assert_eq!(m.len(),1);let g=m.values().next().unwrap();assert!(g.practice_player.is_some());assert_eq!(g.state.equipped_skills["solo_unit3"],SkillType::OrbeTeleport);assert_eq!(g.state.entities.len(),6);assert_eq!(app.matchmaker.lock().unwrap().queue,VecDeque::from(["waiting".to_string()]));}
 #[test]fn practice_bot_acts_through_same_authoritative_contract(){let app=fixture();let sid=app.matches.lock().unwrap().keys().next().unwrap().clone();let sid=sid.as_str();app.matches.lock().unwrap().clear();app.start_practice("solo",[SkillType::FiloEstocada,SkillType::PlacaFortaleza,SkillType::OrbeSingularidad],None);let(sid,bot,entity,action_type,before)={let mut m=app.matches.lock().unwrap();let(sid,g)=m.iter_mut().next().unwrap();let bot=g.practice_player.clone().unwrap();g.state.current_turn=g.state.teams[1].entities[0].id.clone();let(entity,action)=trial_practice::choose(&g.state,&bot).unwrap();(sid.clone(),bot,entity,action,g.state.tick)};app.process_action(Envelope{sender_id:bot,message:GameMessage::Action(crate::messages::Action{entity_id:entity,action_type})},&sid);assert_eq!(app.matches.lock().unwrap()[&sid].state.tick,before+1);}

 #[test]fn practice_choice_avoids_pit_wall_and_ally_as_enemy(){let app=fixture();let sid=app.matches.lock().unwrap().keys().next().unwrap().clone();let sid=sid.as_str();app.matches.lock().unwrap().clear();app.start_practice("solo",[SkillType::FiloEstocada,SkillType::PlacaFortaleza,SkillType::OrbeSingularidad],None);let mut m=app.matches.lock().unwrap();let g=m.values_mut().next().unwrap();let bot=g.practice_player.clone().unwrap();g.state.current_turn=g.state.entities[3].id.clone();g.state.entities[3].x=5;g.state.entities[3].y=5;g.state.entities[0].x=7;g.state.entities[0].y=5;g.state.trial_pits=vec![(6,5)];g.state.trial_walls=vec![trial_terrain::TrialWall{x:5,y:4,hp:30}];let(_,a)=trial_practice::choose(&g.state,&bot).unwrap();assert!(matches!(a,ActionType::Move{x:5,y:6}));}
 #[test]fn practice_missing_turn_owner_does_not_act(){let app=fixture();let sid=app.matches.lock().unwrap().keys().next().unwrap().clone();let sid=sid.as_str();app.matches.lock().unwrap().clear();app.start_practice("solo",[SkillType::FiloEstocada,SkillType::PlacaFortaleza,SkillType::OrbeSingularidad],None);let m=app.matches.lock().unwrap();let g=m.values().next().unwrap();assert!(trial_practice::choose(&g.state,g.practice_player.as_ref().unwrap()).is_none());}

}

#[cfg(test)]mod trial_order_tests{
 use super::*;
 #[test]fn all_six_orders_preserve_ids_equipment_and_assign_slots(){
  for order in [[0,1,2],[0,2,1],[1,0,2],[1,2,0],[2,0,1],[2,1,0]]{
   assert!(valid_trial_order(Some(order)));let(mut team,mut entities)=create_player_team("p",2,2);let original=entities.clone();
   apply_trial_order(&mut team,&mut entities,order);
   assert_eq!(team.active_entity_id,original[order[0]as usize].id);
   for i in 0..3{assert_eq!(team.entities[i].id,original[order[i]as usize].id);assert_eq!(team.entities[i].shape,original[order[i]as usize].shape);assert_eq!((entities[i].x,entities[i].y),(original[i].x,original[i].y));}
   let mut state=GameState{skill_log:Default::default(),rules_version:Default::default(),combat_genes:Default::default(),tick:0,current_turn:team.active_entity_id.clone(),current_team_id:team.id.clone(),teams:vec![team],entities,equipped_skills:HashMap::new(),trial_pits:vec![],trial_walls:vec![],trial_debris:vec![]};
   for i in 0..3{assert_eq!(state.current_turn,original[order[i]as usize].id);state.end_current_entity_turn();}
  }
 }
 #[test]fn invalid_permutations_rejected_and_legacy_default_allowed(){assert!(valid_trial_order(None));for o in[[0,0,1],[0,1,3],[255,1,2]]{assert!(!valid_trial_order(Some(o)));}}
 #[test]fn invalid_order_cannot_enter_queue_or_start_practice(){
  let(tx,_)=broadcast::channel(32);let app=AppState{connections:Mutex::new(HashMap::new()),tx,matches:Mutex::new(HashMap::new()),bot_matches:Mutex::new(HashMap::new()),matchmaker:Mutex::new(Matchmaker{enrolling:Default::default(),queue:VecDeque::new(),orders:HashMap::new(),loadouts:HashMap::new(),saved_choices:HashMap::new()}),#[cfg(any(feature="portable-lab",feature="durable-matches"))]checkpoint:crate::match_checkpoint::CheckpointStore::memory_fixture(),pool:None};
  let skills=[SkillType::FiloEstocada,SkillType::PlacaFortaleza,SkillType::OrbeSingularidad];
  app.start_practice("bad",skills,Some([0,0,2]));
  app.process_matchmaking(Envelope{sender_id:"bad".into(),message:GameMessage::MatchmakingJoin{mode:"experiment".into(),tier:None,loadout:Some(skills),order:Some([2,2,0])}});
  assert!(app.matches.lock().unwrap().is_empty());assert!(app.matchmaker.lock().unwrap().queue.is_empty());
 }
 #[test]fn practice_reorder_keeps_skill_on_individual_and_opponent_unchanged(){
  let(tx,_)=broadcast::channel(32);let app=AppState{connections:Mutex::new(HashMap::new()),tx,matches:Mutex::new(HashMap::new()),bot_matches:Mutex::new(HashMap::new()),matchmaker:Mutex::new(Matchmaker{enrolling:Default::default(),queue:VecDeque::new(),orders:HashMap::new(),loadouts:HashMap::new(),saved_choices:HashMap::new()}),#[cfg(any(feature="portable-lab",feature="durable-matches"))]checkpoint:crate::match_checkpoint::CheckpointStore::memory_fixture(),pool:None};
  app.start_practice("order-test",[SkillType::FiloTorbellino,SkillType::PlacaPulso,SkillType::OrbeTeleport],Some([2,0,1]));
  let games=app.matches.lock().unwrap();let state=&games.values().next().unwrap().state;
  assert_eq!(state.current_turn,"order-test_unit3");assert_eq!(state.teams[0].entities[1].id,"order-test_unit1");
  assert_eq!(state.equipped_skills["order-test_unit3"],SkillType::OrbeTeleport);assert_eq!(state.equipped_skills["order-test_unit1"],SkillType::FiloTorbellino);
  assert_eq!(state.teams[1].entities[0].shape,ShapeType::Triangle);
 }
}

#[cfg(test)]
mod cooperation_tests;

#[cfg(test)]
mod shared_socket_tests {
 use super::*;
 use tokio_tungstenite::{connect_async,tungstenite::Message as WsMessage};
 #[tokio::test]
 async fn closing_sibling_preserves_queue_but_last_socket_removes_it(){
  let(tx,_)=broadcast::channel(100);
  let app=Arc::new(AppState{connections:Mutex::new(HashMap::new()),tx,matches:Mutex::new(HashMap::new()),bot_matches:Mutex::new(HashMap::new()),matchmaker:Mutex::new(Matchmaker{enrolling:Default::default(),queue:VecDeque::new(),orders:HashMap::new(),loadouts:HashMap::new(),saved_choices:HashMap::new()}),#[cfg(any(feature="portable-lab",feature="durable-matches"))]checkpoint:crate::match_checkpoint::CheckpointStore::memory_fixture(),pool:None});
  let listener=tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();let addr=listener.local_addr().unwrap();
  let router=Router::new().route("/ws",get(ws_handler)).with_state(app.clone());
  let server=tokio::spawn(async move{axum::serve(listener,router).await.unwrap()});
  let url=format!("ws://{addr}/ws");let(mut first,_)=connect_async(&url).await.unwrap();let(mut second,_)=connect_async(&url).await.unwrap();
  let message=serde_json::to_string(&Envelope{sender_id:"same".into(),message:GameMessage::MatchmakingJoin{mode:"season".into(),tier:None,order:None,loadout:None}}).unwrap();
  first.send(WsMessage::Text(message.clone())).await.unwrap();second.send(WsMessage::Text(message)).await.unwrap();
  for _ in 0..100{if app.connections.lock().unwrap().get("same")==Some(&2){break}tokio::time::sleep(std::time::Duration::from_millis(5)).await;}
  assert_eq!(app.connections.lock().unwrap().get("same"),Some(&2));
  first.close(None).await.unwrap();
  for _ in 0..100{if app.connections.lock().unwrap().get("same")==Some(&1){break}tokio::time::sleep(std::time::Duration::from_millis(5)).await;}
  assert_eq!(app.connections.lock().unwrap().get("same"),Some(&1));assert!(app.matchmaker.lock().unwrap().queue.iter().any(|p|p=="same"));
  second.close(None).await.unwrap();
  for _ in 0..100{if app.connections.lock().unwrap().get("same").is_none(){break}tokio::time::sleep(std::time::Duration::from_millis(5)).await;}
  assert!(app.connections.lock().unwrap().is_empty());assert!(app.matchmaker.lock().unwrap().queue.is_empty());server.abort();
 }
}

#[cfg(feature="portable-extraction")]
#[tokio::main]
async fn main(){if let Err(error)=portable_extraction::run().await{eprintln!("Meow no pudo iniciar: {error}");std::process::exit(1);}}

async fn portable_closed(){#[cfg(feature="portable-lab")]portable_lab::wait_closed().await;#[cfg(not(feature="portable-lab"))]std::future::pending::<()>().await;}

#[allow(dead_code)]
mod disconnect_policy;

#[cfg(test)]
mod club_integration_tests;

#[cfg(test)]mod own_guard_regressions;

#[cfg(test)]mod lifecycle_model;

#[cfg(all(test, feature = "local-hosted"))]mod lifecycle_fault_tests;

#[cfg(all(feature="local-hosted",any(feature="portable-lab",feature="portable-extraction")))]
compile_error!("local-hosted and portable-lab are separate executable modes");
#[cfg(any(test,feature="local-hosted"))]mod experimental_match_lease;

#[cfg(any(test,feature="local-hosted"))]mod experimental_hosted_service;

/// LOCAL SCRATCH ONLY (env MEOW_LAB_HOTSEAT=1 plus MEOW_LAB): the connected tester may act for the rival team of a match they are in.
/// Never enabled by default; the hosted guard that refuses another participant account is untouched.
fn hotseat_owner(state:&AppState,match_id:&str,sender:&str,entity:&str)->Option<String>{
 let m=state.matches.lock().unwrap();let g=m.get(match_id)?;
 if !g.players.iter().any(|p|p==sender){return None}
 g.state.teams.iter().find(|t|t.entities.iter().any(|e|e.id==entity)).map(|t|t.player_id.clone())
}
