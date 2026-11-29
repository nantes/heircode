use serde::{Deserialize, Serialize};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_breed_basic() {
        let parent_a = Entity {
            id: None,
            shape: ShapeType::Triangle,
            genes: Genes {
                hp: 100.0,
                speed: 10.0,
                power: 20.0,
                energy: 30.0,
            },
            stability: 0.9,
            generation: 1,
            mutations: Vec::new(),
        };
        let parent_b = Entity {
            id: None,
            shape: ShapeType::Triangle,
            genes: Genes {
                hp: 120.0,
                speed: 12.0,
                power: 22.0,
                energy: 28.0,
            },
            stability: 0.85,
            generation: 2,
            mutations: Vec::new(),
        };
        let child = Entity::breed(&parent_a, &parent_b, 0.0);

        // Generación debe ser max(1,2) + 1 = 3
        assert_eq!(child.generation, 3);
        // Estabilidad promedio sin penalización (generaciones distintas): (0.9+0.85)/2 = 0.875
        assert_eq!(child.stability, (0.9 + 0.85) / 2.0);
        // Genes promediados
        assert_eq!(child.genes.hp, (100.0 + 120.0) / 2.0);
        assert_eq!(child.genes.speed, (10.0 + 12.0) / 2.0);
        assert_eq!(child.genes.power, (20.0 + 22.0) / 2.0);
        assert_eq!(child.genes.energy, (30.0 + 28.0) / 2.0);
        // Shape hereda de padre_a
        assert!(matches!(child.shape, ShapeType::Triangle));
        // Sin bonus, stats iguales al promedio
        assert_eq!(child.genes.hp, 110.0);
    }

    #[test]
    fn test_breed_score_bonus() {
        let parent_a = Entity {
            id: None,
            shape: ShapeType::Square,
            genes: Genes {
                hp: 100.0,
                speed: 10.0,
                power: 20.0,
                energy: 30.0,
            },
            stability: 1.0,
            generation: 1,
            mutations: Vec::new(),
        };
        let parent_b = Entity {
            id: None,
            shape: ShapeType::Square,
            genes: Genes {
                hp: 100.0,
                speed: 10.0,
                power: 20.0,
                energy: 30.0,
            },
            stability: 1.0,
            generation: 1,
            mutations: Vec::new(),
        };
        // Score bonus de 5% (0.05)
        let child = Entity::breed(&parent_a, &parent_b, 0.05);
        let multiplier = 1.0 + 0.05;
        assert_eq!(child.genes.hp, 100.0 * multiplier);
        assert_eq!(child.genes.speed, 10.0 * multiplier);
        assert_eq!(child.genes.power, 20.0 * multiplier);
        assert_eq!(child.genes.energy, 30.0 * multiplier);
    }

    #[test]
    fn test_breed_same_generation_penalty() {
        let parent_a = Entity {
            id: None,
            shape: ShapeType::Circle,
            genes: Genes {
                hp: 100.0,
                speed: 10.0,
                power: 20.0,
                energy: 30.0,
            },
            stability: 1.0,
            generation: 1,
            mutations: Vec::new(),
        };
        let parent_b = Entity {
            id: None,
            shape: ShapeType::Circle,
            genes: Genes {
                hp: 100.0,
                speed: 10.0,
                power: 20.0,
                energy: 30.0,
            },
            stability: 1.0,
            generation: 1,
            mutations: Vec::new(),
        };
        let child = Entity::breed(&parent_a, &parent_b, 0.0);
        // Misma generación: estabilidad se multiplica por 0.9
        let expected_stability = (1.0 + 1.0) / 2.0 * 0.9;
        assert_eq!(child.stability, expected_stability);
    }

    #[test]
    fn test_mutation_inheritance() {
        let parent_a = Entity {
            id: None,
            shape: ShapeType::Triangle,
            genes: Genes {
                hp: 100.0,
                speed: 10.0,
                power: 20.0,
                energy: 30.0,
            },
            stability: 1.0,
            generation: 1,
            mutations: vec![Mutation::AristasDeDiamante],
        };
        let parent_b = Entity {
            id: None,
            shape: ShapeType::Triangle,
            genes: Genes {
                hp: 100.0,
                speed: 10.0,
                power: 20.0,
                energy: 30.0,
            },
            stability: 1.0,
            generation: 2,
            mutations: vec![Mutation::Superconductor],
        };

        // Ejecutar muchas veces para asegurar que la herencia ocurre (probabilístico)
        let mut inherited_a = false;
        let mut inherited_b = false;
        for _ in 0..100 {
            let child = Entity::breed(&parent_a, &parent_b, 0.0);
            if child.mutations.contains(&Mutation::AristasDeDiamante) {
                inherited_a = true;
            }
            if child.mutations.contains(&Mutation::Superconductor) {
                inherited_b = true;
            }
        }
        assert!(
            inherited_a,
            "Should have inherited Mutation A at least once"
        );
        assert!(
            inherited_b,
            "Should have inherited Mutation B at least once"
        );
    }

    #[test]
    fn test_low_stability_mutation_chance() {
        let parent_a = Entity {
            id: None,
            shape: ShapeType::Triangle,
            genes: Genes {
                hp: 100.0,
                speed: 10.0,
                power: 20.0,
                energy: 30.0,
            },
            stability: 0.1, // Muy baja estabilidad
            generation: 1,
            mutations: Vec::new(),
        };
        let parent_b = Entity {
            id: None,
            shape: ShapeType::Triangle,
            genes: Genes {
                hp: 100.0,
                speed: 10.0,
                power: 20.0,
                energy: 30.0,
            },
            stability: 0.1,
            generation: 1, // Endogamia
            mutations: Vec::new(),
        };

        let mut mutated = false;
        for _ in 0..100 {
            let child = Entity::breed(&parent_a, &parent_b, 0.0);
            if !child.mutations.is_empty() {
                mutated = true;
                break;
            }
        }
        assert!(
            mutated,
            "Should have developed a mutation with low stability"
        );
    }
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
pub enum ShapeType {
    Triangle,
    Square,
    Circle,
}

