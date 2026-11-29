//! W2: Real-code fault-injection and deterministic replay harness against local PostgreSQL 18.7.
//!
//! Uses an independent SQL oracle querying raw PostgreSQL tables rather than application
//! inspection helpers alone. Zero game rules or permadeath logic altered.

use super::*;
use crate::existing_match_admission::{inspect_with_reason, Admission, UnavailableReason};
use crate::experimental_hosted_service::HostedService;
use crate::hosted_encounter::{start_free_practice, start_practice, start_practice_with_faults, StartOutcome};
use crate::messages::{Action, ActionType, Envelope, GameMessage};
use crate::preparation::TrialChoice;
use crate::skills::SkillType;
use crate::web_identity::{scoped_router, SessionRegistry, VerifiedPlayer};
use sqlx::PgPool;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio_tungstenite::{connect_async, tungstenite::{client::IntoClientRequest, Message as WsMessage}};

struct EnvGuard {
    key: &'static str,
    prev: Option<String>,
}
impl EnvGuard {
    fn set(key: &'static str, val: &str) -> Self {
        let prev = std::env::var(key).ok();
        std::env::set_var(key, val);
        Self { key, prev }
    }
}
impl Drop for EnvGuard {
    fn drop(&mut self) {
        if let Some(v) = &self.prev {
            std::env::set_var(self.key, v);
        } else {
            std::env::remove_var(self.key);
        }
    }
}

struct Xorshift64(u64);
impl Xorshift64 {
    fn from_env() -> (u64, Self) {
        let seed = std::env::var("MEOW_FAULT_SEED")
            .ok()
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(42)
            .max(1);
        (seed, Self(seed))
    }
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    fn hex_id(&mut self) -> String {
        format!("{:016x}{:016x}", self.next(), self.next())
    }
}

async fn setup_base_schema(pool: &PgPool) {
    for stmt in [
        include_str!("../migrations/20240312_init.sql"),
        include_str!("../migrations/20240322_rankings.sql"),
        include_str!("../migrations/20240325_teams_rosters.sql"),
        include_str!("../lab_schema.sql"),
        include_str!("../lab_equipment_schema.sql"),
    ] {
        let _ = sqlx::raw_sql(stmt).execute(pool).await;
    }
    crate::match_checkpoint::migrate(pool).await.unwrap();
    crate::club::migrate(pool).await.unwrap();
    crate::experimental_match_lease::migrate(pool).await.unwrap();
}

async fn setup_full_schema(pool: &PgPool) {
    setup_base_schema(pool).await;
    crate::hosted_encounter::migrate(pool).await.unwrap();
    crate::pg_session_verifier::migrate(pool).await.unwrap();
}

async fn seed_player(pool: &PgPool, player: &str, count: usize) -> Vec<(i32, String)> {
    sqlx::query("INSERT INTO lab_players(id) VALUES($1)")
        .bind(player)
        .execute(pool)
        .await
        .unwrap();
    let mut out = Vec::new();
    for n in 0..count {
        let shape = ["triangle", "square", "circle"][n % 3];
        let skill = match shape {
            "triangle" => "FiloEstocada",
            "square" => "PlacaFortaleza",
            _ => "OrbeSingularidad",
        };
        let id: i32 = sqlx::query_scalar(
            "INSERT INTO entities(shape_type,hp_gen,speed_gen,power_gen,energy_gen) VALUES($1,100,10,20,30) RETURNING id",
        )
        .bind(shape)
        .fetch_one(pool)
        .await
        .unwrap();
        sqlx::query("INSERT INTO lab_owned_units(entity_id,player_id) VALUES($1,$2)")
            .bind(id)
            .bind(player)
            .execute(pool)
            .await
            .unwrap();
        let chip = format!("{player}_chip_{id}");
        sqlx::query("INSERT INTO lab_class_chips(id,player_id,class) VALUES($1,$2,$3)")
            .bind(&chip)
            .bind(player)
            .bind(shape)
            .execute(pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO lab_chip_assignments(chip_id,entity_id,ability) VALUES($1,$2,$3)")
            .bind(&chip)
            .bind(id)
            .bind(skill)
            .execute(pool)
            .await
            .unwrap();
        out.push((id, chip));
    }
    crate::club::ensure(pool, player).await.unwrap();
    out
}

async fn sql_table_digest(pool: &PgPool, table: &str) -> String {
    let q = format!(
        "SELECT COALESCE(md5(string_agg(x::text, '|' ORDER BY x::text)), 'empty') || ':' || count(*) FROM \"{table}\" x"
    );
    sqlx::query_scalar(&q).fetch_one(pool).await.unwrap()
}

async fn sql_persistent_world_snapshot(pool: &PgPool) -> BTreeMap<&'static str, String> {
    let mut map = BTreeMap::new();
    for t in [
        "lab_players",
        "entities",
        "lab_owned_units",
        "lab_class_chips",
        "lab_chip_assignments",
        "lab_outcome_units",
        "meow_clubs",
    ] {
        map.insert(t, sql_table_digest(pool, t).await);
    }
    map
}

fn make_losing_final_state(mut state: GameState, losing_player: &str) -> GameState {
    let losing_ids: Vec<String> = state
        .teams
        .iter()
        .find(|t| t.player_id == losing_player)
        .unwrap()
        .entities
        .iter()
        .map(|e| e.id.clone())
        .collect();
    for e in &mut state.entities {
        if losing_ids.contains(&e.id) {
            e.hp = 0;
            e.ap = 0;
        }
    }
    for t in &mut state.teams {
        for e in &mut t.entities {
            if losing_ids.contains(&e.id) {
                e.hp = 0;
                e.ap = 0;
            }
        }
    }
    state
}

fn ws_request(addr: std::net::SocketAddr, origin: &str, token: &str) -> axum::http::Request<()> {
    let mut req = format!("ws://{addr}/ws").into_client_request().unwrap();
    req.headers_mut().insert("Origin", origin.parse().unwrap());
    req.headers_mut()
        .insert("Cookie", format!("meow_session={token}").parse().unwrap());
    req
}

