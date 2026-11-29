use serde::{Deserialize, Serialize};

pub use crate::skills::Buff;
pub use crate::skills::EntityState;
pub use crate::skills::GameState;
pub use crate::skills::ShapeType;

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Envelope {
    pub sender_id: String,
    pub message: GameMessage,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(tag = "type", content = "payload")]
pub enum GameMessage {
    Action(Action),
    TurnAction { match_id: String, expected_tick: u64, action: Action },
    ActionRejected {entity_id:String, code:String},
    WallConsequence{x:i32,y:i32,hp:i32,cause:String},
    TerrainConsequence {entity_id:String,terrain:String,x:i32,y:i32,cause:String},
    Surrender,
    LabInspect,
    SaveLineup{expected_day:i32,choices:Vec<crate::preparation::TrialChoice>},
    ClubAction{#[serde(default)]deployment_order:Option<Vec<i32>>,expected_day:i32,action:String,first:Option<i32>,second:Option<i32>,ability:Option<crate::skills::SkillType>},
    LabEquip{entity_id:i32,chip_id:Option<String>,ability:Option<crate::skills::SkillType>},
    PracticeJoin{loadout:[crate::skills::SkillType;3],#[serde(default)]order:Option<[u8;3]>},
    LabPractice{choices:Vec<crate::preparation::TrialChoice>},
    TrialJoin {choices:Vec<crate::preparation::TrialChoice>},
    LabReport(serde_json::Value),
    GameState(GameState),
    #[serde(rename = "matchmaking_join")]
    MatchmakingJoin {
        mode: String,
        tier: Option<u8>,
        #[serde(default)]
        loadout: Option<[crate::skills::SkillType; 3]>,
        #[serde(default)]
        order: Option<[u8;3]>,
    },
    #[serde(rename = "matchmaking_leave")]
    MatchmakingLeave,
    #[serde(rename = "match_found")]
    MatchFound {
        session_id: String,
        opponent_name: String,
    },
    MatchDraw {score:i32},
    GameOver {
        winner_id: String,
        score: i32,
        #[serde(skip_serializing_if = "Option::is_none")]
        surrender: Option<SurrenderOutcome>,
    },
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Action {
    pub entity_id: String,
    pub action_type: ActionType,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(tag = "kind", content = "data")]
pub enum ActionType {
    Move { x: i32, y: i32 },
    Attack { target_id: String },
    AttackTerrain{x:i32,y:i32},
    EndTurn,
    SkillQ { target_id: String },
    SkillE { target_id: String },
}


/// A match-local receipt, not a claim that the roster or economy is integrated.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct SurrenderOutcome {
    pub player_id: String,
    pub survivors: Vec<String>,
    pub casualties: Vec<String>,
    pub reward_penalty_pending_balance: bool,
    pub roster_persisted: bool,
}
