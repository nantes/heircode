-- Teams table: stores teams in matches with their unit IDs
CREATE TABLE teams (
    id SERIAL PRIMARY KEY,
    match_id TEXT NOT NULL,
    player_id TEXT NOT NULL,
    is_bot BOOLEAN NOT NULL DEFAULT FALSE,
    created_at TIMESTAMP WITH TIME ZONE DEFAULT CURRENT_TIMESTAMP
);

CREATE INDEX idx_teams_match_id ON teams(match_id);
CREATE INDEX idx_teams_player_id ON teams(player_id);

-- Team entities: stores which entities belong to each team
CREATE TABLE team_entities (
    id SERIAL PRIMARY KEY,
    team_id INTEGER NOT NULL REFERENCES teams(id) ON DELETE CASCADE,
    entity_id TEXT NOT NULL,
    slot INTEGER NOT NULL DEFAULT 0,
    is_active BOOLEAN NOT NULL DEFAULT FALSE,
    created_at TIMESTAMP WITH TIME ZONE DEFAULT CURRENT_TIMESTAMP
);

CREATE INDEX idx_team_entities_team_id ON team_entities(team_id);
CREATE INDEX idx_team_entities_entity_id ON team_entities(entity_id);

-- Rosters table: stores player-owned unit rosters
CREATE TABLE rosters (
    id SERIAL PRIMARY KEY,
    player_id TEXT NOT NULL,
    entity_id TEXT NOT NULL,
    slot INTEGER NOT NULL DEFAULT 0,
    is_active BOOLEAN NOT NULL DEFAULT FALSE,
    acquired_at TIMESTAMP WITH TIME ZONE DEFAULT CURRENT_TIMESTAMP
);

CREATE INDEX idx_rosters_player_id ON rosters(player_id);
CREATE INDEX idx_rosters_entity_id ON rosters(entity_id);
CREATE UNIQUE INDEX idx_rosters_player_entity ON rosters(player_id, entity_id);

-- Team synergies: stores calculated synergy bonuses for teams
CREATE TABLE team_synergies (
    id SERIAL PRIMARY KEY,
    team_id INTEGER NOT NULL REFERENCES teams(id) ON DELETE CASCADE,
    synergy_type TEXT NOT NULL,
    bonus_value INTEGER NOT NULL DEFAULT 0,
    calculated_at TIMESTAMP WITH TIME ZONE DEFAULT CURRENT_TIMESTAMP
);

CREATE INDEX idx_team_synergies_team_id ON team_synergies(team_id);

