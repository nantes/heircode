#[cfg(test)]
mod tests {
    use crate::messages::{
        Action, ActionType, EntityState, Envelope, GameMessage, GameState, ShapeType,
    };
    use crate::skills::Team;
    use crate::{AppState, Match};
    use std::sync::Mutex;
    use tokio::sync::broadcast;

    #[tokio::test]
    async fn test_matchmaking_flow() {
        let (tx, mut rx) = broadcast::channel(100);
        let state = AppState {
            connections: Mutex::new(std::collections::HashMap::new()),
            tx: tx.clone(),
            matches: Mutex::new(std::collections::HashMap::new()),
            bot_matches: Mutex::new(std::collections::HashMap::new()),
            matchmaker: Mutex::new(crate::Matchmaker {enrolling:Default::default(),
                saved_choices: std::collections::HashMap::new(),orders: std::collections::HashMap::new(),loadouts: std::collections::HashMap::new(), queue: std::collections::VecDeque::new(),
            }),
            #[cfg(any(feature="portable-lab",feature="durable-matches"))]checkpoint:crate::match_checkpoint::CheckpointStore::memory_fixture(),pool:None,
        };

        // Player 1 joins
        let env1 = Envelope {
            sender_id: "p1".to_string(),
            message: GameMessage::MatchmakingJoin {
                mode: "season".to_string(),
                loadout: None, tier: None, order: None,
            },
        };
        state.process_matchmaking(env1);

        // Queue should have 1 player
        {
            let mm = state.matchmaker.lock().unwrap();
            assert_eq!(mm.queue.len(), 1);
        }

        // Player 2 joins
        let env2 = Envelope {
            sender_id: "p2".to_string(),
            message: GameMessage::MatchmakingJoin {
                mode: "season".to_string(),
                loadout: None, tier: None, order: None,
            },
        };
        state.process_matchmaking(env2);

        // Queue should be empty, match should be created
        {
            let mm = state.matchmaker.lock().unwrap();
            assert_eq!(mm.queue.len(), 0);
            let matches = state.matches.lock().unwrap();
            assert_eq!(matches.len(), 1);
        }

        // Check broadcast messages
        let msg1 = rx.try_recv().unwrap();
        if let GameMessage::MatchFound {
            session_id,
            opponent_name,
        } = msg1.message
        {
            assert_eq!(opponent_name, "p2");
            assert!(state.matches.lock().unwrap().contains_key(&session_id));
            assert_eq!(state.matches.lock().unwrap()[&session_id].players,vec!["p1".to_string(),"p2".to_string()]);
        } else {
            panic!("Expected MatchFound message");
        }

        let msg2 = rx.try_recv().unwrap();
        if let GameMessage::MatchFound {
            session_id: _,
            opponent_name,
        } = msg2.message
        {
            assert_eq!(opponent_name, "p1");
        } else {
            panic!("Expected MatchFound message");
        }
    }