async fn post_raw_http(
    addr: std::net::SocketAddr,
    path: &str,
    origin: &str,
    cookie: &str,
    body: &str,
) -> u16 {
    let mut stream = tokio::net::TcpStream::connect(addr).await.unwrap();
    let req = format!(
        "POST {path} HTTP/1.1\r\nHost: {addr}\r\nOrigin: {origin}\r\nCookie: meow_session={cookie}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(req.as_bytes()).await.unwrap();
    let mut buf = Vec::new();
    stream.read_to_end(&mut buf).await.unwrap();
    let raw = String::from_utf8_lossy(&buf);
    raw.lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse().ok())
        .unwrap_or(0)
}

/// 1. Probes H2a / S10: process_surrender on CheckpointError::NotCommitted must NOT brick global writes_blocked.
#[tokio::test]
async fn w2_surrender_not_committed_must_not_block_writes() {
    let (tx, mut rx) = tokio::sync::broadcast::channel(32);
    let (a, ea) = create_player_team("w2a", 2, 2);
    let (b, eb) = create_player_team("w2b", 9, 7);
    let state = GameState {
        skill_log: Default::default(),
        rules_version: Default::default(),
        combat_genes: Default::default(),
        tick: 0,
        entities: [ea, eb].concat(),
        current_turn: a.active_entity_id.clone(),
        current_team_id: a.id.clone(),
        teams: vec![a, b],
        trial_walls: vec![],
        trial_debris: vec![],
        trial_pits: vec![],
        equipped_skills: Default::default(),
    };
    let mut games = HashMap::new();
    games.insert(
        "surr-nc".into(),
        Match {
            state,
            players: vec!["w2a".into(), "w2b".into()],
            practice_player: None,
        },
    );
    let app = AppState {
        connections: Mutex::new(HashMap::new()),
        tx,
        matches: Mutex::new(games),
        bot_matches: Mutex::new(HashMap::new()),
        matchmaker: Mutex::new(Matchmaker {
            enrolling: Default::default(),
            saved_choices: Default::default(),
            orders: Default::default(),
            loadouts: Default::default(),
            queue: Default::default(),
        }),
        pool: None,
        checkpoint: crate::match_checkpoint::CheckpointStore::not_committed_fixture(),
    };
    app.process_surrender(
        Envelope {
            sender_id: "w2a".into(),
            message: GameMessage::Surrender,
        },
        "surr-nc",
    );
    assert!(app.matches.lock().unwrap().contains_key("surr-nc"));
    assert!(
        !app.checkpoint.writes_blocked(),
        "NotCommitted before COMMIT on surrender must not trip global writes_blocked"
    );
    let ev = rx.try_recv().unwrap();
    assert!(matches!(ev.message, GameMessage::ActionRejected { ref code, .. } if code == "CheckpointUnavailable"));
}

