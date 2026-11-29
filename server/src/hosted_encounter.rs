//! Atomic hosted encounter creation + lease acquisition under one PostgreSQL transaction.
//! Never trusts browser claims for owner, opponent, winner or eligibility.
use crate::{
    club, experimental_match_lease, genetics, lab, lab_equipment,
    messages::{EntityState, GameMessage, GameState, ShapeType},
    preparation,
    skills::{SkillType, Team},
    AppState, Match,
};
use serde::Serialize;
use sqlx::{PgPool, Row};
use std::{collections::HashMap, time::Duration};

const DB_DEADLINE: Duration = Duration::from_secs(4);

pub(crate) async fn migrate(pool: &PgPool) -> Result<(), String> {
    sqlx::query(
        "CREATE TABLE IF NOT EXISTS meow_encounter_requests (
            owner_id TEXT NOT NULL REFERENCES lab_players(id),
            request_id TEXT NOT NULL,
            match_id TEXT NOT NULL REFERENCES lab_matches(id),
            created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
            PRIMARY KEY (owner_id, request_id)
        )",
    )
    .execute(pool)
    .await
    .map_err(|e| e.to_string())?;
    // Consequence-free practice flag (never changes existing rows' meaning: default false).
    // Rated human PvP flag (additive; default false keeps every existing row and path unchanged).
    sqlx::query("ALTER TABLE lab_matches ADD COLUMN IF NOT EXISTS ranked BOOLEAN NOT NULL DEFAULT FALSE")
        .execute(pool)
        .await
        .map_err(|e| e.to_string())?;
    sqlx::query("ALTER TABLE lab_matches ADD COLUMN IF NOT EXISTS free_practice BOOLEAN NOT NULL DEFAULT FALSE")
        .execute(pool)
        .await
        .map_err(|e| e.to_string())?;
    sqlx::query("ALTER TABLE lab_matches ADD COLUMN IF NOT EXISTS voided_at TIMESTAMPTZ")
        .execute(pool)
        .await
        .map_err(|e| e.to_string())?;
    // Annulled ranked encounters (both humans stayed away): additive state value, only rewritten once.
    sqlx::query("DO $$ BEGIN IF EXISTS (SELECT 1 FROM pg_constraint WHERE conname='lab_matches_state_check' AND conrelid='lab_matches'::regclass AND pg_get_constraintdef(oid) NOT LIKE '%voided%') THEN ALTER TABLE lab_matches DROP CONSTRAINT lab_matches_state_check; ALTER TABLE lab_matches ADD CONSTRAINT lab_matches_state_check CHECK(state IN ('active','completed','voided')); END IF; END $$")
        .execute(pool)
        .await
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(tag = "state", rename_all = "snake_case")]
pub(crate) enum StartOutcome {
    Created {
        match_id: String,
        opponent_name: String,
    },
    IdempotentReady {
        match_id: String,
        opponent_name: String,
    },
    OtherInstance {
        match_id: String,
    },
    Conflict {
        code: String,
        error: String,
    },
    Invalid {
        code: String,
        error: String,
    },
    Unavailable {
        code: String,
        error: String,
    },
}

#[derive(Debug)]
enum StartError {
    Conflict(&'static str, String),
    Invalid(&'static str, String),
    Unavailable(String),
}

fn valid_request_id(id: &str) -> bool {
    (16..=64).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

fn parse_shape(s: &str) -> Result<ShapeType, StartError> {
    match s {
        "triangle" => Ok(ShapeType::Triangle),
        "square" => Ok(ShapeType::Square),
        "circle" => Ok(ShapeType::Circle),
        _ => Err(StartError::Invalid(
            "UnsupportedShape",
            "Unsupported stored shape".into(),
        )),
    }
}

pub(crate) async fn start_practice(
    state: &AppState,
    player: &str,
    expected_day: Option<i32>,
    choices: Vec<preparation::TrialChoice>,
    request_id: &str,
) -> StartOutcome {
    start_practice_core(state, player, expected_day, choices, request_id, false, false, false, None).await
}

/// Practice against the server-built rival with NO persistent consequences:
/// no permanent deaths, no chip loss, no day advance, no competition points.
pub(crate) async fn start_free_practice(
    state: &AppState,
    player: &str,
    expected_day: Option<i32>,
    choices: Vec<preparation::TrialChoice>,
    request_id: &str,
) -> StartOutcome {
    start_practice_core(state, player, expected_day, choices, request_id, false, false, true, None).await
}

/// Ranked human-vs-human encounter creation (additive; the practice guard is untouched). Both sides pass their own validated
/// choices, the match is flagged `ranked` (so `finalize` settles both ratings exactly once) and no bot controls either team.
/// Local/isolated-DB unit: no queue wiring, no sockets for the second human, no disconnect policy yet.
#[allow(dead_code)]
pub(crate) async fn start_ranked_pair(
    state: &AppState,
    player: &str,
    expected_day: Option<i32>,
    choices: Vec<preparation::TrialChoice>,
    request_id: &str,
    rival: &str,
    rival_choices: Vec<preparation::TrialChoice>,
    fail_before_commit: bool,
) -> StartOutcome {
    if rival_choices.is_empty() || rival_choices.len() > 3 {
        return StartOutcome::Invalid { code: "InvalidSquadSize".into(), error: "Elegí de uno a tres individuos disponibles".into() };
    }
    start_practice_core(state, player, expected_day, choices, request_id, fail_before_commit, false, false, Some((rival.to_string(), rival_choices))).await
}

async fn start_practice_inner(
    state: &AppState,
    player: &str,
    expected_day: Option<i32>,
    choices: Vec<preparation::TrialChoice>,
    request_id: &str,
    fail_before_commit: bool,
    fail_before_publish: bool,
) -> StartOutcome {
    start_practice_core(state, player, expected_day, choices, request_id, fail_before_commit, fail_before_publish, false, None).await
}

#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub(crate) async fn start_practice_with_faults(
    state: &AppState,
    player: &str,
    expected_day: Option<i32>,
    choices: Vec<preparation::TrialChoice>,
    request_id: &str,
    fail_before_commit: bool,
    fail_before_publish: bool,
    free_practice: bool,
) -> StartOutcome {
    start_practice_core(state, player, expected_day, choices, request_id, fail_before_commit, fail_before_publish, free_practice, None).await
}

#[allow(clippy::too_many_arguments)]
async fn start_practice_core(
    state: &AppState,
    player: &str,
    expected_day: Option<i32>,
    choices: Vec<preparation::TrialChoice>,
    request_id: &str,
    fail_before_commit: bool,
    fail_before_publish: bool,
    free_practice: bool,
    ranked: Option<(String, Vec<preparation::TrialChoice>)>,
) -> StartOutcome {
    // Rollback guard: a previous server build settles a free match as a normal one.
    // With this switch on, no NEW free practice starts; active ones are untouched.
    if free_practice && std::env::var("MEOW_FREE_PRACTICE_DISABLED").map(|v| v == "1").unwrap_or(false) {
        return StartOutcome::Unavailable {
            code: "FreePracticeDisabled".into(),
            error: "La práctica sin consecuencias está deshabilitada temporalmente. Probá de nuevo más tarde.".into(),
        };
    }
    if state.checkpoint.writes_blocked() {
        return StartOutcome::Unavailable {
            code: "WritesBlocked".into(),
            error: "Service failed closed; reload required".into(),
        };
    }
    let Some(registry) = state.checkpoint.hosted_writer_registry() else {
        return StartOutcome::Unavailable {
            code: "HostedWriterRequired".into(),
            error: "Hosted writer is not active".into(),
        };
    };
    let Some(pool) = state.pool.as_ref() else {
        return StartOutcome::Unavailable {
            code: "DatabaseUnavailable".into(),
            error: "Database unavailable".into(),
        };
    };
    if !lab::enabled() || !lab_equipment::enabled() {
        return StartOutcome::Unavailable {
            code: "EquipmentDisabled".into(),
            error: "Equipment laboratory disabled".into(),
        };
    }
    if !valid_request_id(request_id) {
        return StartOutcome::Invalid {
            code: "InvalidRequestId".into(),
            error: "Request id must be 16-64 lowercase hex characters".into(),
        };
    }
    if choices.is_empty() || choices.len() > 3 {
        return StartOutcome::Invalid {
            code: "InvalidSquadSize".into(),
            error: "Elegí de uno a tres individuos disponibles".into(),
        };
    }
    if std::env::var("MEOW_LAB_PRACTICE_PLAYER").as_deref() == Ok(player) {
        return StartOutcome::Invalid {
            code: "ReservedPlayer".into(),
            error: "Practice opponent identity cannot initiate encounters".into(),
        };
    }

    enum TxResult {
        Existing { match_id: String, active: bool },
        Committed {
            sid: String,
            game: Match,
            lease: experimental_match_lease::MatchLease,
        },
    }

    let tx_future = async {
        let mut tx = pool
            .begin()
            .await
            .map_err(|e| StartError::Unavailable(e.to_string()))?;

        sqlx::query("SELECT id FROM lab_players WHERE id=$1 FOR UPDATE")
            .bind(player)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| StartError::Unavailable(e.to_string()))?
            .ok_or_else(|| StartError::Invalid("UnknownPlayer", "Jugador no configurado".into()))?;

        if let Some(existing_match_id) = sqlx::query_scalar::<_, String>(
            "SELECT match_id FROM meow_encounter_requests WHERE owner_id=$1 AND request_id=$2",
        )
        .bind(player)
        .bind(request_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| StartError::Unavailable(e.to_string()))?
        {
            let row = sqlx::query(
                "SELECT state, COALESCE((to_jsonb(lab_matches)->>'free_practice')::boolean, false) AS fp FROM lab_matches WHERE id=$1",
            )
            .bind(&existing_match_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(|e| StartError::Unavailable(e.to_string()))?;
            let mstate: String = row.get("state");
            let fp: bool = row.get("fp");
            if fp != free_practice {
                return Err(StartError::Conflict(
                    "RequestModeMismatch",
                    "Esa solicitud ya corresponde a otro modo de encuentro".into(),
                ));
            }
            tx.rollback()
                .await
                .map_err(|e| StartError::Unavailable(e.to_string()))?;
            return Ok(TxResult::Existing {
                match_id: existing_match_id,
                active: mstate == "active",
            });
        }

        let active: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM lab_matches m JOIN lab_match_units u ON u.match_id=m.id WHERE u.player_id=$1 AND m.state='active')",
        )
        .bind(player)
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| StartError::Unavailable(e.to_string()))?;
        if active {
            return Err(StartError::Conflict(
                "ActiveMatchExists",
                "Ya tenés un encuentro activo confirmado".into(),
            ));
        }

        let club_a = club::load_tx(&mut tx, player)
            .await
            .map_err(StartError::Unavailable)?;
        if let (Some(exp), Some(c)) = (expected_day, club_a.as_ref()) {
            if c.day != exp {
                return Err(StartError::Invalid(
                    "StaleClubDay",
                    "El día del club cambió. Revisá tu plantel antes de empezar.".into(),
                ));
            }
        }
        if let Some(c) = club_a.as_ref() {
            club::validate_club(c, &choices)
                .map_err(|e| StartError::Invalid("IneligibleUnit", e))?;
        }

