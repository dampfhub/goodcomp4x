use super::*;

impl GameState {
    /// With more spare this turn than `AI_RESERVE` (and `AI_METAL_RESERVE`
    /// for one paid in metal) and a building's price,
    /// `team` places one building for its workers to build, the first of
    /// `AI_BUILDINGS` it has researched that one of its cities with
    /// workers, and without one built or going up, has a site for
    /// (`ai_building_gain`), on the site that gains most (ties by city,
    /// then hex coordinates). A site is a tile its side has seen within its
    /// workers' reach, that no city works, unimproved, out of the dens'
    /// reach, with no enemy in sight on it and no other job.
    pub(super) fn place_ai_building(&mut self, team: Team, known: &Knowledge, spare: Stock) {
        let seen = &self.side_memory[team.index()];
        let unsafe_tile = |hex: Hex| known.in_den_territory(hex) || known.in_danger(hex);
        for building in self.bot_policies[team.index()].buildings() {
            let price = building.price();
            let reserve = if price.metal > 0 {
                AI_RESERVE + AI_METAL_RESERVE
            } else {
                AI_RESERVE
            };
            if !self.unlocked(team, Unlock::Building(building)) || !spare.covers(price + reserve) {
                continue;
            }
            let job = |hex| WorkerJob::on_tile(hex, JobKind::Build(building));
            let mut best: Option<(i32, usize, Hex)> = None;
            for city in 0..self.cities.len() {
                let c = &self.cities[city];
                if c.team != team
                    || !self.has_workers(city)
                    || c.built.contains(&building)
                    || self.building_job_queued(city, building)
                {
                    continue;
                }
                let sites = within(c.pos, WORKER_REACH).filter(|&hex| {
                    self.grid.contains(hex)
                        && seen.contains_key(&hex)
                        && !unsafe_tile(hex)
                        && !self.sites.contains_key(&hex)
                        && !self.cities.iter().any(|o| o.works(hex))
                        && (!known.fog.sees(hex) || self.enemy_of_team_at(hex, team).is_none())
                        && self.tile_job_at(team, hex).is_none()
                        && self.job_problem(city, job(hex)).is_none()
                });
                for site in sites {
                    let gain = self.ai_building_gain(city, building, site, &unsafe_tile);
                    if gain > 0 && best.is_none_or(|(most, _, _)| gain > most) {
                        best = Some((gain, city, site));
                    }
                }
            }
            if let Some((_, city, site)) = best {
                let _ = self.try_queue_job(city, job(site));
                return;
            }
        }
    }

    /// What `building` on `site` gains city `city` of the AI, or 0 if
    /// it's not worth building there:
    /// - a Forge or Stable beside its Barracks, the deposits it adds that
    ///   its side's Barracks don't draw on yet (`barracks_deposits`), if its
    ///   side can train the troop they're for;
    /// - a Mill, the food its worked tiles beside the site would deliver
    ///   past their share (in quarters), if at least `AI_MILL_MIN_GAIN`;
    /// - a Cannery, the food it would collect (`ai_cannery_tiles`), if at
    ///   least `AI_CANNERY_MIN_GAIN`.
    fn ai_building_gain(
        &self,
        city: usize,
        building: Building,
        site: Hex,
        unsafe_tile: &impl Fn(Hex) -> bool,
    ) -> i32 {
        let c = &self.cities[city];
        let team = c.team;
        match building {
            Building::Forge | Building::Stable => {
                let (resource, troop) = if building == Building::Forge {
                    (Resource::Iron, BuildUnit::Armored)
                } else {
                    (Resource::Horses, BuildUnit::Cavalry)
                };
                if c.barracks.is_none_or(|b| b.distance(site) != 1)
                    || !self.unlocked(team, Unlock::Unit(troop))
                {
                    return 0;
                }
                let held = self.side_deposits(team, resource);
                std::iter::once(site)
                    .chain(site.neighbors())
                    .filter(|&hex| {
                        self.grid.contains(hex)
                            && self.grid.resource(hex) == Some(resource)
                            && !held.contains(&hex)
                    })
                    .count() as i32
            }
            Building::Mill => {
                let routes = self.routes(city);
                let gain = c
                    .worked()
                    .filter(|hex| hex.distance(site) == 1)
                    .filter_map(|hex| {
                        let cost = *routes.costs.get(&hex)?;
                        let (food, _) = self.tile_yield(hex);
                        Some(food * (4 - self.mill_food_share(city, hex, cost)))
                    })
                    .sum();
                if gain >= AI_MILL_MIN_GAIN { gain } else { 0 }
            }
            Building::Cannery => {
                let gain = self
                    .ai_cannery_tiles(city, site, unsafe_tile)
                    .into_iter()
                    .take(3)
                    .map(|(value, _, _)| value)
                    .sum();
                if gain >= AI_CANNERY_MIN_GAIN { gain } else { 0 }
            }
            Building::FieldHospital => self
                .units
                .iter()
                .filter(|unit| {
                    unit.team == team
                        && unit.pos.distance(site) <= 2
                        && (unit.hp < unit.max_hp() || unit.interior_hp < unit.max_hp())
                })
                .count() as i32,
            _ => 0,
        }
    }
}