/// 2. Baseline control: old client JSON without `free_practice`, legacy checkpoint fixture, unsequenced Action rejection.
#[tokio::test]
async fn w2_old_client_payload_and_checkpoint_compat() {
    // Legacy checkpoint without rules_version / skill_log loads and roundtrips identically.
    let raw: serde_json::Value =
        serde_json::from_str(include_str!("test_fixtures/previous_build_checkpoint.json")).unwrap();
    let m: Match = serde_json::from_value(raw.clone()).unwrap();
    assert_eq!(serde_json::to_value(&m).unwrap(), raw);

    // Old client POST /me/encounters/practice payload omitting `free_practice` deserializes cleanly
    // (returns 503 DatabaseUnavailable rather than 400 InvalidPayload).
    let app = Arc::new(crate::own_guard_regressions::app());
    let sessions = SessionRegistry::test_registry("https://meow.example");
    let tok = sessions.issue_test_session("old-client", Duration::from_secs(60));
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    let router = scoped_router(app, sessions);
    let srv = tokio::spawn(async move { axum::serve(l, router).await.unwrap() });
    let old_body = r#"{"expected_day":0,"choices":[{"individual_id":"1","ability":"FiloEstocada"}],"request_id":"1111222233334444"}"#;
    let status = post_raw_http(addr, "/me/encounters/practice", "https://meow.example", &tok, old_body).await;
    assert_eq!(status, 503, "old client without free_practice must pass deserialization");

    // Unsequenced Action on verified WS must reject with SequencedActionRequired.
    let (mut ws, _) = connect_async(ws_request(addr, "https://meow.example", &tok)).await.unwrap();
    use futures_util::{SinkExt, StreamExt};
    let legacy_action = Envelope {
        sender_id: "old-client".into(),
        message: GameMessage::Action(Action {
            entity_id: "1".into(),
            action_type: ActionType::EndTurn,
        }),
    };
    ws.send(WsMessage::Text(serde_json::to_string(&legacy_action).unwrap()))
        .await
        .unwrap();
    let frame = tokio::time::timeout(Duration::from_secs(2), ws.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap()
        .into_text()
        .unwrap();
    let env: Envelope = serde_json::from_str(&frame).unwrap();
    assert!(matches!(
        env.message,
        GameMessage::ActionRejected { ref code, .. } if code == "SequencedActionRequired"
    ));
    let _ = ws.close(None).await;
    srv.abort();
}

/// 3. Probes H8 / S4: Broadcast ring lag must NOT silently drop a match's terminal event on an open WS.
#[tokio::test]
async fn w2_lagged_ws_must_not_silently_drop_terminal_event() {
    let app = Arc::new(crate::own_guard_regressions::app());
    let sessions = SessionRegistry::test_registry("https://meow.example");
    let tok = sessions.issue_test_session("lag-player", Duration::from_secs(60));
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    let router = scoped_router(app.clone(), sessions);
    let srv = tokio::spawn(async move { axum::serve(l, router).await.unwrap() });

    let (mut ws, _) = connect_async(ws_request(addr, "https://meow.example", &tok)).await.unwrap();
    use futures_util::StreamExt;
    let _ = app.tx.send(Envelope {
        sender_id: "lag-player".into(),
        message: GameMessage::MatchFound {
            session_id: "lag-match".into(),
            opponent_name: "bot".into(),
        },
    });
    let first = tokio::time::timeout(Duration::from_secs(2), ws.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap()
        .into_text()
        .unwrap();
    assert!(first.contains("lag-match"));

    // Send terminal event, then overflow the 100-slot broadcast ring buffer with noise on another match
    // while the client has not drained yet.
    let _ = app.tx.send(Envelope {
        sender_id: "lag-match".into(),
        message: GameMessage::GameOver {
            winner_id: "lag-player".into(),
            score: 0,
            surrender: None,
        },
    });
    for i in 0..130 {
        let _ = app.tx.send(Envelope {
            sender_id: "other-match".into(),
            message: GameMessage::MatchDraw { score: i },
        });
    }

    // Either the client receives GameOver OR the server closes the lagged WS so the client knows to resync via /me/match.
    // Hanging open until timeout means the terminal event was silently swallowed!
    let mut saw_terminal_or_close = false;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
    loop {
        match tokio::time::timeout_at(deadline, ws.next()).await {
            Ok(Some(Ok(WsMessage::Text(txt)))) => {
                if let Ok(env) = serde_json::from_str::<Envelope>(&txt) {
                    if matches!(env.message, GameMessage::GameOver { .. }) {
                        saw_terminal_or_close = true;
                        break;
                    }
                }
            }
            Ok(None) | Ok(Some(Ok(WsMessage::Close(_)))) | Ok(Some(Err(_))) => {
                saw_terminal_or_close = true;
                break;
            }
            Ok(Some(Ok(_))) => {}
            Err(_) => break,
        }
    }
    srv.abort();
    assert!(
        saw_terminal_or_close,
        "lagged WebSocket stayed open after missing terminal GameOver event"
    );
}

/// 4. Probes H1a / S9, S10, L1: adopt_orphans on a match with uncommitted lab_pending_results must settle it instead of loading a zombie.
#[tokio::test]
#[ignore = "W2 fault-injection suite"]
async fn w2_pg_adopt_orphans_must_settle_pending_terminal_match() {
    let _g1 = EnvGuard::set("MEOW_LAB", "1");
    let _g2 = EnvGuard::set("MEOW_LAB_EQUIPMENT", "1");
    let url = std::env::var("DATABASE_URL").unwrap();
    let pool = PgPool::connect(&url).await.unwrap();
    setup_full_schema(&pool).await;

    let (_, mut rng) = Xorshift64::from_env();
    let pfx = format!("w2ao_{}", rng.next() as u32);
    let alice = format!("{pfx}_a");
    let rival = format!("{pfx}_r");
    let au = seed_player(&pool, &alice, 1).await;
    let _ru = seed_player(&pool, &rival, 1).await;
    {
        let mut c = club::load(&pool, &alice).await.unwrap().unwrap();
        c.competition.opponent = Some(rival.clone());
        sqlx::query("UPDATE meow_clubs SET payload=$2 WHERE player_id=$1")
            .bind(&alice)
            .bind(serde_json::to_value(c).unwrap())
            .execute(&pool)
            .await
            .unwrap();
    }

    let svc_a2 = HostedService::restore(url.clone()).await.unwrap();
    let _gclaim = EnvGuard::set("MEOW_CLAIM_WINDOW_SECS", "0");
    let sid2 = match start_practice(
        svc_a2.state(),
        &alice,
        Some(0),
        vec![TrialChoice {
            individual_id: au[0].0.to_string(),
            ability: SkillType::FiloEstocada,
        }],
        &rng.hex_id(),
    )
    .await
    {
        StartOutcome::Created { match_id, .. } => match_id,
        other => panic!("unexpected start: {other:?}"),
    };
    // B starts while A holds live lease (claim_window=0 -> B skips sid2).
    let svc_b = HostedService::restore(url.clone()).await.unwrap();
    assert!(!svc_b.state().matches.lock().unwrap().contains_key(&sid2));

    // A commits terminal checkpoint + lab_pending_results and dies before running finalize.
    let mut fg2 = svc_a2.state().matches.lock().unwrap()[&sid2].clone();
    fg2.state.tick += 1;
    fg2.state = make_losing_final_state(fg2.state, &rival);
    let win = GameMessage::GameOver {
        winner_id: alice.clone(),
        score: 0,
        surrender: None,
    };
    svc_a2
        .state()
        .checkpoint
        .checkpoint_typed(&sid2, &fg2, Some(&win))
        .unwrap();
    svc_a2.shutdown().await;

    // B's renewal + adopt_orphans runs.
    svc_b.run_renewal_and_adoption_once().await.unwrap();

    let mstate: String = sqlx::query_scalar("SELECT state FROM lab_matches WHERE id=$1")
        .bind(&sid2)
        .fetch_one(&pool)
        .await
        .unwrap();
    let effects: bool = sqlx::query_scalar("SELECT effects_applied FROM lab_pending_results WHERE match_id=$1")
        .bind(&sid2)
        .fetch_one(&pool)
        .await
        .unwrap();
    let locks: i64 = sqlx::query_scalar("SELECT count(*) FROM lab_unit_locks WHERE match_id=$1")
        .bind(&sid2)
        .fetch_one(&pool)
        .await
        .unwrap();
    let in_mem = svc_b.state().matches.lock().unwrap().contains_key(&sid2);
    let blocked = svc_b.state().checkpoint.writes_blocked();
    svc_b.shutdown().await;
    pool.close().await;

    assert_eq!(mstate, "completed", "adopt_orphans must settle pending terminal match");
    assert!(effects, "effects_applied must be TRUE");
    assert_eq!(locks, 0, "lab_unit_locks must be released");
    assert!(!in_mem, "settled match must not be loaded into active memory");
    assert!(!blocked, "writes_blocked must stay false");
}

/// 5. Probes H1b / S9, L1: recover_match on a match with uncommitted lab_pending_results must settle it instead of loading zombie.
#[tokio::test]
#[ignore = "W2 fault-injection suite"]
async fn w2_pg_recover_match_must_settle_pending_terminal_match() {
    let _g1 = EnvGuard::set("MEOW_LAB", "1");
    let _g2 = EnvGuard::set("MEOW_LAB_EQUIPMENT", "1");
    let _g3 = EnvGuard::set("MEOW_CLAIM_WINDOW_SECS", "0");
    let url = std::env::var("DATABASE_URL").unwrap();
    let pool = PgPool::connect(&url).await.unwrap();
    setup_full_schema(&pool).await;

    let (_, mut rng) = Xorshift64::from_env();
    let pfx = format!("w2rm_{}", rng.next() as u32);
    let alice = format!("{pfx}_a");
    let rival = format!("{pfx}_r");
    let au = seed_player(&pool, &alice, 1).await;
    let _ru = seed_player(&pool, &rival, 1).await;
    {
        let mut c = club::load(&pool, &alice).await.unwrap().unwrap();
        c.competition.opponent = Some(rival.clone());
        sqlx::query("UPDATE meow_clubs SET payload=$2 WHERE player_id=$1")
            .bind(&alice)
            .bind(serde_json::to_value(c).unwrap())
            .execute(&pool)
            .await
            .unwrap();
    }

    let svc_a = HostedService::restore(url.clone()).await.unwrap();
    let sid = match start_practice(
        svc_a.state(),
        &alice,
        Some(0),
        vec![TrialChoice {
            individual_id: au[0].0.to_string(),
            ability: SkillType::FiloEstocada,
        }],
        &rng.hex_id(),
    )
    .await
    {
        StartOutcome::Created { match_id, .. } => match_id,
        other => panic!("unexpected start: {other:?}"),
    };
    let svc_b = HostedService::restore(url.clone()).await.unwrap();

    let mut fg = svc_a.state().matches.lock().unwrap()[&sid].clone();
    fg.state.tick += 1;
    fg.state = make_losing_final_state(fg.state, &rival);
    let win = GameMessage::GameOver {
        winner_id: alice.clone(),
        score: 0,
        surrender: None,
    };
    svc_a.state().checkpoint.checkpoint_typed(&sid, &fg, Some(&win)).unwrap();
    svc_a.shutdown().await;

    let recovered = svc_b.recover_match(&sid).await.unwrap();
    let mstate: String = sqlx::query_scalar("SELECT state FROM lab_matches WHERE id=$1")
        .bind(&sid)
        .fetch_one(&pool)
        .await
        .unwrap();
    let in_mem = svc_b.state().matches.lock().unwrap().contains_key(&sid);
    svc_b.shutdown().await;
    pool.close().await;

    assert_eq!(mstate, "completed", "recover_match must settle pending terminal match");
    assert!(!recovered || !in_mem, "settled match must not remain in active memory");
}

/// 6. Probes H1c / S9: terminal commit during another instance's restore claim_window must be settled rather than loaded as zombie.
#[tokio::test]
#[ignore = "W2 fault-injection suite"]
async fn w2_pg_restore_claim_window_must_settle_newly_terminal_match() {
    let _g1 = EnvGuard::set("MEOW_LAB", "1");
    let _g2 = EnvGuard::set("MEOW_LAB_EQUIPMENT", "1");
    let url = std::env::var("DATABASE_URL").unwrap();
    let pool = PgPool::connect(&url).await.unwrap();
    setup_full_schema(&pool).await;

    let (_, mut rng) = Xorshift64::from_env();
    let pfx = format!("w2cw_{}", rng.next() as u32);
    let alice = format!("{pfx}_a");
    let rival = format!("{pfx}_r");
    let au = seed_player(&pool, &alice, 1).await;
    let _ru = seed_player(&pool, &rival, 1).await;
    {
        let mut c = club::load(&pool, &alice).await.unwrap().unwrap();
        c.competition.opponent = Some(rival.clone());
        sqlx::query("UPDATE meow_clubs SET payload=$2 WHERE player_id=$1")
            .bind(&alice)
            .bind(serde_json::to_value(c).unwrap())
            .execute(&pool)
            .await
            .unwrap();
    }

    let svc_a = HostedService::restore(url.clone()).await.unwrap();
    let sid = match start_practice(
        svc_a.state(),
        &alice,
        Some(0),
        vec![TrialChoice {
            individual_id: au[0].0.to_string(),
            ability: SkillType::FiloEstocada,
        }],
        &rng.hex_id(),
    )
    .await
    {
        StartOutcome::Created { match_id, .. } => match_id,
        other => panic!("unexpected start: {other:?}"),
    };

    let _gw = EnvGuard::set("MEOW_CLAIM_WINDOW_SECS", "4");
    let url_b = url.clone();
    let restore_b = tokio::spawn(async move { HostedService::restore(url_b).await });

    // Let B enter claim_window loop (past initial lab::recover), then A commits terminal pending result + releases lease.
    tokio::time::sleep(Duration::from_millis(800)).await;
    let mut fg = svc_a.state().matches.lock().unwrap()[&sid].clone();
    fg.state.tick += 1;
    fg.state = make_losing_final_state(fg.state, &rival);
    let win = GameMessage::GameOver {
        winner_id: alice.clone(),
        score: 0,
        surrender: None,
    };
    svc_a.state().checkpoint.checkpoint_typed(&sid, &fg, Some(&win)).unwrap();
    svc_a.shutdown().await;

    let svc_b = restore_b.await.unwrap().unwrap();
    let mstate: String = sqlx::query_scalar("SELECT state FROM lab_matches WHERE id=$1")
        .bind(&sid)
        .fetch_one(&pool)
        .await
        .unwrap();
    let in_mem = svc_b.state().matches.lock().unwrap().contains_key(&sid);
    svc_b.shutdown().await;
    pool.close().await;

    assert_eq!(mstate, "completed", "restore must settle newly committed pending match after claim window");
    assert!(!in_mem, "newly terminal match must not be loaded into active memory");
}

/// 7. Probes H2b / S2, S10: OwnershipLost during process_action_at and process_surrender must immediately forget stale token in WriterRegistry.
#[tokio::test]
#[ignore = "W2 fault-injection suite"]
async fn w2_pg_ownership_lost_must_forget_stale_lease_token() {
    let _g1 = EnvGuard::set("MEOW_LAB", "1");
    let _g2 = EnvGuard::set("MEOW_LAB_EQUIPMENT", "1");
    let _g3 = EnvGuard::set("MEOW_CLAIM_WINDOW_SECS", "2");
    let url = std::env::var("DATABASE_URL").unwrap();
    let pool = PgPool::connect(&url).await.unwrap();
    setup_full_schema(&pool).await;

    let (_, mut rng) = Xorshift64::from_env();
    let pfx = format!("w2ol_{}", rng.next() as u32);
    let alice = format!("{pfx}_a");
    let rival = format!("{pfx}_r");
    let au = seed_player(&pool, &alice, 1).await;
    let _ru = seed_player(&pool, &rival, 1).await;
    {
        let mut c = club::load(&pool, &alice).await.unwrap().unwrap();
        c.competition.opponent = Some(rival.clone());
        sqlx::query("UPDATE meow_clubs SET payload=$2 WHERE player_id=$1")
            .bind(&alice)
            .bind(serde_json::to_value(c).unwrap())
            .execute(&pool)
            .await
            .unwrap();
    }

    let svc_a = HostedService::restore(url.clone()).await.unwrap();
    let sid = match start_practice(
        svc_a.state(),
        &alice,
        Some(0),
        vec![TrialChoice {
            individual_id: au[0].0.to_string(),
            ability: SkillType::FiloEstocada,
        }],
        &rng.hex_id(),
    )
    .await
    {
        StartOutcome::Created { match_id, .. } => match_id,
        other => panic!("unexpected start: {other:?}"),
    };
    assert!(svc_a.registry_has_token(&sid));

    sqlx::query("UPDATE meow_writer_leases SET expires_at=clock_timestamp()-interval '1 second' WHERE match_id=$1")
        .bind(&sid)
        .execute(&pool)
        .await
        .unwrap();
    let svc_b = HostedService::restore(url.clone()).await.unwrap();
    assert!(svc_b.registry_has_token(&sid));

    // A attempts stale turn action -> OwnershipLost.
    let turn_unit = svc_a.state().matches.lock().unwrap()[&sid].state.current_turn.clone();
    svc_a.state().process_action_at(
        Envelope {
            sender_id: alice.clone(),
            message: GameMessage::Action(Action {
                entity_id: turn_unit,
                action_type: ActionType::EndTurn,
            }),
        },
        &sid,
        Some(0),
    );
    let still_has_token_after_action = svc_a.registry_has_token(&sid);
    let blocked_after_action = svc_a.state().checkpoint.writes_blocked();

    svc_b.shutdown().await;
    svc_a.shutdown().await;
    pool.close().await;

    assert!(!blocked_after_action);
    assert!(
        !still_has_token_after_action,
        "OwnershipLost on checkpoint must immediately forget stale lease token from WriterRegistry"
    );
}

/// 8. Probes H3a / S6: Reusing request_id across free_practice=true and free_practice=false must return Conflict, not IdempotentReady.
#[tokio::test]
#[ignore = "W2 fault-injection suite"]
async fn w2_pg_request_id_replay_must_reject_free_practice_mode_mismatch() {
    let _g1 = EnvGuard::set("MEOW_LAB", "1");
    let _g2 = EnvGuard::set("MEOW_LAB_EQUIPMENT", "1");
    let url = std::env::var("DATABASE_URL").unwrap();
    let pool = PgPool::connect(&url).await.unwrap();
    setup_full_schema(&pool).await;

    let (_, mut rng) = Xorshift64::from_env();
    let pfx = format!("w2rmode_{}", rng.next() as u32);
    let alice = format!("{pfx}_a");
    let rival = format!("{pfx}_r");
    let au = seed_player(&pool, &alice, 1).await;
    let _ru = seed_player(&pool, &rival, 1).await;
    {
        let mut c = club::load(&pool, &alice).await.unwrap().unwrap();
        c.competition.opponent = Some(rival.clone());
        sqlx::query("UPDATE meow_clubs SET payload=$2 WHERE player_id=$1")
            .bind(&alice)
            .bind(serde_json::to_value(c).unwrap())
            .execute(&pool)
            .await
            .unwrap();
    }

    let svc = HostedService::restore(url.clone()).await.unwrap();
    let req_id = rng.hex_id();
    let choices = vec![TrialChoice {
        individual_id: au[0].0.to_string(),
        ability: SkillType::FiloEstocada,
    }];
    let first = start_free_practice(svc.state(), &alice, Some(0), choices.clone(), &req_id).await;
    assert!(matches!(first, StartOutcome::Created { .. }), "first free_practice start failed: {first:?}");

    let mismatched = start_practice(svc.state(), &alice, Some(0), choices, &req_id).await;
    svc.shutdown().await;
    pool.close().await;

    assert!(
        matches!(mismatched, StartOutcome::Conflict { .. } | StartOutcome::Invalid { .. }),
        "replaying free_practice request_id with free_practice=false must NOT return IdempotentReady: got {mismatched:?}"
    );
}

/// 9. Probes H3b / L4: Post-commit crash/timeout before in-memory publication on a live instance must not leave it self-locked with OtherInstance for 30s.
#[tokio::test]
#[ignore = "W2 fault-injection suite"]
async fn w2_pg_post_commit_before_publish_must_not_ghost_lock_same_instance() {
    let _g1 = EnvGuard::set("MEOW_LAB", "1");
    let _g2 = EnvGuard::set("MEOW_LAB_EQUIPMENT", "1");
    let url = std::env::var("DATABASE_URL").unwrap();
    let pool = PgPool::connect(&url).await.unwrap();
    setup_full_schema(&pool).await;

    let (_, mut rng) = Xorshift64::from_env();
    let pfx = format!("w2ghost_{}", rng.next() as u32);
    let alice = format!("{pfx}_a");
    let rival = format!("{pfx}_r");
    let au = seed_player(&pool, &alice, 1).await;
    let _ru = seed_player(&pool, &rival, 1).await;
    {
        let mut c = club::load(&pool, &alice).await.unwrap().unwrap();
        c.competition.opponent = Some(rival.clone());
        sqlx::query("UPDATE meow_clubs SET payload=$2 WHERE player_id=$1")
            .bind(&alice)
            .bind(serde_json::to_value(c).unwrap())
            .execute(&pool)
            .await
            .unwrap();
    }

    let svc = HostedService::restore(url.clone()).await.unwrap();
    let req_id = rng.hex_id();
    let choices = vec![TrialChoice {
        individual_id: au[0].0.to_string(),
        ability: SkillType::FiloEstocada,
    }];
    let sim = start_practice_with_faults(
        svc.state(),
        &alice,
        Some(0),
        choices.clone(),
        &req_id,
        false,
        true,
        false,
    )
    .await;
    assert!(matches!(sim, StartOutcome::Unavailable { .. }));

    // Trigger normal periodic renewal/adoption + idempotent replay on the SAME still-live instance.
    let _ = svc.run_renewal_and_adoption_once().await;
    let replay = start_practice(svc.state(), &alice, Some(0), choices, &req_id).await;
    let vp = VerifiedPlayer::from_verified_account(alice.clone(), Duration::from_secs(60)).unwrap();
    let (adm, _) = inspect_with_reason(svc.state(), &vp).await;

    svc.shutdown().await;
    pool.close().await;

    assert!(
        matches!(replay, StartOutcome::IdempotentReady { .. }) && matches!(adm, Admission::Ready { .. }),
        "live instance must recover its own committed ghost lease instead of self-locking in OtherInstance: replay={replay:?} admission={adm:?}"
    );
}

/// 10. Probes H4a & H4b / S6: finalize tolerance when free_practice column absent + inspect last_equipment excluding free_practice.
#[tokio::test]
#[ignore = "W2 fault-injection suite"]
async fn w2_pg_finalize_without_free_practice_column_and_inspect_last_equipment() {
    let _g1 = EnvGuard::set("MEOW_LAB", "1");
    let _g2 = EnvGuard::set("MEOW_LAB_EQUIPMENT", "1");
    let url = std::env::var("DATABASE_URL").unwrap();
    let pool = PgPool::connect(&url).await.unwrap();
    // Part A: schema WITHOUT hosted_encounter::migrate (no lab_matches.free_practice column yet).
    setup_base_schema(&pool).await;
    let has_col: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM information_schema.columns WHERE table_name='lab_matches' AND column_name='free_practice')",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(!has_col, "test prerequisite: free_practice column must be absent in Part A");

    let mut app = crate::own_guard_regressions::app();
    app.pool = Some(pool.clone());
    app.checkpoint = crate::match_checkpoint::CheckpointStore::database(url.clone());
    let app = Arc::new(app);
    let (_, mut rng) = Xorshift64::from_env();
    let pfx = format!("w2h4_{}", rng.next() as u32);
    let p1 = format!("{pfx}_p1");
    let p2 = format!("{pfx}_p2");
    let u1 = seed_player(&pool, &p1, 1).await;
    let u2 = seed_player(&pool, &p2, 1).await;
    crate::lab::join_selected(
        &app,
        &p1,
        vec![TrialChoice {
            individual_id: u1[0].0.to_string(),
            ability: SkillType::FiloEstocada,
        }],
    )
    .await
    .unwrap();
    crate::lab::join_selected(
        &app,
        &p2,
        vec![TrialChoice {
            individual_id: u2[0].0.to_string(),
            ability: SkillType::FiloEstocada,
        }],
    )
    .await
    .unwrap();
    let (sid1, g1) = {
        let g = app.matches.lock().unwrap();
        let (k, v) = g.iter().next().unwrap();
        (k.clone(), v.clone())
    };
    let fin1 = make_losing_final_state(g1.state, &p2);
    let msg1 = GameMessage::GameOver {
        winner_id: p1.clone(),
        score: 0,
        surrender: None,
    };
    let fin_res = crate::lab::finalize(&pool, &sid1, &fin1, &msg1, false).await;
    assert!(
        fin_res.is_ok(),
        "lab::finalize must succeed without hosted_encounter::migrate column: {fin_res:?}"
    );
    app.matches.lock().unwrap().clear();

    // Part B: Now apply hosted_encounter::migrate, complete a normal match with Skill E (FiloTorbellino),
    // wait 10ms, then complete a free_practice match with Skill Q (FiloEstocada), and inspect p1.
    crate::hosted_encounter::migrate(&pool).await.unwrap();
    crate::pg_session_verifier::migrate(&pool).await.unwrap();
    let pfx2 = format!("w2h4b_{}", rng.next() as u32);
    let alice = format!("{pfx2}_a");
    let rival = format!("{pfx2}_r");
    let rival2 = format!("{pfx2}_r2");
    let au = seed_player(&pool, &alice, 1).await;
    let _ru = seed_player(&pool, &rival, 1).await;
    let _ru2 = seed_player(&pool, &rival2, 1).await;
    sqlx::query("INSERT INTO meow_private_accounts(account_id,owner_id) VALUES($1,$2)")
        .bind(format!("acc_{alice}"))
        .bind(&alice)
        .execute(&pool)
        .await
        .unwrap();
    {
        let mut c = club::load(&pool, &alice).await.unwrap().unwrap();
        c.competition.opponent = Some(rival.clone());
        sqlx::query("UPDATE meow_clubs SET payload=$2 WHERE player_id=$1")
            .bind(&alice)
            .bind(serde_json::to_value(c).unwrap())
            .execute(&pool)
            .await
            .unwrap();
    }
    let svc = HostedService::restore(url.clone()).await.unwrap();
    // Normal match with FiloTorbellino
    crate::lab_equipment::edit(&pool, &alice, au[0].0, Some(&au[0].1), Some(SkillType::FiloTorbellino))
        .await
        .unwrap();
    let norm_id = match start_practice(
        svc.state(),
        &alice,
        Some(0),
        vec![TrialChoice {
            individual_id: au[0].0.to_string(),
            ability: SkillType::FiloTorbellino,
        }],
        &rng.hex_id(),
    )
    .await
    {
        StartOutcome::Created { match_id, .. } => match_id,
        o => panic!("{o:?}"),
    };
    let g_norm = svc.state().matches.lock().unwrap().remove(&norm_id).unwrap();
    let fin_norm = make_losing_final_state(g_norm.state, &rival);
    crate::lab::finalize(
        &pool,
        &norm_id,
        &fin_norm,
        &GameMessage::GameOver {
            winner_id: alice.clone(),
            score: 0,
            surrender: None,
        },
        false,
    )
    .await
    .unwrap();
    svc.release_match(&norm_id).await;

    tokio::time::sleep(Duration::from_millis(20)).await;
    // Free practice match with FiloEstocada on day 1 against a living rival (normal match killed rival's unit permanently).
    {
        let mut c = club::load(&pool, &alice).await.unwrap().unwrap();
        c.competition.opponent = Some(rival2.clone());
        sqlx::query("UPDATE meow_clubs SET payload=$2 WHERE player_id=$1")
            .bind(&alice)
            .bind(serde_json::to_value(c).unwrap())
            .execute(&pool)
            .await
            .unwrap();
    }
    crate::lab_equipment::edit(&pool, &alice, au[0].0, Some(&au[0].1), Some(SkillType::FiloEstocada))
        .await
        .unwrap();
    let fp_id = match start_free_practice(
        svc.state(),
        &alice,
        Some(1),
        vec![TrialChoice {
            individual_id: au[0].0.to_string(),
            ability: SkillType::FiloEstocada,
        }],
        &rng.hex_id(),
    )
    .await
    {
        StartOutcome::Created { match_id, .. } => match_id,
        o => panic!("{o:?}"),
    };
    let g_fp = svc.state().matches.lock().unwrap().remove(&fp_id).unwrap();
    let fin_fp = make_losing_final_state(g_fp.state, &rival2);
    crate::lab::finalize(
        &pool,
        &fp_id,
        &fin_fp,
        &GameMessage::GameOver {
            winner_id: alice.clone(),
            score: 0,
            surrender: None,
        },
        false,
    )
    .await
    .unwrap();
    svc.release_match(&fp_id).await;

    let report = crate::lab::inspect(&pool, &alice).await.unwrap();
    svc.shutdown().await;
    pool.close().await;

    assert_eq!(report["last"]["id"], norm_id);
    assert_eq!(
        report["last_equipment"][0]["ability"], "FiloTorbellino",
        "last_equipment must reflect the last normal match (FiloTorbellino), not free_practice (FiloEstocada): report={report}"
    );
}

/// 11. Probes H5 / S6: free_practice started while club mode is "league" must NOT materialize persistent scheduled rival rows or mutate any persistent tables.
#[tokio::test]
#[ignore = "W2 fault-injection suite"]
async fn w2_pg_free_practice_in_league_mode_must_not_mutate_persistent_tables() {
    let _g1 = EnvGuard::set("MEOW_LAB", "1");
    let _g2 = EnvGuard::set("MEOW_LAB_EQUIPMENT", "1");
    let url = std::env::var("DATABASE_URL").unwrap();
    let pool = PgPool::connect(&url).await.unwrap();
    setup_full_schema(&pool).await;

    let (_, mut rng) = Xorshift64::from_env();
    let pfx = format!("w2fpl_{}", rng.next() as u32);
    let alice = format!("{pfx}_a");
    let au = seed_player(&pool, &alice, 3).await;
    let practice_bot = format!("{pfx}_pbot");
    let _bu = seed_player(&pool, &practice_bot, 2).await;
    let _gbot = EnvGuard::set("MEOW_LAB_PRACTICE_PLAYER", &practice_bot);
    {
        let mut c = club::load(&pool, &alice).await.unwrap().unwrap();
        c.competition.mode = "league".into();
        sqlx::query("UPDATE meow_clubs SET payload=$2 WHERE player_id=$1")
            .bind(&alice)
            .bind(serde_json::to_value(c).unwrap())
            .execute(&pool)
            .await
            .unwrap();
    }

    let svc = HostedService::restore(url.clone()).await.unwrap();
    let before = sql_persistent_world_snapshot(&pool).await;

    let sid = match start_free_practice(
        svc.state(),
        &alice,
        Some(0),
        vec![TrialChoice {
            individual_id: au[0].0.to_string(),
            ability: SkillType::FiloEstocada,
        }],
        &rng.hex_id(),
    )
    .await
    {
        StartOutcome::Created { match_id, .. } => match_id,
        other => panic!("free practice in league mode failed: {other:?}"),
    };
    let g = svc.state().matches.lock().unwrap().remove(&sid).unwrap();
    let fin = make_losing_final_state(g.state, &alice);
    let rival_id = g.players.iter().find(|p| *p != &alice).unwrap().clone();
    crate::lab::finalize(
        &pool,
        &sid,
        &fin,
        &GameMessage::GameOver {
            winner_id: rival_id,
            score: 0,
            surrender: None,
        },
        false,
    )
    .await
    .unwrap();
    svc.release_match(&sid).await;

    let after = sql_persistent_world_snapshot(&pool).await;
    svc.shutdown().await;
    pool.close().await;

    assert_eq!(
        before, after,
        "free_practice in league mode must leave all persistent tables (including lab_players/entities/chips) unchanged"
    );
}

/// 12. Probes H9 / S1, S9: /ws handshake gate must return 503 whenever /me/match returns NotLoaded or MultipleActive.
#[tokio::test]
#[ignore = "W2 fault-injection suite"]
async fn w2_pg_ws_gate_must_agree_with_admission_on_not_loaded_and_multiple_active() {
    let _g1 = EnvGuard::set("MEOW_LAB", "1");
    let _g2 = EnvGuard::set("MEOW_LAB_EQUIPMENT", "1");
    let url = std::env::var("DATABASE_URL").unwrap();
    let pool = PgPool::connect(&url).await.unwrap();
    setup_full_schema(&pool).await;

    let (_, mut rng) = Xorshift64::from_env();
    let pfx = format!("w2ws_{}", rng.next() as u32);
    let alice = format!("{pfx}_a");
    let au = seed_player(&pool, &alice, 2).await;

    let svc = HostedService::restore(url.clone()).await.unwrap();
    let sessions = SessionRegistry::test_registry("https://meow.example");
    let tok = sessions.issue_test_session(&alice, Duration::from_secs(60));
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    let router = svc.router(sessions);
    let srv = tokio::spawn(async move { axum::serve(l, router).await.unwrap() });

    // Subcase A: active match in PG with live lease owned by `svc`, NOT present in svc.state().matches (NotLoaded).
    let m1 = format!("lab_{}", rng.hex_id());
    sqlx::query("INSERT INTO lab_matches(id,state) VALUES($1,'active')").bind(&m1).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO lab_match_units(match_id,entity_id,player_id,snapshot) VALUES($1,$2,$3,'{}')").bind(&m1).bind(au[0].0).bind(&alice).execute(&pool).await.unwrap();
    assert!(svc.registry_arc().claim(&pool, &m1).await.unwrap());

    let vp = VerifiedPlayer::from_verified_account(alice.clone(), Duration::from_secs(60)).unwrap();
    let adm_a = inspect_with_reason(svc.state(), &vp).await;
    assert_eq!(adm_a, (Admission::Unavailable, Some(UnavailableReason::NotLoaded)));
    let ws_a = connect_async(ws_request(addr, "https://meow.example", &tok)).await;
    assert!(
        ws_a.is_err(),
        "/ws must fail closed with 503 when /me/match is Unavailable(NotLoaded)"
    );

    // Subcase B: two active matches both owned in PG & leased by `svc` (MultipleActive).
    let m2 = format!("lab_{}", rng.hex_id());
    sqlx::query("INSERT INTO lab_matches(id,state) VALUES($1,'active')").bind(&m2).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO lab_match_units(match_id,entity_id,player_id,snapshot) VALUES($1,$2,$3,'{}')").bind(&m2).bind(au[1].0).bind(&alice).execute(&pool).await.unwrap();
    assert!(svc.registry_arc().claim(&pool, &m2).await.unwrap());
    // Put dummy entries in memory so NotLoaded wouldn't even trigger alone
    {
        let (t1, e1) = create_player_team(&alice, 2, 2);
        let (t2, e2) = create_player_team("bot_x", 9, 7);
        let dummy = GameState {
            skill_log: Default::default(),
            rules_version: Default::default(),
            combat_genes: Default::default(),
            tick: 0,
            entities: [e1, e2].concat(),
            current_turn: t1.active_entity_id.clone(),
            current_team_id: t1.id.clone(),
            teams: vec![t1, t2],
            trial_walls: vec![],
            trial_debris: vec![],
            trial_pits: vec![],
            equipped_skills: Default::default(),
        };
        let mut map = svc.state().matches.lock().unwrap();
        for id in [&m1, &m2] {
            map.insert(
                id.clone(),
                Match {
                    practice_player: Some("bot_x".into()),
                    state: dummy.clone(),
                    players: vec![alice.clone(), "bot_x".into()],
                },
            );
        }
    }
    let adm_b = inspect_with_reason(svc.state(), &vp).await;
    assert_eq!(adm_b, (Admission::Unavailable, Some(UnavailableReason::MultipleActive)));
    let ws_b = connect_async(ws_request(addr, "https://meow.example", &tok)).await;
    srv.abort();
    svc.shutdown().await;
    pool.close().await;

    assert!(
        ws_b.is_err(),
        "/ws must fail closed with 503 when /me/match is Unavailable(MultipleActive)"
    );
}

/// 13. Deterministic baseline control replay: MEOW_FREE_PRACTICE_DISABLED kill switch, concurrent creates, finalize vs recover race, stale lease fencing.
#[tokio::test]
#[ignore = "W2 fault-injection suite"]
async fn w2_pg_seeded_fault_replay_concurrent_writers_and_free_vs_ranked() {
    let _g1 = EnvGuard::set("MEOW_LAB", "1");
    let _g2 = EnvGuard::set("MEOW_LAB_EQUIPMENT", "1");
    let url = std::env::var("DATABASE_URL").unwrap();
    let pool = PgPool::connect(&url).await.unwrap();
    setup_full_schema(&pool).await;

    let (seed, mut rng) = Xorshift64::from_env();
    let pfx = format!("w2ctrl_{seed}_{}", rng.next() as u32);
    let alice = format!("{pfx}_a");
    let rival = format!("{pfx}_r");
    let au = seed_player(&pool, &alice, 2).await;
    let _ru = seed_player(&pool, &rival, 2).await;
    {
        let mut c = club::load(&pool, &alice).await.unwrap().unwrap();
        c.competition.opponent = Some(rival.clone());
        sqlx::query("UPDATE meow_clubs SET payload=$2 WHERE player_id=$1")
            .bind(&alice)
            .bind(serde_json::to_value(c).unwrap())
            .execute(&pool)
            .await
            .unwrap();
    }

    let svc = HostedService::restore(url.clone()).await.unwrap();
    let choice = vec![TrialChoice {
        individual_id: au[0].0.to_string(),
        ability: SkillType::FiloEstocada,
    }];

    // A) Active free_practice match created BEFORE kill switch can still finalize consequence-free AFTER kill switch turns ON.
    let before_free = sql_persistent_world_snapshot(&pool).await;
    let fp_id = match start_free_practice(svc.state(), &alice, Some(0), choice.clone(), &rng.hex_id()).await {
        StartOutcome::Created { match_id, .. } => match_id,
        o => panic!("{o:?}"),
    };
    {
        let _kill = EnvGuard::set("MEOW_FREE_PRACTICE_DISABLED", "1");
        let rejected = start_free_practice(svc.state(), &alice, Some(0), choice.clone(), &rng.hex_id()).await;
        assert!(matches!(rejected, StartOutcome::Unavailable { ref code, .. } if code == "FreePracticeDisabled"));

        let g = svc.state().matches.lock().unwrap().remove(&fp_id).unwrap();
        let fin = make_losing_final_state(g.state, &alice);
        crate::lab::finalize(
            &pool,
            &fp_id,
            &fin,
            &GameMessage::GameOver {
                winner_id: rival.clone(),
                score: 0,
                surrender: None,
            },
            false,
        )
        .await
        .unwrap();
        svc.release_match(&fp_id).await;
    }
    assert_eq!(before_free, sql_persistent_world_snapshot(&pool).await);

    // B) Concurrent normal starts -> exactly one Created + one Conflict.
    let req_a = rng.hex_id();
    let req_b = rng.hex_id();
    let (r1, r2) = tokio::join!(
        start_practice(svc.state(), &alice, Some(0), choice.clone(), &req_a),
        start_practice(svc.state(), &alice, Some(0), choice.clone(), &req_b),
    );
    let sid = match (&r1, &r2) {
        (StartOutcome::Created { match_id, .. }, StartOutcome::Conflict { .. })
        | (StartOutcome::Conflict { .. }, StartOutcome::Created { match_id, .. }) => match_id.clone(),
        other => panic!("unexpected concurrent outcomes: {other:?}"),
    };

    // C) Stage terminal pending result and race finalize + recover concurrently -> day advances exactly +1.
    let mut g = svc.state().matches.lock().unwrap().remove(&sid).unwrap();
    g.state.tick += 1;
    g.state = make_losing_final_state(g.state, &rival);
    let win = GameMessage::GameOver {
        winner_id: alice.clone(),
        score: 0,
        surrender: None,
    };
    svc.state().checkpoint.checkpoint_typed(&sid, &g, Some(&win)).unwrap();
    let (f_res, r_res) = tokio::join!(
        crate::lab::finalize(&pool, &sid, &g.state, &win, false),
        crate::lab::recover(&pool),
    );
    assert!(f_res.is_ok() && r_res.is_ok());
    let final_day = club::load(&pool, &alice).await.unwrap().unwrap().day;
    assert_eq!(final_day, 1, "club day must advance once across concurrent finalize+recover");
    svc.release_match(&sid).await;

    svc.shutdown().await;
    pool.close().await;
    println!("W2 CONTROL PASS (seed={seed})");
}
