use super::{CENTER, GameState, in_bounds};

impl GameState {
    pub(super) fn plan_interior_ai(&mut self, city: usize) {
        let owner = self.cities[city].team;
        let core_breached = self.cities[city].interior.core_hp <= 0.0;
        let snapshot = self.cities[city].interior.fighters.clone();
        let humans = self.humans.clone();
        // Keep allies from repeatedly blocking each other, including at a breached post.
        let mut reserved = Vec::new();
        for fighter in &mut self.cities[city].interior.fighters {
            if humans.contains(&fighter.team) {
                continue;
            }
            let target = if fighter.team != owner {
                Some(CENTER)
            } else {
                snapshot
                    .iter()
                    .filter(|other| other.team != fighter.team)
                    .min_by_key(|other| (fighter.pos.distance(other.pos), other.source_id))
                    .map(|other| other.pos)
            };
            let Some(target) = target else { continue };
            let range = fighter.stats().attack_range;
            if fighter.pos.distance(target) <= range
                && !(target == CENTER && fighter.team != owner && core_breached)
            {
                fighter.planned_attack = Some(target);
                continue;
            }
            let next = fighter
                .pos
                .neighbors()
                .into_iter()
                .filter(|&h| {
                    in_bounds(h) && (h != CENTER || fighter.team == owner || core_breached)
                })
                .filter(|h| !snapshot.iter().any(|other| other.pos == *h))
                .filter(|h| !reserved.contains(&(fighter.team, *h)))
                .min_by_key(|h| (h.distance(target), h.q, h.r));
            fighter.planned_move = next;
            if let Some(dest) = next {
                reserved.push((fighter.team, dest));
            }
            if let Some(next) = next
                && next.distance(target) <= range
            {
                fighter.planned_attack = Some(target);
            }
        }
    }
}
