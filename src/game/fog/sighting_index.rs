use super::BARRACKS_MAX_HP;
use super::{GameState, HashMap, HashSet, Hex, SeenBuilding, SeenJob, Team, UnitType};

/// Built once per observer, while the board stays fixed. A sighting still
/// reads live tile data, but no longer scans every entity for every hex.
pub(super) struct SightingIndex {
    pub(super) cities: HashMap<Hex, SeenBuilding>,
    pub(super) barracks: HashMap<Hex, SeenBuilding>,
    pub(super) enemies: HashSet<Hex>,
    pub(super) ruins: HashSet<Hex>,
    pub(super) dens: HashMap<Hex, UnitType>,
    pub(super) construction: HashMap<Hex, Vec<SeenJob>>,
}

impl SightingIndex {
    pub(super) fn new(game: &GameState, viewer: Team) -> Self {
        let mut cities = HashMap::default();
        let mut barracks = HashMap::default();
        for city in &game.cities {
            let seen = SeenBuilding {
                team: city.team,
                id: city.id,
                health: 1.0,
                population: city.population,
            };
            cities.entry(city.pos).or_insert(seen);
            if let Some(hex) = city.barracks {
                barracks.entry(hex).or_insert(SeenBuilding {
                    health: city.barracks_hp / BARRACKS_MAX_HP,
                    population: 0,
                    ..seen
                });
            }
        }
        let mut construction: HashMap<Hex, Vec<SeenJob>> = HashMap::default();
        for worker in &game.field_workers {
            if let Some(job) = game.others_construction(worker, viewer) {
                construction.entry(worker.pos).or_default().push(job);
            }
        }
        let mut dens = HashMap::default();
        for den in &game.dens {
            dens.entry(den.pos).or_insert(den.kind);
        }
        Self {
            cities,
            barracks,
            enemies: game
                .units
                .iter()
                .filter(|unit| unit.team != viewer && !unit.is_animal())
                .map(|unit| unit.pos)
                .collect(),
            ruins: game.ruins.iter().map(|ruin| ruin.pos).collect(),
            dens,
            construction,
        }
    }
}