    #[tokio::test]
    async fn test_authoritative_move() {
        let (tx, mut _rx) = broadcast::channel(100);
        let initial_state = GameState {
            skill_log:Default::default(),rules_version:Default::default(),combat_genes:Default::default(),tick: 0,
            entities: vec![
                EntityState {
                    id: "p1_unit".to_string(),
                    x: 2,
                    y: 2,
                    hp: 100,
                    ap: 4,
                    shape: ShapeType::Triangle,
                    buffs: Vec::new(),
                    skill_cooldowns: std::collections::HashMap::new(),
                },
                EntityState {
                    id: "p2_unit".to_string(),
                    x: 9,
                    y: 7,
                    hp: 150,
                    ap: 4,
                    shape: ShapeType::Square,
                    buffs: Vec::new(),
                    skill_cooldowns: std::collections::HashMap::new(),
                },
            ],
            current_turn: "p1_unit".to_string(),
            teams: vec![
                Team {
                    id: "team1".to_string(),
                    player_id: "p1".to_string(),
                    entities: vec![EntityState {
                        id: "p1_unit".to_string(),
                        x: 2,
                        y: 2,
                        hp: 100,
                        ap: 4,
                        shape: ShapeType::Triangle,
                        buffs: Vec::new(),
                        skill_cooldowns: std::collections::HashMap::new(),
                    }],
                    active_entity_id: "p1_unit".to_string(),
                },
                Team {
                    id: "team2".to_string(),
                    player_id: "p2".to_string(),
                    entities: vec![EntityState {
                        id: "p2_unit".to_string(),
                        x: 9,
                        y: 7,
                        hp: 150,
                        ap: 4,
                        shape: ShapeType::Square,
                        buffs: Vec::new(),
                        skill_cooldowns: std::collections::HashMap::new(),
                    }],
                    active_entity_id: "p2_unit".to_string(),
                },
            ],
            current_team_id: "team1".to_string(), trial_walls:Vec::new(),trial_debris:Vec::new(),trial_pits:Vec::new(),equipped_skills: Default::default(),
        };

        let mut matches = std::collections::HashMap::new();
        let session_id = "test_match".to_string();
        matches.insert(
            session_id.clone(),
            Match {
                practice_player:None,
                state: initial_state,
                players: vec!["p1".to_string(), "p2".to_string()],
            },
        );

        let state = AppState {
            connections: Mutex::new(std::collections::HashMap::new()),
            tx: tx.clone(),
            matches: Mutex::new(matches),
            bot_matches: Mutex::new(std::collections::HashMap::new()),
            matchmaker: Mutex::new(crate::Matchmaker {enrolling:Default::default(),
                saved_choices: std::collections::HashMap::new(),orders: std::collections::HashMap::new(),loadouts: std::collections::HashMap::new(), queue: std::collections::VecDeque::new(),
            }),
            #[cfg(any(feature="portable-lab",feature="durable-matches"))]checkpoint:crate::match_checkpoint::CheckpointStore::memory_fixture(),pool:None,
        };

        // Send move action for p1_unit (it is its turn)
        let action = GameMessage::Action(Action {
            entity_id: "p1_unit".to_string(),
            action_type: ActionType::Move { x: 3, y: 2 },
        });
        let env = Envelope {
            sender_id: "p1".to_string(),
            message: action,
        };

        state.process_action(env, &session_id);

        let match_guard = state.matches.lock().unwrap();
        let m = match_guard.get(&session_id).unwrap();
        assert_eq!(m.state.entities[0].x, 3);
        assert_eq!(m.state.entities[0].y, 2);
        assert_eq!(m.state.entities[0].ap, 3);
        assert_eq!(m.state.tick, 1);
    }

    #[tokio::test]
    async fn test_not_your_turn_action() {
        let (tx, mut _rx) = broadcast::channel(100);
        let initial_state = GameState {
            skill_log:Default::default(),rules_version:Default::default(),combat_genes:Default::default(),tick: 0,
            entities: vec![
                EntityState {
                    id: "p1_unit".to_string(),
                    x: 2,
                    y: 2,
                    hp: 100,
                    ap: 4,
                    shape: ShapeType::Triangle,
                    buffs: Vec::new(),
                    skill_cooldowns: std::collections::HashMap::new(),
                },
                EntityState {
                    id: "p2_unit".to_string(),
                    x: 9,
                    y: 7,
                    hp: 150,
                    ap: 4,
                    shape: ShapeType::Square,
                    buffs: Vec::new(),
                    skill_cooldowns: std::collections::HashMap::new(),
                },
            ],
            current_turn: "p1_unit".to_string(),
            teams: vec![
                Team {
                    id: "team1".to_string(),
                    player_id: "p1".to_string(),
                    entities: vec![EntityState {
                        id: "p1_unit".to_string(),
                        x: 2,
                        y: 2,
                        hp: 100,
                        ap: 4,
                        shape: ShapeType::Triangle,
                        buffs: Vec::new(),
                        skill_cooldowns: std::collections::HashMap::new(),
                    }],
                    active_entity_id: "p1_unit".to_string(),
                },
                Team {
                    id: "team2".to_string(),
                    player_id: "p2".to_string(),
                    entities: vec![EntityState {
                        id: "p2_unit".to_string(),
                        x: 9,
                        y: 7,
                        hp: 150,
                        ap: 4,
                        shape: ShapeType::Square,
                        buffs: Vec::new(),
                        skill_cooldowns: std::collections::HashMap::new(),
                    }],
                    active_entity_id: "p2_unit".to_string(),
                },
            ],
            current_team_id: "team1".to_string(), trial_walls:Vec::new(),trial_debris:Vec::new(),trial_pits:Vec::new(),equipped_skills: Default::default(),
        };

        let mut matches = std::collections::HashMap::new();
        let session_id = "test_match".to_string();
        matches.insert(
            session_id.clone(),
            Match {
                practice_player:None,
                state: initial_state,
                players: vec!["p1".to_string(), "p2".to_string()],
            },
        );

        let state = AppState {
            connections: Mutex::new(std::collections::HashMap::new()),
            tx: tx.clone(),
            matches: Mutex::new(matches),
            bot_matches: Mutex::new(std::collections::HashMap::new()),
            matchmaker: Mutex::new(crate::Matchmaker {enrolling:Default::default(),
                saved_choices: std::collections::HashMap::new(),orders: std::collections::HashMap::new(),loadouts: std::collections::HashMap::new(), queue: std::collections::VecDeque::new(),
            }),
            #[cfg(any(feature="portable-lab",feature="durable-matches"))]checkpoint:crate::match_checkpoint::CheckpointStore::memory_fixture(),pool:None,
        };

        // p2 tries to move when it is p1_unit's turn
        let action = GameMessage::Action(Action {
            entity_id: "p2_unit".to_string(),
            action_type: ActionType::Move { x: 8, y: 8 },
        });
        let env = Envelope {
            sender_id: "p2".to_string(),
            message: action,
        };

        state.process_action(env, &session_id);

        let match_guard = state.matches.lock().unwrap();
        let m = match_guard.get(&session_id).unwrap();
        assert_eq!(m.state.entities[1].x, 9); // No cambió
        assert_eq!(m.state.tick, 0); // No avanzó
    }

