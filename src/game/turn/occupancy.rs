use super::{GameState, HashMap, Hex, Unit, UnitType};

/// Unit indices in their original order, for queries made before a move step
/// changes any positions.
pub(super) struct Occupancy(HashMap<Hex, Vec<usize>>);

impl Occupancy {
    pub(super) fn new(units: &[Unit]) -> Self {
        let mut at: HashMap<Hex, Vec<usize>> = HashMap::default();
        for (i, unit) in units.iter().enumerate() {
            at.entry(unit.pos).or_default().push(i);
        }
        Self(at)
    }

    pub(super) fn at(&self, hex: Hex) -> &[usize] {
        self.0.get(&hex).map_or(&[], Vec::as_slice)
    }
}

pub(super) fn mover_slots(unit_count: usize, movers: &[usize]) -> Vec<usize> {
    let mut slots = vec![usize::MAX; unit_count];
    for (slot, &unit) in movers.iter().enumerate() {
        slots[unit] = slot;
    }
    slots
}

impl GameState {
    pub(super) fn attack_step_actors(&self, kind: UnitType) -> Vec<usize> {
        let candidates = self
            .units
            .iter()
            .enumerate()
            .filter(|(_, u)| u.unit_type == kind);
        // Empty steps are common, and small groups cost less to scan directly.
        let occupancy =
            (candidates.clone().take(8).count() == 8).then(|| Occupancy::new(&self.units));
        candidates
            .filter(|&(i, unit)| {
                unit.planned_attack.is_some()
                    || occupancy.as_ref().map_or_else(
                        || self.rival_of(i).is_some(),
                        |at| {
                            at.at(unit.pos)
                                .iter()
                                .any(|&other| self.units[other].team != unit.team)
                        },
                    )
                    || self.alert_target(i).is_some()
            })
            .map(|(i, _)| i)
            .collect()
    }
}
