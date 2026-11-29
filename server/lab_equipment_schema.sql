-- Opt-in laboratory equipment, never converts legacy chips.
CREATE TABLE IF NOT EXISTS lab_class_chips(
 id TEXT PRIMARY KEY,player_id TEXT NOT NULL REFERENCES lab_players(id),
 class TEXT NOT NULL CHECK(class IN('triangle','square','circle')),
 destroyed BOOLEAN NOT NULL DEFAULT FALSE
);
CREATE TABLE IF NOT EXISTS lab_chip_assignments(
 chip_id TEXT PRIMARY KEY REFERENCES lab_class_chips(id),
 entity_id INTEGER UNIQUE NOT NULL REFERENCES lab_owned_units(entity_id),
 ability TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS lab_match_chips(
 match_id TEXT NOT NULL REFERENCES lab_matches(id),
 entity_id INTEGER NOT NULL REFERENCES lab_owned_units(entity_id),
 chip_id TEXT NOT NULL REFERENCES lab_class_chips(id),
 ability TEXT NOT NULL,
 PRIMARY KEY(match_id,entity_id),UNIQUE(match_id,chip_id)
);
