-- Crear tabla de Entidades (Linajes)
CREATE TABLE entities (
    id SERIAL PRIMARY KEY,
    shape_type VARCHAR(20) NOT NULL,
    hp_gen FLOAT NOT NULL,
    speed_gen FLOAT NOT NULL,
    power_gen FLOAT NOT NULL,
    energy_gen FLOAT NOT NULL,
    stability FLOAT DEFAULT 1.0,
    is_retired BOOLEAN DEFAULT FALSE,
    generation INTEGER DEFAULT 1,
    parent_a_id INTEGER REFERENCES entities(id),
    parent_b_id INTEGER REFERENCES entities(id),
    created_at TIMESTAMP WITH TIME ZONE DEFAULT CURRENT_TIMESTAMP
);

-- Tabla de Chips
CREATE TABLE chips (
    id SERIAL PRIMARY KEY,
    name VARCHAR(50) NOT NULL,
    rarity VARCHAR(20) NOT NULL,
    owner_id INTEGER REFERENCES entities(id) ON DELETE SET NULL
);

