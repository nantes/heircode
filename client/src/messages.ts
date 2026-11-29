export type SkillType = "FiloEstocada" | "FiloTorbellino" | "PlacaFortaleza" | "PlacaPulso" | "OrbeSingularidad" | "OrbeTeleport";
export type ShapeType = "Triangle" | "Square" | "Circle";

export interface EntityState {
  id: string;
  x: number;
  y: number;
  hp: number;
  ap: number;
  shape: ShapeType;
  buffs?: Buff[];
  skill_cooldowns?: Record<string, number>;
}

export interface Buff {
  DefenseUp?: number;
}

export interface Team {
  id: string;
  player_id: string;
  entities: EntityState[];
  active_entity_id: string;
}

export interface SynergyBonuses {
  damage_bonus: number;
  defense_bonus: number;
  speed_bonus: number;
  ap_bonus: number;
}

export interface GameState {
  combat_genes?:Record<string,{max_hp:number;power_percent:number;max_ap:number;move_range:number;mutation?:string|null;hp_gen:number;speed_gen:number;power_gen:number;energy_gen:number}>;
  tick: number;
  entities: EntityState[];
  current_turn: string;
  teams?: Team[];
  current_team_id?: string;
  equipped_skills?: Record<string,SkillType>;
  trial_pits?:[number,number][];
  trial_walls?:{x:number;y:number;hp:number}[];
  trial_debris?:[number,number][];
}

export type ActionType =
  | { kind: "Move"; data: { x: number; y: number } }
  | {kind:"AttackTerrain";data:{x:number;y:number}}
  | { kind: "Attack"; data: { target_id: string } }
  | { kind: "EndTurn"; data: null }
  | { kind: "SkillQ"; data: { target_id: string } }
  | { kind: "SkillE"; data: { target_id: string } };

export interface Action {
  entity_id: string;
  action_type: ActionType;
}

export type GameMessage =
  | {type:"ExtractionReport";payload:{round:number;open:boolean;extracted:Record<string,EntityState>;receipt:null|{reason:string;units:{id:string;classification:string;final_hp:number}[]};error:string|null}}
  | { type: "Action"; payload: Action }
  | { type: "TurnAction"; payload: { match_id: string; expected_tick: number; action: Action } }
  | { type:"ActionRejected"; payload:{entity_id:string;code:string} }
  | {type:"WallConsequence";payload:{x:number;y:number;hp:number;cause:string}}
  | { type:"TerrainConsequence"; payload:{entity_id:string;terrain:string;x:number;y:number;cause:string} }
  | {type:"MatchDraw";payload:{score:number}}
  | { type: "Surrender"; payload: null }
  | { type: "LabInspect"; payload: null }
  | {type:"PracticeJoin";payload:{loadout:[SkillType,SkillType,SkillType];order?:[number,number,number]}}
  | { type:"TrialJoin"; payload:{choices:{individual_id:string;ability:SkillType}[]} }
  | {type:"LabPractice";payload:{choices:{individual_id:string;ability:SkillType}[]}}
  | {type:"SaveLineup";payload:{expected_day:number;choices:{individual_id:string;ability:SkillType}[]}}
  | {type:"ClubAction";payload:{deployment_order?:number[];expected_day:number;action:string;first:number|null;second:number|null;ability:SkillType|null}}
  | {type:"LabEquip";payload:{entity_id:number;chip_id:string|null;ability:SkillType|null}}
  | { type: "LabReport"; payload: {last_ranked?:boolean;club?:{deployment?:number[];saved_lineup?:{individual_id:string;ability:SkillType}[]|null;friendly_walls?:boolean;day:number;competition:{mode:string;division:number;season:number;played:number;points:number;wins:number;losses:number;cup_round:number;cups:number;opponent:string|null;table?:LeagueTableView;championship?:ChampionshipView;champ_log?:string[]};units:{id:number;born:number;adult_at:number;dies_at:number;unavailable_until:number;fatigue_until:number;training:boolean;condition:number;learned:SkillType[];formation:number;mutation?:string}[];journal:string[]}|null;practice_available?:boolean;equipment_mode?:boolean;last_units?:{entity_id:number;initial:EntityState;final:EntityState;ability:SkillType|null}[];last_skill_events?:{tick:number;caster_id:string;skill:SkillType;target_id:string;changes:{entity_id:string;hp_before:number;hp_after:number;buffs_before?:{DefenseUp?:number}[];buffs_after?:{DefenseUp?:number}[];from:[number,number];to:[number,number]}[]}[];last_equipment?:{entity_id:number;chip_id:string;ability:SkillType;destroyed:boolean}[];equipment_error?:string;chips?:{id:string;class:string;destroyed:boolean;entity_id:number|null;ability:SkillType|null}[];error?: string; player?: string; units?: {id:number;shape:string;life:string;power_percent?:number;move_range?:number;genes?:{hp_gen:number;speed_gen:number;power_gen:number;energy_gen:number};generation?:number;parent_a_id?:number|null;parent_b_id?:number|null;combat_hp?:number;combat_ap?:number;retired?:boolean;locked?:boolean}[];last?: {id:string;outcome:{message:{type?:string;payload:{winner_id:string;surrender?:unknown}}}};active_matches?:number} }
  | { type: "GameState"; payload: GameState }
  | { type: "matchmaking_join"; payload: { mode: string; loadout?: [SkillType,SkillType,SkillType];order?:[number,number,number] } }
  | { type: "matchmaking_leave"; payload: null }
  | {
      type: "match_found";
      payload: { session_id: string; opponent_name: string };
    }
  | { type: "GameOver"; payload: { winner_id: string; score: number; surrender?: {player_id: string; survivors: string[]; casualties: string[]; reward_penalty_pending_balance: boolean; roster_persisted: boolean} } };

export interface Envelope {
  sender_id: string;
  message: GameMessage;
}


export type LeagueRowView={name:string;bot:boolean;points:number;wins:number;draws:number;losses:number};
export type LeagueTableView={tier:string;season:number;round:number;rows:LeagueRowView[];standing:string[];next?:string;history:{season:number;tier:string;rank:number;points:number;outcome:string}[]};

export type ChampionshipView={season:number;round:number;rounds:{a:{name:string;tier:string};b:{name:string;tier:string};winner:string|null}[][];champion:string|null};