    #[tokio::test]
    async fn test_game_over_logic() {
        let (tx, mut rx) = broadcast::channel(100);
        let initial_state = GameState {
            skill_log:Default::default(),rules_version:Default::default(),combat_genes:Default::default(),tick: 10,
            entities: vec![
                EntityState {
                    id: "p1_unit".to_string(),
                    x: 2,
                    y: 2,
                    hp: 20,
                    ap: 4,
                    shape: ShapeType::Triangle,
                    buffs: Vec::new(),
                    skill_cooldowns: std::collections::HashMap::new(),
                },
                EntityState {
                    id: "p2_unit".to_string(),
                    x: 3,
                    y: 2,
                    hp: 150,
                    ap: 4,
                    shape: ShapeType::Square,
                    buffs: Vec::new(),
                    skill_cooldowns: std::collections::HashMap::new(),
                },
            ],
            current_turn: "p2_unit".to_string(),
            teams: vec![
                Team {
                    id: "team1".to_string(),
                    player_id: "p1".to_string(),
                    entities: vec![EntityState {
                        id: "p1_unit".to_string(),
                        x: 2,
                        y: 2,
                        hp: 20,
                        ap: 4,
                        shape: ShapeType::Triangle,
                        buffs: Vec::new(),
                        skill_cooldowns: std::collections::HashMap::new(),
                    }],
                    active_entity_id: "p1_unit".to_string(),
                },
                Team {
                    id: "team2".to_string(),
                    player_id: "p2".to_string(),
                    entities: vec![EntityState {
                        id: "p2_unit".to_string(),
                        x: 3,
                        y: 2,
                        hp: 150,
                        ap: 4,
                        shape: ShapeType::Square,
                        buffs: Vec::new(),
                        skill_cooldowns: std::collections::HashMap::new(),
                    }],
                    active_entity_id: "p2_unit".to_string(),
                },
            ],
            current_team_id: "team2".to_string(), trial_walls:Vec::new(),trial_debris:Vec::new(),trial_pits:Vec::new(),equipped_skills: Default::default(),
        };

        let mut matches = std::collections::HashMap::new();
        let session_id = "test_match_go".to_string();
        matches.insert(
            session_id.clone(),
            Match {
                practice_player:None,
                state: initial_state,
                players: vec!["p1".to_string(), "p2".to_string()],
            },
        );

        let state = AppState {
            connections: Mutex::new(std::collections::HashMap::new()),
            tx: tx.clone(),
            matches: Mutex::new(matches),
            bot_matches: Mutex::new(std::collections::HashMap::new()),
            matchmaker: Mutex::new(crate::Matchmaker {enrolling:Default::default(),
                saved_choices: std::collections::HashMap::new(),orders: std::collections::HashMap::new(),loadouts: std::collections::HashMap::new(), queue: std::collections::VecDeque::new(),
            }),
            #[cfg(any(feature="portable-lab",feature="durable-matches"))]checkpoint:crate::match_checkpoint::CheckpointStore::memory_fixture(),pool:None,
        };

        // p2_unit attacks p1_unit
        let action = GameMessage::Action(Action {
            entity_id: "p2_unit".to_string(),
            action_type: ActionType::Attack {
                target_id: "p1_unit".to_string(),
            },
        });
        let env = Envelope {
            sender_id: "p2".to_string(),
            message: action,
        };

        state.process_action(env, &session_id);

        // Check if GameOver message was broadcasted
        let mut found_game_over = false;
        while let Ok(msg) = rx.try_recv() {
            if let GameMessage::GameOver { winner_id, score, .. } = msg.message {
                assert_eq!(winner_id, "p2");
                assert!(score > 0);
                found_game_over = true;
                break;
            }
        }
        assert!(found_game_over, "GameOver message not found in broadcast");

        // Verify match was removed from state
        let matches_guard = state.matches.lock().unwrap();
        assert!(!matches_guard.contains_key(&session_id));
    }
}

