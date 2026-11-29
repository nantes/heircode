-- Table for seasonal high scores and ranking
CREATE TABLE rankings (
    id SERIAL PRIMARY KEY,
    player_id TEXT NOT NULL,
    score INTEGER NOT NULL,
    season INTEGER NOT NULL DEFAULT 1,
    created_at TIMESTAMP WITH TIME ZONE DEFAULT CURRENT_TIMESTAMP
);

