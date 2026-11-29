-- Isolated laboratory schema. Does not convert or erase legacy roster rows.
CREATE TABLE IF NOT EXISTS lab_players (id TEXT PRIMARY KEY);
CREATE TABLE IF NOT EXISTS lab_owned_units (
 entity_id INTEGER PRIMARY KEY REFERENCES entities(id),
 player_id TEXT NOT NULL REFERENCES lab_players(id),
 life_state TEXT NOT NULL DEFAULT 'alive' CHECK(life_state IN ('alive','dead')),
 UNIQUE(player_id,entity_id)
);
CREATE TABLE IF NOT EXISTS lab_matches (
 id TEXT PRIMARY KEY,
 state TEXT NOT NULL CHECK(state IN ('active','completed')),
 outcome JSONB
);
CREATE TABLE IF NOT EXISTS lab_match_units (
 match_id TEXT NOT NULL REFERENCES lab_matches(id),
 entity_id INTEGER NOT NULL REFERENCES lab_owned_units(entity_id),
 player_id TEXT NOT NULL REFERENCES lab_players(id),
 snapshot JSONB NOT NULL,
 PRIMARY KEY(match_id,entity_id),
 FOREIGN KEY(player_id,entity_id) REFERENCES lab_owned_units(player_id,entity_id)
);
CREATE TABLE IF NOT EXISTS lab_unit_locks (
 entity_id INTEGER PRIMARY KEY REFERENCES lab_owned_units(entity_id),
 match_id TEXT NOT NULL REFERENCES lab_matches(id)
);
CREATE TABLE IF NOT EXISTS lab_outcome_units (
 match_id TEXT NOT NULL REFERENCES lab_matches(id),
 entity_id INTEGER NOT NULL REFERENCES lab_owned_units(entity_id),
 classification TEXT NOT NULL CHECK(classification IN ('survivor','casualty')),
 final_hp INTEGER NOT NULL,
 PRIMARY KEY(match_id,entity_id)
);
CREATE TABLE IF NOT EXISTS lab_pending_results (
 match_id TEXT PRIMARY KEY REFERENCES lab_matches(id),
 final_state JSONB NOT NULL,
 message JSONB NOT NULL,
 effects_applied BOOLEAN NOT NULL DEFAULT FALSE
);
ALTER TABLE lab_matches ADD COLUMN IF NOT EXISTS created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP;