#[derive(Debug, Serialize, Deserialize, Clone, Copy, PartialEq)]
pub enum Mutation {
    AristasDeDiamante, // M1
    Superconductor,    // M2
    GeometriaFragil,   // M3
    InerciaPesada,     // M4
    PulsoErratico,     // M5
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
pub struct Genes {
    pub hp: f32,
    pub speed: f32,
    pub power: f32,
    pub energy: f32,
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
pub struct Entity {
    pub id: Option<i32>,
    pub shape: ShapeType,
    pub genes: Genes,
    pub stability: f32,
    pub generation: i32,
    pub mutations: Vec<Mutation>,
}

impl Entity {
    pub fn breed(parent_a: &Entity, parent_b: &Entity, score_bonus: f32) -> Self {
        let mut stability = (parent_a.stability + parent_b.stability) / 2.0;

        // Penalización por endogamia si son de la misma generación/familia (simplificado)
        if parent_a.generation == parent_b.generation {
            stability *= 0.9;
        }

        let mut genes = Genes {
            hp: (parent_a.genes.hp + parent_b.genes.hp) / 2.0,
            speed: (parent_a.genes.speed + parent_b.genes.speed) / 2.0,
            power: (parent_a.genes.power + parent_b.genes.power) / 2.0,
            energy: (parent_a.genes.energy + parent_b.genes.energy) / 2.0,
        };

        // Aplicar Bonus de Score a los stats
        let multiplier = 1.0 + score_bonus;
        genes.hp *= multiplier;
        genes.speed *= multiplier;
        genes.power *= multiplier;
        genes.energy *= multiplier;

        // Mutaciones
        let mut mutations = Vec::new();
        // Heredar mutaciones de los padres (50% de probabilidad cada una)
        for m in &parent_a.mutations {
            if rand::random::<f32>() < 0.5 {
                mutations.push(*m);
            }
        }
        for m in &parent_b.mutations {
            if !mutations.contains(m) && rand::random::<f32>() < 0.5 {
                mutations.push(*m);
            }
        }

        // Nueva mutación por azar/endogamia
        let mutation_chance = 0.05 + (1.0 - stability).max(0.0) * 0.25;
        if rand::random::<f32>() < mutation_chance {
            let possible_mutations = [
                Mutation::AristasDeDiamante,
                Mutation::Superconductor,
                Mutation::GeometriaFragil,
                Mutation::InerciaPesada,
                Mutation::PulsoErratico,
            ];
            let new_mutation =
                possible_mutations[rand::random::<usize>() % possible_mutations.len()];
            if !mutations.contains(&new_mutation) {
                mutations.push(new_mutation);
            }
        }

        Entity {
            id: None,
            shape: parent_a.shape.clone(), // Por ahora hereda la forma del padre A
            genes,
            stability,
            generation: parent_a.generation.max(parent_b.generation) + 1,
            mutations,
        }
    }
}