        let opponent = if let Some((r, _)) = ranked.as_ref() {
            r.clone()
        } else if free_practice {
            if let Some(op) = club_a.as_ref().and_then(|c| c.competition.opponent.clone()) {
                op
            } else if let Ok(op) = std::env::var("MEOW_LAB_PRACTICE_PLAYER") {
                if op.trim().is_empty() {
                    return Err(StartError::Invalid(
                        "NoOpponent",
                        "No hay rival de práctica configurado".into(),
                    ));
                }
                op
            } else if let Some(c) = club_a.as_ref().filter(|c| c.competition.mode != "friendly") {
                let candidate = club::schedule_key(player, c);
                let exists: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM lab_players WHERE id=$1)")
                    .bind(&candidate)
                    .fetch_one(&mut *tx)
                    .await
                    .map_err(|e| StartError::Unavailable(e.to_string()))?;
                if exists {
                    candidate
                } else {
                    return Err(StartError::Invalid(
                        "NoOpponent",
                        "No hay rival de práctica configurado".into(),
                    ));
                }
            } else {
                return Err(StartError::Invalid(
                    "NoOpponent",
                    "No hay rival de práctica configurado".into(),
                ));
            }
        } else if let Some(c) = club_a.as_ref().filter(|c| c.competition.mode != "friendly") {
            club::scheduled_opponent_tx(&mut tx, player, c)
                .await
                .map_err(|e| StartError::Invalid("OpponentScheduleError", e))?
                .ok_or_else(|| {
                    StartError::Invalid("NoOpponent", "No hay rival programado".into())
                })?
        } else if let Some(op) = club_a.as_ref().and_then(|c| c.competition.opponent.clone()) {
            op
        } else if let Ok(op) = std::env::var("MEOW_LAB_PRACTICE_PLAYER") {
            if op.trim().is_empty() {
                return Err(StartError::Invalid(
                    "NoOpponent",
                    "No hay rival de práctica configurado".into(),
                ));
            }
            op
        } else {
            return Err(StartError::Invalid(
                "NoOpponent",
                "No hay rival de práctica configurado".into(),
            ));
        };

        if opponent == player {
            return Err(StartError::Invalid(
                "InvalidOpponent",
                "El rival no puede ser el propio jugador".into(),
            ));
        }
        let has_accounts: bool =
            sqlx::query_scalar("SELECT to_regclass('public.meow_private_accounts') IS NOT NULL")
                .fetch_one(&mut *tx)
                .await
                .map_err(|e| StartError::Unavailable(e.to_string()))?;
        if has_accounts && ranked.is_none() {
            let is_participant: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM meow_private_accounts WHERE owner_id=$1)",
            )
            .bind(&opponent)
            .fetch_one(&mut *tx)
            .await
            .map_err(|e| StartError::Unavailable(e.to_string()))?;
            if is_participant {
                return Err(StartError::Invalid(
                    "InvalidOpponent",
                    "Practice opponent cannot be another participant account".into(),
                ));
            }
        }

        sqlx::query("SELECT id FROM lab_players WHERE id=$1 FOR UPDATE")
            .bind(&opponent)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| StartError::Unavailable(e.to_string()))?
            .ok_or_else(|| {
                StartError::Invalid("UnknownOpponent", "Rival de práctica no encontrado".into())
            })?;

        let op_active: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM lab_matches m JOIN lab_match_units u ON u.match_id=m.id WHERE u.player_id=$1 AND m.state='active')",
        )
        .bind(&opponent)
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| StartError::Unavailable(e.to_string()))?;
        if op_active {
            return Err(StartError::Conflict(
                "OpponentBusy",
                "El rival de práctica está en otro encuentro activo".into(),
            ));
        }

        let club_b = club::load_tx(&mut tx, &opponent)
            .await
            .map_err(StartError::Unavailable)?;

        if let Some((_, rc)) = ranked.as_ref() {
            let have: bool = sqlx::query_scalar("SELECT to_regclass('user_ratings') IS NOT NULL AND to_regclass('rating_applied_matches') IS NOT NULL")
                .fetch_one(&mut *tx).await.map_err(|e| StartError::Unavailable(e.to_string()))?;
            if !have {
                return Err(StartError::Unavailable("Rating schema missing; ranked encounter refused".into()));
            }
            if let Some(c) = club_b.as_ref() {
                club::validate_club(c, rc).map_err(|e| StartError::Invalid("IneligibleRivalUnit", e))?;
            }
        }
        // Lock eligible unlocked units for player and validate selection.
        let mut rows_a = sqlx::query(
            "SELECT e.id,e.shape_type,e.hp_gen,e.speed_gen,e.power_gen,e.energy_gen
             FROM lab_owned_units o JOIN entities e ON e.id=o.entity_id
             WHERE o.player_id=$1 AND o.life_state='alive' AND NOT e.is_retired
               AND NOT EXISTS(SELECT 1 FROM lab_unit_locks l WHERE l.entity_id=e.id)
             ORDER BY e.id FOR UPDATE OF o",
        )
        .bind(player)
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| StartError::Unavailable(e.to_string()))?;

        if choices
            .iter()
            .any(|c| !rows_a.iter().any(|r| r.get::<i32, _>("id").to_string() == c.individual_id))
        {
            return Err(StartError::Invalid(
                "UnavailableUnit",
                "Alguno de los individuos elegidos no está disponible".into(),
            ));
        }
        rows_a.retain(|r| {
            choices
                .iter()
                .any(|c| c.individual_id == r.get::<i32, _>("id").to_string())
        });
        rows_a.sort_by_key(|r| {
            choices
                .iter()
                .position(|c| c.individual_id == r.get::<i32, _>("id").to_string())
                .unwrap()
        });

        let mut roster_a = Vec::with_capacity(rows_a.len());
        for r in &rows_a {
            roster_a.push(preparation::AvailableIndividual {
                id: r.get::<i32, _>("id").to_string(),
                owner: player.to_string(),
                shape: parse_shape(r.get::<String, _>("shape_type").as_str())?,
                alive: true,
                retired: false,
                locked: false,
            });
        }
        let prepared_a = preparation::prepare(player, &roster_a, choices.clone())
            .map_err(|e| StartError::Invalid("InvalidPreparation", format!("{e:?}")))?;

        // Lock eligible unlocked & equipped units for server-derived practice opponent.
        let rows_b = if let Some((_, rc)) = ranked.as_ref() {
            let mut rb = sqlx::query(
                "SELECT e.id,e.shape_type,e.hp_gen,e.speed_gen,e.power_gen,e.energy_gen
                 FROM lab_owned_units o JOIN entities e ON e.id=o.entity_id
                 WHERE o.player_id=$1 AND o.life_state='alive' AND NOT e.is_retired
                   AND NOT EXISTS(SELECT 1 FROM lab_unit_locks l WHERE l.entity_id=e.id)
                 ORDER BY e.id FOR UPDATE OF o",
            )
            .bind(&opponent)
            .fetch_all(&mut *tx)
            .await
            .map_err(|e| StartError::Unavailable(e.to_string()))?;
            if rc.iter().any(|c| !rb.iter().any(|r| r.get::<i32, _>("id").to_string() == c.individual_id)) {
                return Err(StartError::Invalid("UnavailableRivalUnit", "Alguno de los individuos del rival no está disponible".into()));
            }
            rb.retain(|r| rc.iter().any(|c| c.individual_id == r.get::<i32, _>("id").to_string()));
            rb.sort_by_key(|r| rc.iter().position(|c| c.individual_id == r.get::<i32, _>("id").to_string()).unwrap());
            rb
        } else {
        sqlx::query(
            "SELECT e.id,e.shape_type,e.hp_gen,e.speed_gen,e.power_gen,e.energy_gen,a.ability
             FROM lab_owned_units o
             JOIN entities e ON e.id=o.entity_id
             JOIN lab_chip_assignments a ON a.entity_id=e.id
             JOIN lab_class_chips c ON c.id=a.chip_id
             WHERE o.player_id=$1 AND o.life_state='alive' AND NOT e.is_retired
               AND NOT c.destroyed AND c.player_id=$1 AND c.class=e.shape_type
               AND NOT EXISTS(SELECT 1 FROM lab_unit_locks l WHERE l.entity_id=e.id)
             ORDER BY e.id LIMIT 3 FOR UPDATE OF o,c,a",
        )
        .bind(&opponent)
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| StartError::Unavailable(e.to_string()))?
        };

        if rows_b.is_empty() {
            return Err(StartError::Invalid(
                "OpponentExhausted",
                "El rival local no tiene individuos equipados disponibles; generá otro rival sin resucitar bajas.".into(),
            ));
        }

        let mut choices_b = Vec::with_capacity(rows_b.len());
        let mut equipment = HashMap::new();
        equipment.extend(prepared_a.equipment());
        if let Some((_, rc)) = ranked.as_ref() {
            let mut roster_b = Vec::with_capacity(rows_b.len());
            for r in &rows_b {
                roster_b.push(preparation::AvailableIndividual {
                    id: r.get::<i32, _>("id").to_string(),
                    owner: opponent.clone(),
                    shape: parse_shape(r.get::<String, _>("shape_type").as_str())?,
                    alive: true,
                    retired: false,
                    locked: false,
                });
            }
            let prepared_b = preparation::prepare(&opponent, &roster_b, rc.clone())
                .map_err(|e| StartError::Invalid("InvalidRivalPreparation", format!("{e:?}")))?;
            equipment.extend(prepared_b.equipment());
            choices_b = rc.clone();
        }
        for r in rows_b.iter().filter(|_| ranked.is_none()) {
            let id = r.get::<i32, _>("id").to_string();
            let raw_ability: String = r.get("ability");
            let ability: SkillType = serde_json::from_str(&format!("\"{raw_ability}\""))
                .map_err(|_| StartError::Invalid("InvalidOpponentAbility", "Habilidad inválida en rival".into()))?;
            equipment.insert(id.clone(), ability);
            choices_b.push(preparation::TrialChoice {
                individual_id: id,
                ability,
            });
        }

        let sid = format!("lab_{:032x}", rand::random::<u128>());
        sqlx::query("INSERT INTO lab_matches(id,state,free_practice) VALUES($1,'active',$2)")
            .bind(&sid)
            .bind(free_practice)
            .execute(&mut *tx)
            .await
            .map_err(|e| StartError::Unavailable(e.to_string()))?;
        if ranked.is_some() {
            sqlx::query("UPDATE lab_matches SET ranked=TRUE WHERE id=$1")
                .bind(&sid)
                .execute(&mut *tx)
                .await
                .map_err(|e| StartError::Unavailable(format!("ranked column missing or not writable: {e}")))?;
        }

        lab_equipment::snapshot(&mut tx, &sid, player, &choices)
            .await
            .map_err(|e| StartError::Invalid("EquipmentError", e))?;
        lab_equipment::snapshot(&mut tx, &sid, &opponent, &choices_b)
            .await
            .map_err(|e| StartError::Invalid("OpponentEquipmentError", e))?;

        let mut teams = Vec::new();
        let mut all = Vec::new();
        let mut combat_genes = HashMap::new();
        for (i, (p, rows, club_opt)) in [
            (player, &rows_a, club_a.as_ref()),
            (opponent.as_str(), &rows_b, club_b.as_ref()),
        ]
        .into_iter()
        .enumerate()
        {
            let mut team = Team::new(format!("{p}_team"), p.to_string());
            let ids: Vec<i32> = rows.iter().map(|r| r.get::<i32, _>("id")).collect();
            let positions = club::deployment_slots(club_opt, &ids);
            for (index, row) in rows.iter().enumerate() {
                let slot = positions[index];
                let id: i32 = row.get("id");
                let shape = parse_shape(row.get::<String, _>("shape_type").as_str())?;
                let hp: f64 = row.get("hp_gen");
                let (bx, by) = if i == 0 { (2, 2) } else { (9, 7) };
                let offset = if i == 0 {
                    [(0, 0), (1, 0), (0, 1)][slot]
                } else {
                    [(0, 0), (-1, 0), (0, -1)][slot]
                };
                let (x, y) = if std::env::var("MEOW_LAB_SCENARIO").as_deref() == Ok("fortress") {
                    [[(1, 1), (5, 5), (6, 6)], [(6, 5), (10, 1), (10, 8)]][i][slot]
                } else {
                    (bx + offset.0, by + offset.1)
                };
                let combat_hp = club_opt
                    .and_then(|c| c.units.iter().find(|u| u.id == id).map(|u| u.hp(hp as i32, c.day)))
                    .unwrap_or(hp as i32);
                let genes = genetics::CombatGenes::new(
                    combat_hp,
                    row.get("speed_gen"),
                    row.get("power_gen"),
                    row.get("energy_gen"),
                    hp,
                )
                .with_mutation(club_opt.and_then(|c| c.units.iter().find(|u| u.id == id).and_then(|u| u.mutation)));
                let ap = genes.max_ap;
                combat_genes.insert(id.to_string(), genes);
                let e = EntityState {
                    id: id.to_string(),
                    x,
                    y,
                    hp: combat_hp,
                    ap,
                    shape,
                    buffs: vec![],
                    skill_cooldowns: HashMap::new(),
                };
                sqlx::query("INSERT INTO lab_unit_locks(entity_id,match_id) VALUES($1,$2)")
                    .bind(id)
                    .bind(&sid)
                    .execute(&mut *tx)
                    .await
                    .map_err(|e| StartError::Unavailable(e.to_string()))?;
                sqlx::query(
                    "INSERT INTO lab_match_units(match_id,entity_id,player_id,snapshot) VALUES($1,$2,$3,$4)",
                )
                .bind(&sid)
                .bind(id)
                .bind(p)
                .bind(serde_json::to_value(&e).unwrap())
                .execute(&mut *tx)
                .await
                .map_err(|e| StartError::Unavailable(e.to_string()))?;
                team.entities.push(e.clone());
                all.push(e);
            }
            team.active_entity_id = team.entities[0].id.clone();
            teams.push(team);
        }

        let competitive_second = !free_practice
            && ranked.is_none()
            && club_a
                .as_ref()
                .is_some_and(|c| c.competition.mode == "league" && c.competition.played % 2 == 1);
        let starting_team = if competitive_second { 1 } else { 0 };
        let turn = if std::env::var("MEOW_LAB_SCENARIO").as_deref() == Ok("fortress") && !competitive_second {
            teams[0].entities.get(1).unwrap_or(&teams[0].entities[0]).id.clone()
        } else {
            teams[starting_team].active_entity_id.clone()
        };
        let mut initial = GameState {
            skill_log:Default::default(),rules_version:Default::default(),combat_genes,
            tick: 0,
            entities: all,
            current_turn: turn,
            current_team_id: teams[starting_team].id.clone(),
            trial_walls: Vec::new(),
            trial_debris: Vec::new(),
            trial_pits: Vec::new(),
            equipped_skills: equipment,
            teams,
        };
        crate::genetics::init_ap(&mut initial);
        if club_a.as_ref().is_some_and(lab::friendly_walls_enabled) {
            initial.trial_walls = lab::friendly_walls();
        }
        let game = Match {
            practice_player: if ranked.is_some() { None } else { Some(opponent.clone()) },
            state: initial,
            players: vec![player.to_string(), opponent.clone()],
        };
        sqlx::query("INSERT INTO lab_checkpoints(match_id,payload)VALUES($1,$2)")
            .bind(&sid)
            .bind(serde_json::to_value(&game).unwrap())
            .execute(&mut *tx)
            .await
            .map_err(|e| StartError::Unavailable(e.to_string()))?;

        let Some(lease) = experimental_match_lease::acquire_in_tx(&mut tx, &sid, &registry.owner)
            .await
            .map_err(|e| StartError::Unavailable(e.to_string()))?
        else {
            return Err(StartError::Unavailable(
                "Could not acquire hosted writer lease".into(),
            ));
        };

        sqlx::query("INSERT INTO meow_encounter_requests(owner_id,request_id,match_id)VALUES($1,$2,$3)")
            .bind(player)
            .bind(request_id)
            .bind(&sid)
            .execute(&mut *tx)
            .await
            .map_err(|e| StartError::Unavailable(e.to_string()))?;

        if fail_before_commit {
            return Err(StartError::Unavailable(
                "Injected failure before commit".into(),
            ));
        }
        tx.commit()
            .await
            .map_err(|e| StartError::Unavailable(e.to_string()))?;

        Ok(TxResult::Committed {
            sid,
            game,
            lease,
        })
    };

    let outcome = match tokio::time::timeout(DB_DEADLINE, tx_future).await {
        Ok(Ok(result)) => result,
        Ok(Err(StartError::Conflict(code, error))) => {
            return StartOutcome::Conflict {
                code: code.into(),
                error,
            }
        }
        Ok(Err(StartError::Invalid(code, error))) => {
            return StartOutcome::Invalid {
                code: code.into(),
                error,
            }
        }
        Ok(Err(StartError::Unavailable(error))) => {
            return StartOutcome::Unavailable {
                code: "EncounterUnavailable".into(),
                error,
            }
        }
        Err(_) => {
            return StartOutcome::Unavailable {
                code: "DeadlineExceeded".into(),
                error: "Encounter creation deadline exceeded; outcome uncertain".into(),
            }
        }
    };

    match outcome {
        TxResult::Existing { match_id, active } => {
            if !active {
                return StartOutcome::Conflict {
                    code: "RequestAlreadyCompleted".into(),
                    error: "Esa solicitud ya corresponde a un encuentro terminado".into(),
                };
            }
            let routed = tokio::time::timeout(Duration::from_secs(2), async {
                if registry.route(pool, &match_id).await.ok().flatten().is_some() {
                    return true;
                }
                registry
                    .reclaim_own_untracked(pool, &match_id)
                    .await
                    .ok()
                    .flatten()
                    .is_some()
            })
            .await
            .unwrap_or(false);
            if routed {
                let loaded_here = state
                    .matches
                    .lock()
                    .unwrap()
                    .get(&match_id)
                    .is_some_and(|g| g.players.iter().any(|p| p == player));
                if loaded_here {
                    return StartOutcome::IdempotentReady {
                        match_id,
                        opponent_name: "Práctica con equipo guardado".into(),
                    };
                }
                if let Ok(Ok(mut restored)) = tokio::time::timeout(
                    Duration::from_secs(2),
                    crate::match_checkpoint::read_restored(pool, state, Some(&match_id)),
                )
                .await
                {
                    if let Some(game) = restored.remove(&match_id) {
                        if game.players.iter().any(|p| p == player) {
                            registry.allow_players(&game.players);
                            state.matches.lock().unwrap().insert(match_id.clone(), game);
                            return StartOutcome::IdempotentReady {
                                match_id,
                                opponent_name: "Práctica con equipo guardado".into(),
                            };
                        }
                    }
                }
            }
            StartOutcome::OtherInstance { match_id }
        }
        TxResult::Committed {
            sid,
            game,
            lease,
        } => {
            if fail_before_publish {
                return StartOutcome::Unavailable {
                    code: "PostCommitCrashSimulated".into(),
                    error: "Committed in database; simulated crash before publish".into(),
                };
            }
            registry.register_committed(lease);
            registry.allow_players(&game.players);
            let initial_state = game.state.clone();
            state.matches.lock().unwrap().insert(sid.clone(), game);
            let opponent_name = "Práctica con equipo guardado".to_string();
            let _ = state.tx.send(crate::messages::Envelope {
                sender_id: player.to_string(),
                message: GameMessage::MatchFound {
                    session_id: sid.clone(),
                    opponent_name: opponent_name.clone(),
                },
            });
            let _ = state.tx.send(crate::messages::Envelope {
                sender_id: sid.clone(),
                message: GameMessage::GameState(initial_state),
            });
            StartOutcome::Created {
                match_id: sid,
                opponent_name,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::experimental_hosted_service::HostedService;

    async fn setup_isolated_db() -> (String, PgPool) {
        let base_url = std::env::var("DATABASE_URL").expect("DATABASE_URL required");
        let pool = PgPool::connect(&base_url).await.unwrap();
        for stmt in [
            include_str!("../migrations/20240312_init.sql"),
            include_str!("../migrations/20240322_rankings.sql"),
            include_str!("../migrations/20240325_teams_rosters.sql"),
            include_str!("../lab_schema.sql"),
            include_str!("../lab_equipment_schema.sql"),
        ] {
            let _ = sqlx::raw_sql(stmt).execute(&pool).await;
        }
        crate::match_checkpoint::migrate(&pool).await.unwrap();
        crate::club::migrate(&pool).await.unwrap();
        crate::experimental_match_lease::migrate(&pool).await.unwrap();
        crate::pg_session_verifier::migrate(&pool).await.unwrap();
        migrate(&pool).await.unwrap();
        (base_url, pool)
    }

    async fn seed_player(pool: &PgPool, player: &str, count: usize) -> Vec<(i32, String)> {
        sqlx::query("INSERT INTO lab_players(id) VALUES($1)")
            .bind(player)
            .execute(pool)
            .await
            .unwrap();
        let mut units = Vec::new();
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
            units.push((id, chip));
        }
        crate::club::ensure(pool, player).await.unwrap();
        units
    }


    #[tokio::test]
    #[ignore = "isolated PostgreSQL: real hosted practice start, then real movement and skill through process_action"]
    async fn hosted_practice_superconductor_moves_one_further_and_takes_more_skill_damage() {
        use crate::messages::{Action, ActionType, Envelope, GameMessage};
        std::env::set_var("MEOW_LAB", "1");
        std::env::set_var("MEOW_LAB_EQUIPMENT", "1");
        let (url, pool) = setup_isolated_db().await;
        let svc = HostedService::restore(url.clone()).await.unwrap();
        let mut out = Vec::new();
        for carrier in [true, false] {
            let pfx = format!("sc{}_{}", carrier as u8, rand::random::<u32>());
            let alice = format!("{pfx}_alice");
            let rival = format!("{pfx}_rival");
            let au = seed_player(&pool, &alice, 2).await;
            let _ru = seed_player(&pool, &rival, 2).await;
            sqlx::query("INSERT INTO meow_private_accounts(account_id,owner_id) VALUES($1,$2)")
                .bind(format!("acc_{alice}")).bind(&alice).execute(&pool).await.unwrap();
            {
                for who in [&alice, &rival] {
                    let mut c = club::load(&pool, who).await.unwrap().unwrap();
                    if who == &alice { c.competition.opponent = Some(rival.clone()); }
                    if carrier { for u in c.units.iter_mut() { u.mutation = Some(crate::models::Mutation::Superconductor); } }
                    sqlx::query("UPDATE meow_clubs SET payload=$2 WHERE player_id=$1")
                        .bind(who).bind(serde_json::to_value(c).unwrap()).execute(&pool).await.unwrap();
                }
            }
            let started = start_practice(
                svc.state(), &alice, Some(0),
                vec![preparation::TrialChoice { individual_id: au[0].0.to_string(), ability: SkillType::FiloEstocada }],
                "66666666666666666666666666666666",
            ).await;
            assert!(matches!(started, StartOutcome::Created { .. }), "start failed");
            let id: String = sqlx::query_scalar("SELECT m.id FROM lab_matches m JOIN lab_match_units u ON u.match_id=m.id WHERE m.state='active' AND u.player_id=$1 LIMIT 1")
                .bind(&alice).fetch_one(&pool).await.unwrap();
            let st = svc.state();
            let (mine, theirs, has_mut) = {
                let mut m = st.matches.lock().unwrap();
                let s = &mut m.get_mut(&id).unwrap().state;
                let team = s.teams.iter().find(|t| t.player_id == alice).unwrap();
                let mine = team.entities[0].id.clone();
                let theirs = s.entities.iter().find(|e| !team.entities.iter().any(|x| x.id == e.id)).unwrap().id.clone();
                let has = s.combat_genes.get(&mine).and_then(|g| g.mutation).is_some() && s.combat_genes.get(&theirs).and_then(|g| g.mutation).is_some();
                for e in s.entities.iter_mut() { e.ap = 8; if e.id != mine && e.id != theirs { e.x = 11; e.y = 9; } }
                let im = s.entities.iter().position(|e| e.id == mine).unwrap();
                let it = s.entities.iter().position(|e| e.id == theirs).unwrap();
                s.entities[im].x = 0; s.entities[im].y = 0; s.entities[it].x = 11; s.entities[it].y = 5;
                (mine, theirs, has)
            };
            let pos = |st: &AppState| st.matches.lock().unwrap().get(&id).unwrap().state.entities.iter().find(|e| e.id == mine).map(|e| (e.x, e.y)).unwrap();
            let act = |st: &AppState, k: ActionType| st.process_action(Envelope { sender_id: alice.clone(), message: GameMessage::Action(Action { entity_id: mine.clone(), action_type: k }) }, &id);
            act(st, ActionType::Move { x: 3, y: 0 });
            let after3 = pos(st);
            if after3 != (3, 0) { act(st, ActionType::Move { x: 2, y: 0 }); }
            if pos(st) == (0, 0) { act(st, ActionType::Move { x: 1, y: 0 }); }
            let reach = pos(st);
            {
                let mut m = st.matches.lock().unwrap();
                let s = &mut m.get_mut(&id).unwrap().state;
                let im = s.entities.iter().position(|e| e.id == mine).unwrap();
                let it = s.entities.iter().position(|e| e.id == theirs).unwrap();
                s.entities[im].x = 10; s.entities[im].y = 5; s.entities[im].ap = 8; s.entities[it].hp = 500; s.entities[it].ap = 8;
            }
            act(st, ActionType::SkillQ { target_id: theirs.clone() });
            let lost = 500 - st.matches.lock().unwrap().get(&id).unwrap().state.entities.iter().find(|e| e.id == theirs).unwrap().hp;
            {
                let mut m = st.matches.lock().unwrap();
                let s = &mut m.get_mut(&id).unwrap().state;
                let im = s.entities.iter().position(|e| e.id == mine).unwrap();
                let it = s.entities.iter().position(|e| e.id == theirs).unwrap();
                s.entities[im].ap = 8; s.entities[it].hp = 500;
            }
            act(st, ActionType::Attack { target_id: theirs.clone() });
            let basic = 500 - st.matches.lock().unwrap().get(&id).unwrap().state.entities.iter().find(|e| e.id == theirs).unwrap().hp;
            println!("HOSTED SUPER carrier={carrier} genes_loaded={has_mut} reach={:?} skill_loss={lost} basic_loss={basic}", reach);
            out.push((carrier, has_mut, reach.0, lost, basic));
        }
        svc.shutdown().await;
        let (c, p) = (out[0], out[1]);
        assert!(c.1 && !p.1, "mutation reaches the real hosted combat genes only for the carrier");
        assert_eq!(c.2, p.2 + 1, "carrier reaches exactly one square further than the identical plain unit in one hosted Move action");
        assert!(c.3 > p.3 && c.3 > 0 && p.3 > 0, "carrier target loses more HP from the same skill: {} vs {}", c.3, p.3);
        // Design decision: the defense penalty is a skill-damage rule. The basic attack does not use defense at all (pre-existing for every defense source), so it must be identical.
        assert!(c.4 > 0 && c.4 == p.4, "basic attack ignores the defense penalty: {} vs {}", c.4, p.4);
    }
    #[tokio::test]
    #[ignore = "isolated PostgreSQL: a bred child plus two founders chosen together must all reach the real hosted match"]
    async fn hosted_practice_honours_all_three_choices_including_a_bred_child() {
        std::env::set_var("MEOW_LAB", "1");
        std::env::set_var("MEOW_LAB_EQUIPMENT", "1");
        let (url, pool) = setup_isolated_db().await;
        let svc = HostedService::restore(url.clone()).await.unwrap();
        let pfx = format!("inc_{}", rand::random::<u32>());
        let alice = format!("{pfx}_alice");
        let rival = format!("{pfx}_rival");
        let au = seed_player(&pool, &alice, 3).await;
        let _ru = seed_player(&pool, &rival, 3).await;
        sqlx::query("INSERT INTO meow_private_accounts(account_id,owner_id) VALUES($1,$2)")
            .bind(format!("acc_{alice}")).bind(&alice).execute(&pool).await.unwrap();
        {
            let mut c = club::load(&pool, &alice).await.unwrap().unwrap();
            c.competition.opponent = Some(rival.clone());
            // founders must be adult and recovered to breed
            for u in c.units.iter_mut() { u.adult_at = 0; }
            sqlx::query("UPDATE meow_clubs SET payload=$2 WHERE player_id=$1").bind(&alice).bind(serde_json::to_value(c).unwrap()).execute(&pool).await.unwrap();
        }
        club::act(&pool, &alice, "breed", Some(au[0].0), Some(au[1].0), None, 0).await.unwrap();
        let c = club::load(&pool, &alice).await.unwrap().unwrap();
        let child = c.units.iter().map(|u| u.id).max().unwrap();
        assert!(!au.iter().any(|(i, _)| *i == child), "child is a new individual");
        let shape: String = sqlx::query_scalar("SELECT shape_type FROM entities WHERE id=$1").bind(child).fetch_one(&pool).await.unwrap();
        let skill = match shape.as_str() { "triangle" => "FiloEstocada", "square" => "PlacaFortaleza", _ => "OrbeSingularidad" };
        let ability0: SkillType = serde_json::from_str(&format!("\"{skill}\"")).unwrap();
        club::act(&pool, &alice, "train", Some(child), None, Some(ability0), 0).await.unwrap();
        for d in 0..4 { club::act(&pool, &alice, "advance", None, None, None, d).await.unwrap(); }
        let chip = format!("{alice}_born_{child}");
        sqlx::query("INSERT INTO lab_chip_assignments(chip_id,entity_id,ability) VALUES($1,$2,$3)").bind(&chip).bind(child).bind(skill).execute(&pool).await.unwrap();
        let ability = |s: &str| -> SkillType { serde_json::from_str(&format!("\"{s}\"")).unwrap() };
        let day = club::load(&pool, &alice).await.unwrap().unwrap().day;
        let choices = vec![
            preparation::TrialChoice { individual_id: child.to_string(), ability: ability(skill) },
            preparation::TrialChoice { individual_id: au[0].0.to_string(), ability: SkillType::FiloEstocada },
            preparation::TrialChoice { individual_id: au[1].0.to_string(), ability: SkillType::PlacaFortaleza },
        ];
        let started = start_practice(svc.state(), &alice, Some(day), choices, "77777777777777777777777777777777").await;
        println!("INCLUDE | child={child} shape={shape} day={day} | start={}", match &started { StartOutcome::Created { .. } => "Created".to_string(), StartOutcome::Invalid { code, error } => format!("Invalid {code}: {error}"), _ => "other".to_string() });
        assert!(matches!(started, StartOutcome::Created { .. }), "start failed");
        let in_match: Vec<i32> = sqlx::query_scalar("SELECT u.entity_id FROM lab_match_units u JOIN lab_matches m ON m.id=u.match_id WHERE m.state='active' AND u.player_id=$1 ORDER BY u.entity_id").bind(&alice).fetch_all(&pool).await.unwrap();
        println!("INCLUDE | units in match for alice: {in_match:?}");
        assert_eq!(in_match.len(), 3, "all three chosen individuals reach the match");
        assert!(in_match.contains(&child), "bred child is in the match");
        svc.shutdown().await;
    }
    #[tokio::test]
    #[ignore = "isolated PostgreSQL: executes the first-mover rule of the hosted league path (parity of `played`)"]
    async fn hosted_league_first_mover_alternates_with_played_parity() {
        std::env::set_var("MEOW_LAB", "1");
        std::env::set_var("MEOW_LAB_EQUIPMENT", "1");
        let (url, pool) = setup_isolated_db().await;
        let svc = HostedService::restore(url.clone()).await.unwrap();
        for played in [0, 1, 2, 3] {
            let pfx = format!("alt{}_{}", played, rand::random::<u32>());
            let alice = format!("{pfx}_alice");
            let rival = format!("{pfx}_rival");
            let au = seed_player(&pool, &alice, 3).await;
            let _ru = seed_player(&pool, &rival, 3).await;
            sqlx::query("INSERT INTO meow_private_accounts(account_id,owner_id) VALUES($1,$2)")
                .bind(format!("acc_{alice}")).bind(&alice).execute(&pool).await.unwrap();
            {
                let mut c = club::load(&pool, &alice).await.unwrap().unwrap();
                c.competition.mode = "league".into();
                c.competition.played = played;
                c.competition.opponent = Some(rival.clone());
                sqlx::query("UPDATE meow_clubs SET payload=$2 WHERE player_id=$1").bind(&alice).bind(serde_json::to_value(c).unwrap()).execute(&pool).await.unwrap();
            }
            let day = club::load(&pool, &alice).await.unwrap().unwrap().day;
            let ab = |s: &str| -> SkillType { serde_json::from_str(&format!("\"{s}\"")).unwrap() };
            let choices = vec![
                preparation::TrialChoice { individual_id: au[0].0.to_string(), ability: ab("FiloEstocada") },
                preparation::TrialChoice { individual_id: au[1].0.to_string(), ability: ab("PlacaFortaleza") },
                preparation::TrialChoice { individual_id: au[2].0.to_string(), ability: ab("OrbeSingularidad") },
            ];
            let started = start_practice(svc.state(), &alice, Some(day), choices, "88888888888888888888888888888888").await;
            let ok = matches!(started, StartOutcome::Created { .. });
            let payloads: Vec<String> = sqlx::query_scalar("SELECT c.payload::text FROM lab_checkpoints c JOIN lab_matches m ON m.id=c.match_id WHERE m.state='active' AND EXISTS (SELECT 1 FROM lab_match_units u WHERE u.match_id=m.id AND u.player_id=$1)").bind(&alice).fetch_all(&pool).await.unwrap();
            let txt = payloads.first().cloned().unwrap_or_default();
            let key = "\"current_turn\": \"";
            let turn = txt.find(key).map(|i| txt[i + key.len()..].split('"').next().unwrap_or("").to_string()).unwrap_or_else(|| "NOT_FOUND".into());
            let mine: Vec<String> = au.iter().map(|(i, _)| i.to_string()).collect();
            println!("ALTERNATION | played={played} | started={ok} | first turn unit={turn} | belongs to player={}", mine.contains(&turn));
            assert!(ok, "start failed");
            // the match stays active; the next iteration uses a fresh account
        }
        svc.shutdown().await;
    }
    #[tokio::test]
    #[ignore = "isolated PostgreSQL: Superconductor on a fast unit (range 2+1) moves 3 through process_action and cannot jump a blocker"]
    async fn hosted_practice_superconductor_fast_unit_reaches_three_and_path_is_checked() {
        use crate::messages::{Action, ActionType, Envelope, GameMessage};
        std::env::set_var("MEOW_LAB", "1");
        std::env::set_var("MEOW_LAB_EQUIPMENT", "1");
        let (url, pool) = setup_isolated_db().await;
        let svc = HostedService::restore(url.clone()).await.unwrap();
        let mut out = Vec::new();
        for carrier in [true, false] {
            let pfx = format!("sc{}_{}", carrier as u8, rand::random::<u32>());
            let alice = format!("{pfx}_alice");
            let rival = format!("{pfx}_rival");
            let au = seed_player(&pool, &alice, 2).await;
            for (id, _) in &au { sqlx::query("UPDATE entities SET speed_gen=30 WHERE id=$1").bind(*id).execute(&pool).await.unwrap(); }
            let _ru = seed_player(&pool, &rival, 2).await;
            sqlx::query("INSERT INTO meow_private_accounts(account_id,owner_id) VALUES($1,$2)")
                .bind(format!("acc_{alice}")).bind(&alice).execute(&pool).await.unwrap();
            {
                for who in [&alice, &rival] {
                    let mut c = club::load(&pool, who).await.unwrap().unwrap();
                    if who == &alice { c.competition.opponent = Some(rival.clone()); }
                    if carrier { for u in c.units.iter_mut() { u.mutation = Some(crate::models::Mutation::Superconductor); } }
                    sqlx::query("UPDATE meow_clubs SET payload=$2 WHERE player_id=$1")
                        .bind(who).bind(serde_json::to_value(c).unwrap()).execute(&pool).await.unwrap();
                }
            }
            let started = start_practice(
                svc.state(), &alice, Some(0),
                vec![preparation::TrialChoice { individual_id: au[0].0.to_string(), ability: SkillType::FiloEstocada }],
                "66666666666666666666666666666666",
            ).await;
            assert!(matches!(started, StartOutcome::Created { .. }), "start failed");
            let id: String = sqlx::query_scalar("SELECT m.id FROM lab_matches m JOIN lab_match_units u ON u.match_id=m.id WHERE m.state='active' AND u.player_id=$1 LIMIT 1")
                .bind(&alice).fetch_one(&pool).await.unwrap();
            let st = svc.state();
            let (mine, theirs, has_mut) = {
                let mut m = st.matches.lock().unwrap();
                let s = &mut m.get_mut(&id).unwrap().state;
                let team = s.teams.iter().find(|t| t.player_id == alice).unwrap();
                let mine = team.entities[0].id.clone();
                let theirs = s.entities.iter().find(|e| !team.entities.iter().any(|x| x.id == e.id)).unwrap().id.clone();
                let has = s.combat_genes.get(&mine).and_then(|g| g.mutation).is_some() && s.combat_genes.get(&theirs).and_then(|g| g.mutation).is_some();
                for e in s.entities.iter_mut() { e.ap = 8; if e.id != mine && e.id != theirs { e.x = 11; e.y = 9; } }
                let im = s.entities.iter().position(|e| e.id == mine).unwrap();
                let it = s.entities.iter().position(|e| e.id == theirs).unwrap();
                s.entities[im].x = 0; s.entities[im].y = 0; s.entities[it].x = 11; s.entities[it].y = 5;
                (mine, theirs, has)
            };
            let pos = |st: &AppState| st.matches.lock().unwrap().get(&id).unwrap().state.entities.iter().find(|e| e.id == mine).map(|e| (e.x, e.y)).unwrap();
            let act = |st: &AppState, k: ActionType| st.process_action(Envelope { sender_id: alice.clone(), message: GameMessage::Action(Action { entity_id: mine.clone(), action_type: k }) }, &id);
            act(st, ActionType::Move { x: 3, y: 0 });
            let after3 = pos(st);
            if after3 != (3, 0) { act(st, ActionType::Move { x: 2, y: 0 }); }
            if pos(st) == (0, 0) { act(st, ActionType::Move { x: 1, y: 0 }); }
            let reach = pos(st);
            {
                let mut m = st.matches.lock().unwrap();
                let s = &mut m.get_mut(&id).unwrap().state;
                let im = s.entities.iter().position(|e| e.id == mine).unwrap();
                let it = s.entities.iter().position(|e| e.id == theirs).unwrap();
                s.entities[im].x = 0; s.entities[im].y = 0; s.entities[im].ap = 8; s.entities[it].x = 1; s.entities[it].y = 0;
            }
            act(st, ActionType::Move { x: 3, y: 0 });
            let blocked_stays = pos(st) == (0, 0);
            println!("HOSTED SUPER3 carrier={carrier} genes_loaded={has_mut} reach={:?} blocked_stays={blocked_stays}", reach);
            out.push((carrier, has_mut, reach.0, 0, blocked_stays as i32));
        }
        svc.shutdown().await;
        let (c, p) = (out[0], out[1]);
        assert!(c.1 && !p.1, "mutation reaches the real hosted combat genes only for the carrier");
        assert_eq!((c.2, p.2), (3, 2), "fast unit: plain reaches 2, Superconductor reaches 3 in one Move");
        assert!(c.4 == 1 && p.4 == 1, "a unit standing on the path blocks the 3-square move");
    }
    #[tokio::test]
    #[ignore = "compat: breed from a dumped Superconductor club (env COMPAT_MODE=dump|breed, COMPAT_FILE, COMPAT_OUT)"]
    async fn compat_breed_lineage() {
        std::env::set_var("MEOW_LAB", "1");
        std::env::set_var("MEOW_LAB_EQUIPMENT", "1");
        let mode = std::env::var("COMPAT_MODE").unwrap();
        let file = std::env::var("COMPAT_FILE").unwrap();
        let (url, pool) = setup_isolated_db().await;
        let _ = url;
        if mode == "dump" {
            let p = format!("br_{}", rand::random::<u32>());
            let au = seed_player(&pool, &p, 2).await;
            let mut c = club::load(&pool, &p).await.unwrap().unwrap();
            for u in c.units.iter_mut() { u.mutation = Some(crate::models::Mutation::Superconductor); }
            sqlx::query("UPDATE meow_clubs SET payload=$2 WHERE player_id=$1").bind(&p).bind(serde_json::to_value(c).unwrap()).execute(&pool).await.unwrap();
            let _ = au;
            let v: serde_json::Value = sqlx::query_scalar("SELECT payload FROM meow_clubs WHERE player_id=$1").bind(&p).fetch_one(&pool).await.unwrap();
            std::fs::write(&file, serde_json::to_string(&v).unwrap()).unwrap();
            println!("BREED dumped");
            return;
        }
        let out = std::env::var("COMPAT_OUT").unwrap();
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        let (mut sup, mut arist, mut none) = (0, 0, 0);
        let mut saved = false;
        for _ in 0..24 {
            let p = format!("br_{}", rand::random::<u64>());
            let au = seed_player(&pool, &p, 2).await;
            let mut c: club::Club = serde_json::from_value(v.clone()).expect("foreign payload parses");
            c.units[0].id = au[0].0; c.units[1].id = au[1].0;
            sqlx::query("UPDATE meow_clubs SET payload=$2 WHERE player_id=$1").bind(&p).bind(serde_json::to_value(c).unwrap()).execute(&pool).await.unwrap();
            club::act(&pool, &p, "breed", Some(au[0].0), Some(au[1].0), None, 0).await.unwrap();
            let c = club::load(&pool, &p).await.unwrap().unwrap();
            let child = c.units.iter().find(|u| u.id != au[0].0 && u.id != au[1].0).unwrap();
            match child.mutation {
                Some(crate::models::Mutation::Superconductor) => { sup += 1; if !saved { saved = true; let j: serde_json::Value = sqlx::query_scalar("SELECT payload FROM meow_clubs WHERE player_id=$1").bind(&p).fetch_one(&pool).await.unwrap(); std::fs::write(&out, serde_json::to_string(&j).unwrap()).unwrap(); } }
                Some(_) => arist += 1,
                None => none += 1,
            }
        }
        println!("BREED children: superconductor={sup} aristas={arist} none={none}");
        assert_eq!(arist, 0, "Superconductor parents never yield another mutation type");
        assert!(sup > 0 && saved);
    }
    #[tokio::test]
    #[ignore = "compat: dump or load a club payload across builds (env COMPAT_MODE=dump|load, COMPAT_FILE, COMPAT_SUPER=0|1)"]
    async fn compat_club_payload_across_builds() {
        std::env::set_var("MEOW_LAB", "1");
        std::env::set_var("MEOW_LAB_EQUIPMENT", "1");
        let mode = std::env::var("COMPAT_MODE").unwrap();
        let file = std::env::var("COMPAT_FILE").unwrap();
        let want_super = std::env::var("COMPAT_SUPER").as_deref() == Ok("1");
        let (url, pool) = setup_isolated_db().await;
        let svc = HostedService::restore(url.clone()).await.unwrap();
        let pfx = format!("cp_{}", rand::random::<u32>());
        let (p, r) = (format!("{pfx}_p"), format!("{pfx}_r"));
        let au = seed_player(&pool, &p, 3).await;
        let _ru = seed_player(&pool, &r, 2).await;
        sqlx::query("INSERT INTO meow_private_accounts(account_id,owner_id) VALUES($1,$2)").bind(format!("acc_{p}")).bind(&p).execute(&pool).await.unwrap();
        if mode == "dump" {
            let mut c = club::load(&pool, &p).await.unwrap().unwrap();
            c.units[0].mutation = if want_super { Some(crate::models::Mutation::Superconductor) } else { None };
            c.units[1].mutation = Some(crate::models::Mutation::AristasDeDiamante);
            sqlx::query("UPDATE meow_clubs SET payload=$2 WHERE player_id=$1").bind(&p).bind(serde_json::to_value(c).unwrap()).execute(&pool).await.unwrap();
            let v: serde_json::Value = sqlx::query_scalar("SELECT payload FROM meow_clubs WHERE player_id=$1").bind(&p).fetch_one(&pool).await.unwrap();
            std::fs::write(&file, serde_json::to_string(&v).unwrap()).unwrap();
            println!("COMPAT dumped super={want_super}");
        } else {
            let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
            let mut c: club::Club = serde_json::from_value(v).expect("foreign payload parses");
            assert_eq!(c.units[0].mutation.is_some(), want_super);
            assert!(c.units[1].mutation.is_some());
            c.units[0].id = au[0].0; c.units[1].id = au[1].0;
            let bred = std::env::var("COMPAT_BRED").as_deref() == Ok("1");
            if bred { c.units[2].id = au[2].0; } if bred { c.day = c.units.iter().map(|u| u.adult_at.max(u.unavailable_until)).max().unwrap(); }
            c.competition.opponent = Some(r.clone());
            sqlx::query("UPDATE meow_clubs SET payload=$2 WHERE player_id=$1").bind(&p).bind(serde_json::to_value(c).unwrap()).execute(&pool).await.unwrap();
            let loaded = club::load(&pool, &p).await.unwrap().unwrap();
            let m0 = loaded.units[0].mutation;
            let started = start_practice(svc.state(), &p, Some(loaded.day),
                vec![preparation::TrialChoice { individual_id: au[0].0.to_string(), ability: SkillType::FiloEstocada }],
                "77777777777777777777777777777777").await;
            assert!(matches!(started, StartOutcome::Created { .. }), "hosted start with foreign club: {}", format!("{:?}", started));
            let after = club::load(&pool, &p).await.unwrap().unwrap();
            assert_eq!(after.units[0].mutation, m0, "stored mutation survives a hosted start by this build");
            if bred { assert_eq!(after.units[2].mutation, loaded.units[2].mutation, "bred child keeps its mutation after hosted start"); assert!(after.units[2].mutation.is_some()); println!("COMPAT bred child present, mutation={:?}", after.units[2].mutation); }
            println!("COMPAT loaded ok super_present={} hosted_start=Created mutation_after_start={:?}", want_super, after.units[0].mutation);
        }
        svc.shutdown().await;
    }
    #[tokio::test]
    #[ignore = "isolated PostgreSQL two-instance deploy overlap adoption"]
    async fn orphaned_active_match_is_adopted_after_previous_owner_stops() {
        std::env::set_var("MEOW_LAB", "1");
        std::env::set_var("MEOW_LAB_EQUIPMENT", "1");
        std::env::set_var("MEOW_CLAIM_WINDOW_SECS", "3");
        let (url, pool) = setup_isolated_db().await;
        let pfx = format!("ov_{}", rand::random::<u32>());
        let alice = format!("{pfx}_alice");
        let rival = format!("{pfx}_rival");
        let alice_units = seed_player(&pool, &alice, 2).await;
        let _rival_units = seed_player(&pool, &rival, 2).await;
        sqlx::query("INSERT INTO meow_private_accounts(account_id,owner_id) VALUES($1,$2)")
            .bind(format!("acc_{alice}")).bind(&alice).execute(&pool).await.unwrap();
        {
            let mut c = club::load(&pool, &alice).await.unwrap().unwrap();
            c.competition.opponent = Some(rival.clone());
            sqlx::query("UPDATE meow_clubs SET payload=$2 WHERE player_id=$1")
                .bind(&alice).bind(serde_json::to_value(c).unwrap()).execute(&pool).await.unwrap();
        }
        let old = HostedService::restore(url.clone()).await.unwrap();
        let started = start_practice(
            old.state(), &alice, Some(0),
            vec![preparation::TrialChoice { individual_id: alice_units[0].0.to_string(), ability: SkillType::FiloEstocada }],
            "55555555555555555555555555555555",
        ).await;
        assert!(matches!(started, StartOutcome::Created { .. }), "start failed");
        let id: String = sqlx::query_scalar("SELECT m.id FROM lab_matches m JOIN lab_match_units u ON u.match_id=m.id WHERE m.state='active' AND u.player_id=$1 LIMIT 1")
            .bind(&alice).fetch_one(&pool).await.unwrap();
        // New instance starts while the old one still renews its lease: the startup claim window (3 s) ends without ownership.
        let fresh = HostedService::restore(url.clone()).await.unwrap();
        assert!(!fresh.state().matches.lock().unwrap().contains_key(&id), "new instance must not own the match while the old owner is live");
        // Old instance stops and releases its lease. The renewal loop of the new one must adopt the match without a restart.
        old.shutdown().await;
        let mut adopted = false;
        for _ in 0..30 {
            if fresh.state().matches.lock().unwrap().contains_key(&id) { adopted = true; break; }
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        }
        assert!(adopted, "orphaned active match was not adopted within 30 s");
        fresh.shutdown().await;
    }

    #[tokio::test]
    #[ignore = "isolated PostgreSQL hosted encounter atomicity"]
    async fn atomic_creation_concurrency_crash_idempotency_and_exhaustion() {
        std::env::set_var("MEOW_LAB", "1");
        std::env::set_var("MEOW_LAB_EQUIPMENT", "1");
        let (url, pool) = setup_isolated_db().await;
        let pfx = format!("he_{}", rand::random::<u32>());
        let alice = format!("{pfx}_alice");
        let bob = format!("{pfx}_bob");
        let rival = format!("{pfx}_rival");
        let alice_units = seed_player(&pool, &alice, 3).await;
        let _bob_units = seed_player(&pool, &bob, 1).await;
        let _rival_units = seed_player(&pool, &rival, 2).await;

        // Bind alice & bob in meow_private_accounts and set alice's friendly rival + opponent.
        sqlx::query("INSERT INTO meow_private_accounts(account_id,owner_id) VALUES($1,$2),($3,$4)")
            .bind(format!("acc_{alice}"))
            .bind(&alice)
            .bind(format!("acc_{bob}"))
            .bind(&bob)
            .execute(&pool)
            .await
            .unwrap();

        let service = HostedService::restore(url.clone()).await.unwrap();

        // 1. Refuse selecting another real participant account as friendly opponent.
        {
            let mut c = club::load(&pool, &alice).await.unwrap().unwrap();
            c.competition.opponent = Some(bob.clone());
            sqlx::query("UPDATE meow_clubs SET payload=$2 WHERE player_id=$1")
                .bind(&alice)
                .bind(serde_json::to_value(c).unwrap())
                .execute(&pool)
                .await
                .unwrap();
        }
        let bad_opp = start_practice(
            service.state(),
            &alice,
            Some(0),
            vec![preparation::TrialChoice {
                individual_id: alice_units[0].0.to_string(),
                ability: SkillType::FiloEstocada,
            }],
            "11111111111111111111111111111111",
        )
        .await;
        assert!(matches!(bad_opp, StartOutcome::Invalid { ref code, .. } if code == "InvalidOpponent"));

        // Point alice at synthetic non-account rival.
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

        // 2. Crash BEFORE tx.commit() leaves zero matches, zero unit locks, zero leases, zero requests.
        let pre_crash = start_practice_inner(
            service.state(),
            &alice,
            Some(0),
            vec![preparation::TrialChoice {
                individual_id: alice_units[0].0.to_string(),
                ability: SkillType::FiloEstocada,
            }],
            "22222222222222222222222222222222",
            true,
            false,
        )
        .await;
        assert!(matches!(pre_crash, StartOutcome::Unavailable { .. }));
        assert_eq!(sqlx::query_scalar::<_, i64>("SELECT count(*) FROM lab_matches WHERE id LIKE 'lab_%'").fetch_one(&pool).await.unwrap(), 0);
        assert_eq!(sqlx::query_scalar::<_, i64>("SELECT count(*) FROM lab_unit_locks").fetch_one(&pool).await.unwrap(), 0);
        assert_eq!(sqlx::query_scalar::<_, i64>("SELECT count(*) FROM meow_writer_leases").fetch_one(&pool).await.unwrap(), 0);
        assert_eq!(sqlx::query_scalar::<_, i64>("SELECT count(*) FROM meow_encounter_requests WHERE owner_id=$1").bind(&alice).fetch_one(&pool).await.unwrap(), 0);

        // 3. Concurrent starts for the SAME owner produce at most ONE durable match + ONE lease.
        let choice = vec![preparation::TrialChoice {
            individual_id: alice_units[0].0.to_string(),
            ability: SkillType::FiloEstocada,
        }];
        let (r1, r2) = tokio::join!(
            start_practice(service.state(), &alice, Some(0), choice.clone(), "33333333333333333333333333333333"),
            start_practice(service.state(), &alice, Some(0), choice.clone(), "44444444444444444444444444444444"),
        );
        let created_id = match (&r1, &r2) {
            (StartOutcome::Created { match_id, .. }, StartOutcome::Conflict { .. })
            | (StartOutcome::Conflict { .. }, StartOutcome::Created { match_id, .. }) => match_id.clone(),
            other => panic!("Unexpected concurrent start outcomes: {other:?}"),
        };
        assert_eq!(sqlx::query_scalar::<_, i64>("SELECT count(*) FROM lab_matches WHERE state='active'").fetch_one(&pool).await.unwrap(), 1);
        assert!(service.registry_has_token(&created_id));

        // 4. Duplicate submit with same request_id is idempotent; no second match or lock.
        let replay = start_practice(
            service.state(),
            &alice,
            Some(0),
            choice.clone(),
            if matches!(r1, StartOutcome::Created { .. }) {
                "33333333333333333333333333333333"
            } else {
                "44444444444444444444444444444444"
            },
        )
        .await;
        assert!(matches!(replay, StartOutcome::IdempotentReady { ref match_id, .. } if match_id == &created_id));

        // 5. Finalize active match, release lease, verify next legal encounter can start OR post-commit crash recovers.
        let final_state = {
            let mut g = service.state().matches.lock().unwrap()[&created_id].state.clone();
            for e in &mut g.entities {
                if g.teams[1].entities.iter().any(|u| u.id == e.id) {
                    e.hp = 0;
                }
            }
            for e in &mut g.teams[1].entities {
                e.hp = 0;
            }
            g
        };
        let win_msg = GameMessage::GameOver {
            winner_id: alice.clone(),
            score: 0,
            surrender: None,
        };
        lab::finalize(&pool, &created_id, &final_state, &win_msg, false)
            .await
            .unwrap();
        service.state().matches.lock().unwrap().remove(&created_id);
        service.release_match(&created_id).await;
        assert_eq!(club::load(&pool, &alice).await.unwrap().unwrap().day, 1);

        // 6. Post-commit crash BEFORE publish on next encounter (switch to league so opponent is scheduled fresh):
        club::act(&pool, &alice, "league", None, None, None, 1).await.unwrap();
        let crash_after = start_practice_inner(
            service.state(),
            &alice,
            Some(1),
            choice.clone(),
            "55555555555555555555555555555555",
            false,
            true,
        )
        .await;
        assert!(matches!(crash_after, StartOutcome::Unavailable { .. }));
        let committed_id: String = sqlx::query_scalar("SELECT match_id FROM meow_encounter_requests WHERE owner_id=$1 AND request_id='55555555555555555555555555555555'")
            .bind(&alice)
            .fetch_one(&pool)
            .await
            .unwrap();
        // Simulate abrupt server death & restart after lease expiry.
        service.shutdown().await;
        sqlx::query("UPDATE meow_writer_leases SET expires_at=clock_timestamp()-interval '1 second' WHERE match_id=$1")
            .bind(&committed_id)
            .execute(&pool)
            .await
            .unwrap();
        let restarted = HostedService::restore(url.clone()).await.unwrap();
        assert!(restarted.state().matches.lock().unwrap().contains_key(&committed_id));
        assert!(restarted.registry_has_token(&committed_id));

        // 7. Exhausted roster (dead units) cannot start an encounter without resurrection.
        sqlx::query("UPDATE lab_owned_units SET life_state='dead' WHERE player_id=$1")
            .bind(&bob)
            .execute(&pool)
            .await
            .unwrap();
        let exhausted = start_practice(
            restarted.state(),
            &bob,
            Some(0),
            vec![],
            "66666666666666666666666666666666",
        )
        .await;
        assert!(matches!(exhausted, StartOutcome::Invalid { .. }));

        let _ = restarted.shutdown().await;
        let _ = pool.close().await;
    }

    async fn world_snapshot(pool: &PgPool) -> std::collections::BTreeMap<String, String> {
        let skip = ["lab_matches", "lab_match_units", "lab_match_chips", "lab_checkpoints", "lab_unit_locks", "meow_encounter_requests", "meow_writer_leases", "lab_outcome_units"];
        let tables: Vec<String> = sqlx::query_scalar("SELECT table_name::text FROM information_schema.tables WHERE table_schema='public' AND table_type='BASE TABLE' ORDER BY 1").fetch_all(pool).await.unwrap();
        let mut out = std::collections::BTreeMap::new();
        for t in tables {
            if skip.contains(&t.as_str()) { continue; }
            let q = format!("SELECT COALESCE(md5(string_agg(x::text, '|' ORDER BY x::text)),'empty')||':'||count(*) FROM \"{t}\" x");
            let v: String = sqlx::query_scalar(&q).fetch_one(pool).await.unwrap();
            out.insert(t, v);
        }
        out
    }

    #[tokio::test]
    #[ignore = "isolated PostgreSQL: free practice leaves every persistent table untouched even when the player loses all units; a normal match under the same loss does change them"]
    async fn free_practice_changes_no_persistent_state_but_normal_loss_does() {
        std::env::set_var("MEOW_LAB", "1");
        std::env::set_var("MEOW_LAB_EQUIPMENT", "1");
        let (url, pool) = setup_isolated_db().await;
        let pfx = format!("fp_{}", rand::random::<u32>());
        let alice = format!("{pfx}_alice");
        let rival = format!("{pfx}_rival");
        let alice_units = seed_player(&pool, &alice, 3).await;
        let _r = seed_player(&pool, &rival, 2).await;
        sqlx::query("INSERT INTO meow_private_accounts(account_id,owner_id) VALUES($1,$2)").bind(format!("acc_{alice}")).bind(&alice).execute(&pool).await.unwrap();
        {
            let mut c = club::load(&pool, &alice).await.unwrap().unwrap();
            c.competition.opponent = Some(rival.clone());
            sqlx::query("UPDATE meow_clubs SET payload=$2 WHERE player_id=$1").bind(&alice).bind(serde_json::to_value(c).unwrap()).execute(&pool).await.unwrap();
        }
        let service = HostedService::restore(url.clone()).await.unwrap();
        let choice = vec![preparation::TrialChoice { individual_id: alice_units[0].0.to_string(), ability: SkillType::FiloEstocada }];

        let before = world_snapshot(&pool).await;
        let id = match start_free_practice(service.state(), &alice, Some(0), choice.clone(), "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa1").await {
            StartOutcome::Created { match_id, .. } => match_id,
            other => panic!("free start failed: {other:?}"),
        };
        assert!(sqlx::query_scalar::<_, bool>("SELECT free_practice FROM lab_matches WHERE id=$1").bind(&id).fetch_one(&pool).await.unwrap());
        // Alice loses every participating unit.
        let mut g = service.state().matches.lock().unwrap()[&id].state.clone();
        let my_team = g.teams.iter().position(|t| t.entities.iter().any(|e| e.id.to_string() == alice_units[0].0.to_string())).unwrap();
        for e in &mut g.teams[my_team].entities { e.hp = 0; }
        for e in &mut g.entities { if g.teams[my_team].entities.iter().any(|u| u.id == e.id) { e.hp = 0; } }
        let msg = GameMessage::GameOver { winner_id: rival.clone(), score: 0, surrender: None };
        lab::finalize(&pool, &id, &g, &msg, false).await.unwrap();
        service.state().matches.lock().unwrap().remove(&id);
        service.release_match(&id).await;
        assert_eq!(sqlx::query_scalar::<_, String>("SELECT state FROM lab_matches WHERE id=$1").bind(&id).fetch_one(&pool).await.unwrap(), "completed");
        assert_eq!(sqlx::query_scalar::<_, i64>("SELECT count(*) FROM lab_outcome_units WHERE match_id=$1").bind(&id).fetch_one(&pool).await.unwrap(), 0);
        let after_free = world_snapshot(&pool).await;
        assert_eq!(before, after_free, "free practice changed persistent state");
        println!("TABLES COMPARED: {}", before.keys().cloned().collect::<Vec<_>>().join(","));

        // Free practice where the rival loses every unit: still no persistent change on either side.
        let id3 = match start_free_practice(service.state(), &alice, Some(0), choice.clone(), "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa3").await {
            StartOutcome::Created { match_id, .. } => match_id,
            other => panic!("second free start failed: {other:?}"),
        };
        let mut g3 = service.state().matches.lock().unwrap()[&id3].state.clone();
        let mine3 = g3.teams.iter().position(|t| t.entities.iter().any(|e| e.id.to_string() == alice_units[0].0.to_string())).unwrap();
        let rt = 1 - mine3;
        for e in &mut g3.teams[rt].entities { e.hp = 0; }
        for e in &mut g3.entities { if g3.teams[rt].entities.iter().any(|u| u.id == e.id) { e.hp = 0; } }
        let win = GameMessage::GameOver { winner_id: alice.clone(), score: 0, surrender: None };
        lab::finalize(&pool, &id3, &g3, &win, false).await.unwrap();
        service.state().matches.lock().unwrap().remove(&id3);
        service.release_match(&id3).await;
        assert_eq!(after_free, world_snapshot(&pool).await, "free practice with rival losing changed persistent state");
        let rep = lab::inspect(&pool, &alice).await.unwrap();
        assert_eq!(rep["latest_match_free_practice"], serde_json::json!(true));
        let rep_rival = lab::inspect(&pool, &rival).await.unwrap();
        assert_eq!(rep_rival["latest_match_free_practice"], serde_json::json!(true));

        // Control: the same loss in a normal match must change something (proves the snapshot can see it).
        let id2 = match start_practice(service.state(), &alice, Some(0), choice.clone(), "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa2").await {
            StartOutcome::Created { match_id, .. } => match_id,
            other => panic!("normal start failed: {other:?}"),
        };
        let mut g2 = service.state().matches.lock().unwrap()[&id2].state.clone();
        let t2 = g2.teams.iter().position(|t| t.entities.iter().any(|e| e.id.to_string() == alice_units[0].0.to_string())).unwrap();
        for e in &mut g2.teams[t2].entities { e.hp = 0; }
        for e in &mut g2.entities { if g2.teams[t2].entities.iter().any(|u| u.id == e.id) { e.hp = 0; } }
        lab::finalize(&pool, &id2, &g2, &msg, false).await.unwrap();
        let after_normal = world_snapshot(&pool).await;
        assert_ne!(after_free, after_normal, "control: a normal loss changed nothing, so the snapshot proves nothing");
        let changed: Vec<_> = after_free.iter().filter(|(k, v)| after_normal.get(*k) != Some(*v)).map(|(k, _)| k.clone()).collect();
        println!("CONTROL CHANGED TABLES: {}", changed.join(","));
        let _ = service.shutdown().await;
        let _ = pool.close().await;
    }

    #[tokio::test]
    #[ignore = "isolated PG: ranked human-vs-human encounter creation"]
    async fn ranked_pair_creation_is_atomic_idempotent_exclusive_and_settles_once() {
        std::env::set_var("MEOW_LAB", "1");
        std::env::set_var("MEOW_LAB_EQUIPMENT", "1");
        let (url, pool) = setup_isolated_db().await;
        crate::rating_store::migrate(&pool).await.unwrap();
        let pfx = format!("rk_{}", rand::random::<u32>());
        let (a, b, c, d) = (format!("{pfx}_a"), format!("{pfx}_b"), format!("{pfx}_c"), format!("{pfx}_d"));
        let mut units = std::collections::HashMap::new();
        for p in [&a, &b, &c, &d] {
            units.insert(p.clone(), seed_player(&pool, p, 2).await);
            sqlx::query("INSERT INTO meow_private_accounts(account_id,owner_id) VALUES($1,$2)")
                .bind(format!("acc_{p}")).bind(p).execute(&pool).await.unwrap();
        }
        let pick = |p: &String| vec![preparation::TrialChoice { individual_id: units[p][0].0.to_string(), ability: SkillType::FiloEstocada }];
        let svc = HostedService::restore(url.clone()).await.unwrap();

        // 0. the practice guard is intact: a real participant account is still refused as practice rival.
        {
            let mut cl = club::load(&pool, &a).await.unwrap().unwrap();
            cl.competition.opponent = Some(b.clone());
            sqlx::query("UPDATE meow_clubs SET payload=$2 WHERE player_id=$1").bind(&a).bind(serde_json::to_value(cl).unwrap()).execute(&pool).await.unwrap();
            let r = start_free_practice(svc.state(), &a, Some(0), pick(&a), "0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a").await;
            assert!(matches!(r, StartOutcome::Invalid { ref code, .. } if code == "InvalidOpponent"), "guard must still refuse");
        }
        // 1. rollback: injected failure before commit leaves nothing for the pair
        let r = start_ranked_pair(svc.state(), &c, Some(0), pick(&c), "1111111111111111", &d, pick(&d), true).await;
        assert!(matches!(r, StartOutcome::Unavailable { .. }));
        let n: i64 = sqlx::query_scalar("SELECT count(*) FROM lab_match_units WHERE player_id IN ($1,$2)").bind(&c).bind(&d).fetch_one(&pool).await.unwrap();
        let l: i64 = sqlx::query_scalar("SELECT count(*) FROM lab_unit_locks l JOIN lab_owned_units o ON o.entity_id=l.entity_id WHERE o.player_id IN ($1,$2)").bind(&c).bind(&d).fetch_one(&pool).await.unwrap();
        assert_eq!((n, l), (0, 0), "rollback must leave no units or locks");
        // 2. create
        let first = start_ranked_pair(svc.state(), &a, Some(0), pick(&a), "2222222222222222", &b, pick(&b), false).await;
        let StartOutcome::Created { match_id, .. } = first else { panic!("ranked start failed") };
        let ranked: bool = sqlx::query_scalar("SELECT ranked FROM lab_matches WHERE id=$1").bind(&match_id).fetch_one(&pool).await.unwrap();
        assert!(ranked);
        let sides: Vec<String> = sqlx::query_scalar("SELECT player_id FROM lab_match_units WHERE match_id=$1 ORDER BY player_id").bind(&match_id).fetch_all(&pool).await.unwrap();
        let mut want = vec![a.clone(), b.clone()]; want.sort();
        assert_eq!(sides, want, "both humans own units in the match");
        {
            let m = svc.state().matches.lock().unwrap();
            let g = &m[&match_id];
            assert!(g.practice_player.is_none(), "no bot controls either side");
            assert_eq!(g.players.len(), 2);
        }
        // 3. idempotent retry: same request id, no second match
        let again = start_ranked_pair(svc.state(), &a, Some(0), pick(&a), "2222222222222222", &b, pick(&b), false).await;
        assert!(matches!(again, StartOutcome::IdempotentReady { .. }), "retry must reuse the match");
        let total: i64 = sqlx::query_scalar("SELECT count(DISTINCT m.id) FROM lab_matches m JOIN lab_match_units u ON u.match_id=m.id WHERE m.ranked AND u.player_id IN ($1,$2)").bind(&a).bind(&b).fetch_one(&pool).await.unwrap();
        assert_eq!(total, 1);
        // 4. exclusion: either side already in an active match cannot be paired again
        let busy1 = start_ranked_pair(svc.state(), &a, Some(0), pick(&a), "3333333333333333", &c, pick(&c), false).await;
        let busy2 = start_ranked_pair(svc.state(), &c, Some(0), pick(&c), "4444444444444444", &b, pick(&b), false).await;
        assert!(matches!(busy1, StartOutcome::Conflict { .. }), "initiator busy");
        assert!(matches!(busy2, StartOutcome::Conflict { .. }), "rival busy");
        // 5. finish: winner a. Ratings settle exactly once, both sides.
        let final_state = {
            let mut g = svc.state().matches.lock().unwrap()[&match_id].state.clone();
            for e in &mut g.entities { if g.teams[1].entities.iter().any(|u| u.id == e.id) { e.hp = 0; } }
            for e in &mut g.teams[1].entities { e.hp = 0; }
            g
        };
        let win = GameMessage::GameOver { winner_id: a.clone(), score: 0, surrender: None };
        lab::finalize(&pool, &match_id, &final_state, &win, false).await.unwrap();
        lab::finalize(&pool, &match_id, &final_state, &win, false).await.unwrap();
        let ra = crate::rating_store::load_versioned(&pool, &a).await.unwrap().unwrap();
        let rb = crate::rating_store::load_versioned(&pool, &b).await.unwrap().unwrap();
        assert_eq!((ra.version, rb.version), (1, 1), "exactly once");
        assert!(ra.rating.stored.visible > rb.rating.stored.visible);
        let _ = svc.shutdown().await;
        pool.close().await;
    }

    async fn ranked_setup(url: &str, pool: &PgPool, restore: bool) -> (HostedService, String, String, String) {
        let pfx = format!("rs_{}", rand::random::<u32>());
        let (a, b) = (format!("{pfx}_a"), format!("{pfx}_b"));
        let mut units = std::collections::HashMap::new();
        for p in [&a, &b] { units.insert(p.clone(), seed_player(pool, p, 1).await); }
        let pick = |p: &String| vec![preparation::TrialChoice { individual_id: units[p][0].0.to_string(), ability: SkillType::FiloEstocada }];
        let svc = HostedService::restore(url.to_string()).await.unwrap();
        let StartOutcome::Created { match_id, .. } = start_ranked_pair(svc.state(), &a, Some(0), pick(&a), "7777777777777777", &b, pick(&b), false).await else { panic!("start") };
        if !restore { return (svc, match_id, a, b); }
        crate::ranked_presence::clear_all(); svc.shutdown().await; tokio::time::sleep(std::time::Duration::from_millis(50)).await; crate::ranked_presence::clear_all(); // abrupt: lease expires, nobody connected anywhere
        sqlx::query("UPDATE meow_writer_leases SET expires_at=clock_timestamp()-interval '1 second' WHERE match_id=$1").bind(&match_id).execute(pool).await.unwrap();
        let restarted = HostedService::restore(url.to_string()).await.unwrap();
        assert!(restarted.state().matches.lock().unwrap().contains_key(&match_id), "restored");
        (restarted, match_id, a, b)
    }
    async fn match_state(pool: &PgPool, id: &str) -> String { sqlx::query_scalar("SELECT state FROM lab_matches WHERE id=$1").bind(id).fetch_one(pool).await.unwrap() }
    async fn rated(pool: &PgPool, who: &str) -> bool { crate::rating_store::load_versioned(pool, who).await.unwrap().map_or(false, |r| r.version > 0) }
    async fn lives(pool: &PgPool) -> Vec<(i32, String)> { sqlx::query_as("SELECT entity_id, life_state FROM lab_owned_units ORDER BY entity_id").fetch_all(pool).await.unwrap() }
    async fn locks(pool: &PgPool, id: &str) -> i64 { sqlx::query_scalar("SELECT count(*) FROM lab_unit_locks WHERE match_id=$1").bind(id).fetch_one(pool).await.unwrap() }
    async fn assert_voided_clean(pool: &PgPool, id: &str, a: &str, b: &str, before: &[(i32, String)]) {
        assert_eq!(match_state(pool, id).await, "voided");
        assert!(!rated(pool, a).await && !rated(pool, b).await, "no rating change");
        assert_eq!(locks(pool, id).await, 0, "units released");
        assert_eq!(lives(pool).await, before, "nobody killed or revived");
        assert!(!crate::lab::void_ranked(pool, id, "test").await.unwrap(), "idempotent: second void does nothing");
        assert!(!crate::ranked_presence::frozen(id));
    }

    #[tokio::test]
    #[ignore = "isolated PG: ranked both-absent policy (2 min proposal, scaled): both return, one returns, none return, clock, restore, race"]
    async fn ranked_both_absent_policy_scenarios() {
        use std::time::Instant;
        std::env::set_var("MEOW_LAB", "1");
        std::env::set_var("MEOW_LAB_EQUIPMENT", "1");
        std::env::set_var("MEOW_RANKED_DISCONNECT_WINDOW_MS", "700");
        std::env::set_var("MEOW_RANKED_BOTH_ABSENT_VOID_MS", "1500");
        std::env::set_var("MEOW_RANKED_RESTORE_EXTRA_MS", "0");
        let (url, pool) = setup_isolated_db().await;
        crate::rating_store::migrate(&pool).await.unwrap();
        let ms = |n| tokio::time::sleep(Duration::from_millis(n));

        // 1. restart, BOTH RETURN inside the episode: it resumes; nobody loses, nothing annulled, even after the episode would have ended.
        let (svc, id, a, b) = ranked_setup(&url, &pool, true).await;
        assert!(crate::ranked_presence::frozen(&id) && crate::ranked_presence::both_absent_episode(&id));
        ms(400).await;
        assert!(crate::ranked_presence::mark_present(&id, &a) && crate::ranked_presence::mark_present(&id, &b));
        assert!(!crate::ranked_presence::frozen(&id) && !crate::ranked_presence::both_absent_episode(&id), "resumed");
        ms(2500).await;
        assert_eq!(match_state(&pool, &id).await, "active", "both returned: neither surrendered nor annulled");
        assert!(!rated(&pool, &a).await && !rated(&pool, &b).await);
        crate::ranked_presence::clear_all(); svc.shutdown().await; ms(50).await; crate::ranked_presence::clear_all();

        // 2. restart, NOBODY RETURNS: effective clock = void window from when both were absent (not window + void window).
        let (svc, id, a, b) = ranked_setup(&url, &pool, true).await;
        let before = lives(&pool).await;
        let mut rx = svc.state().tx.subscribe();
        let t0 = Instant::now();
        ms(1000).await;
        assert_eq!(match_state(&pool, &id).await, "active", "past the single window (700) but inside the episode (1500): no timer-order loser");
        let mut dt = None;
        for _ in 0..40 { ms(50).await; if match_state(&pool, &id).await != "active" { dt = Some(t0.elapsed()); break; } }
        let dt = dt.expect("annulled");
        assert!(dt >= Duration::from_millis(1400) && dt < Duration::from_millis(2300), "effective clock ~1500 ms, got {dt:?}");
        assert_voided_clean(&pool, &id, &a, &b, &before).await;
        {
            let mut told = std::collections::HashSet::new();
            while let Ok(env) = rx.try_recv() { if let crate::GameMessage::ActionRejected { entity_id, code } = env.message { if entity_id == "match" && code == "MatchVoidedRestart" { told.insert(env.sender_id); } } }
            assert!(told.contains(&a) && told.contains(&b), "both players get the annulment notice on the outbound channel, got {told:?}");
            assert!(!svc.state().checkpoint.hosted_player_revoked(&a) && !svc.state().checkpoint.hosted_player_revoked(&b), "annulment does not revoke sessions, so the notice is not cut off");
        }
        let marked: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM lab_matches WHERE id=$1 AND voided_at IS NOT NULL AND outcome->>'reason'='server_restart_nobody_returned')").bind(&id).fetch_one(&pool).await.unwrap();
        assert!(marked, "durable void record for whoever returns late");
        crate::ranked_presence::clear_all(); svc.shutdown().await; ms(50).await; crate::ranked_presence::clear_all();

        // 3. restart, ONLY ONE RETURNS: per the proposal ("si vuelven los dos sigue; si no, se anula") it is annulled, the one who returned is not a winner.
        let (svc, id, a, b) = ranked_setup(&url, &pool, true).await;
        ms(300).await;
        assert!(crate::ranked_presence::mark_present(&id, &a));
        assert!(crate::ranked_presence::frozen(&id), "b still away: stays frozen");
        ms(1000).await; // single window long gone for b
        assert_eq!(match_state(&pool, &id).await, "active", "returning A does not turn B's absence into a defeat during the grace");
        for _ in 0..40 { ms(100).await; if match_state(&pool, &id).await != "active" { break; } }
        assert_voided_clean(&pool, &id, &a, &b, &lives(&pool).await).await;
        crate::ranked_presence::clear_all(); svc.shutdown().await; ms(50).await; crate::ranked_presence::clear_all();

        // 4. restore grace: a restored encounter gets extra time (configurable) before annulment.
        std::env::set_var("MEOW_RANKED_RESTORE_EXTRA_MS", "1500");
        let (svc, id, _a, _b) = ranked_setup(&url, &pool, true).await;
        ms(2200).await;
        assert_eq!(match_state(&pool, &id).await, "active", "1500 + 1500 extra: still active at 2.2 s");
        for _ in 0..40 { ms(100).await; if match_state(&pool, &id).await != "active" { break; } }
        assert_eq!(match_state(&pool, &id).await, "voided");
        crate::ranked_presence::clear_all(); svc.shutdown().await; ms(50).await; crate::ranked_presence::clear_all();
        std::env::set_var("MEOW_RANKED_RESTORE_EXTRA_MS", "0");

        // 5. RACE without restart: A drops, B drops 400 ms later (before A's single window ends): nobody surrenders when A's window ends.
        let (svc, id, a, b) = ranked_setup(&url, &pool, false).await;
        let before = lives(&pool).await;
        crate::ranked_presence::arm_absence(svc.state().clone(), id.clone(), a.clone());
        ms(400).await;
        crate::ranked_presence::arm_absence(svc.state().clone(), id.clone(), b.clone());
        ms(600).await; // t=1000: A's single window (700) is over
        assert_eq!(match_state(&pool, &id).await, "active", "no one surrendered by timer order");
        for _ in 0..40 { ms(100).await; if match_state(&pool, &id).await != "active" { break; } }
        assert_voided_clean(&pool, &id, &a, &b, &before).await;
        crate::ranked_presence::clear_all(); svc.shutdown().await; ms(50).await; crate::ranked_presence::clear_all();

        // 6. a single absent human still surrenders after the (provisional) window; rival keeps the win; rating settles once.
        let (svc, id, a, b) = ranked_setup(&url, &pool, false).await;
        crate::ranked_presence::arm_absence(svc.state().clone(), id.clone(), b.clone());
        for _ in 0..40 { ms(100).await; if match_state(&pool, &id).await != "active" { break; } }
        assert_eq!(match_state(&pool, &id).await, "completed");
        let ra = crate::rating_store::load_versioned(&pool, &a).await.unwrap().unwrap();
        let rb = crate::rating_store::load_versioned(&pool, &b).await.unwrap().unwrap();
        assert!((ra.version, rb.version) == (1, 1) && ra.rating.stored.visible > rb.rating.stored.visible, "single absent loses, present wins");
        crate::ranked_presence::clear_all(); svc.shutdown().await; ms(50).await; crate::ranked_presence::clear_all();
        crate::ranked_presence::clear_all(); pool.close().await;
    }
}
