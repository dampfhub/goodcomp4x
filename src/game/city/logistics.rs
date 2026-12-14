//! Logistics: delivery routes from a city or a placed building, how much of a
//! worked tile's yield each route delivers, and the resulting income.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use super::{Building, Stock};
use crate::game::GameState;
use crate::game::fast_hash::{HashMap, HashSet};
use crate::game::hex::Hex;
use crate::game::unit::Team;

pub(in crate::game) struct Routes {
    pub costs: HashMap<Hex, i32>,
    /// Each reached hex's next hex toward the origin on its cheapest route.
    toward_origin: HashMap<Hex, Hex>,
}

impl Routes {
    /// The hexes goods from `hex` pass through to reach the origin, `hex`
    /// first and the origin last; empty if they can't reach it.
    pub(in crate::game) fn path_from(&self, hex: Hex) -> Vec<Hex> {
        if !self.costs.contains_key(&hex) {
            return Vec::new();
        }
        let mut path = vec![hex];
        while let Some(&next) = self.toward_origin.get(path.last().unwrap()) {
            path.push(next);
        }
        path
    }
}

/// Route costs count half hexes: goods moving one hex cost `HEX_STEP`,
/// whatever the terrain, and a road step (onto a road or a city, or along a
/// Canoe House river) costs `ROAD_STEP`, half a hex.
pub(in crate::game) const HEX_STEP: i32 = 2;
pub(in crate::game) const ROAD_STEP: i32 = 1;
/// The longest route: four hexes off-road.
pub(in crate::game) const MAX_ROUTE_COST: i32 = 4 * HEX_STEP;

/// The quarters of a tile's goods that reach the end of a route costing
/// `cost`: all of them through two hexes, 3/4 through four hexes.
pub(in crate::game) fn delivered_share(cost: i32) -> i32 {
    match cost {
        0..=4 => 4,
        5..=8 => 3,
        _ => 0,
    }
}

impl GameState {
    /// Banks on river stretches connected to a friendly Canoe House.
    pub(in crate::game) fn navigable_river_banks(&self, team: Team) -> HashSet<Hex> {
        let mut banks: HashSet<Hex> = self
            .cities
            .iter()
            .filter(|c| c.team == team)
            .filter_map(|c| c.placed_site(Building::CanoeHouse))
            .collect();
        loop {
            let before = banks.len();
            for (a, b) in self.grid.rivers() {
                if banks.contains(&a) || banks.contains(&b) {
                    banks.insert(a);
                    banks.insert(b);
                }
            }
            if banks.len() == before {
                break;
            }
        }
        banks
    }

    pub(in crate::game) fn is_road_hex(&self, hex: Hex) -> bool {
        self.roads.contains(&hex) || self.cities.iter().any(|city| city.pos == hex)
    }
    /// What `hex` produces when worked, as whole food, wood and metal: a
    /// city center's own 2 food and 1 wood, or its tile's (`tile_goods`).
    pub(in crate::game) fn raw_yield(&self, hex: Hex) -> (i32, i32, i32) {
        if self.cities.iter().any(|c| c.pos == hex) {
            (2, 1, 0)
        } else {
            self.tile_goods(hex)
        }
    }

    /// What a worked tile produces, as food, wood and metal: its
    /// improvement's yield (with its production split by `metal_yield`) or,
    /// unimproved, its tile's under the cap (`HexGrid::unimproved_yield`),
    /// plus a special tile's bonus, past the cap either way.
    pub(in crate::game) fn tile_goods(&self, hex: Hex) -> (i32, i32, i32) {
        let (food, wood, metal) = match self.sites.get(&hex) {
            Some(site) => {
                let metal = self.metal_yield(hex, site.production);
                (site.food, site.production - metal, metal)
            }
            None => self.grid.unimproved_yield(hex),
        };
        let (extra_food, extra_wood, extra_metal) =
            self.grid.special(hex).map_or((0, 0, 0), |s| s.bonus());
        crate::game::headless::balance::tile_yields((
            food + extra_food,
            wood + extra_wood,
            metal + extra_metal,
        ))
    }

    pub(in crate::game) fn routes(&self, city: usize) -> Routes {
        let city = &self.cities[city];
        self.routes_from(city.team, city.pos)
    }

    /// Delivery network to a city center or a placed building. Each endpoint
    /// has its own falloff, so a worker can deliver differently to each.
    pub(in crate::game) fn routes_from(&self, team: Team, origin: Hex) -> Routes {
        let river_banks = self.navigable_river_banks(team);
        self.routes_from_by(
            origin,
            |hex| {
                self.enemy_of_team_at(hex, team).is_some()
                    || self.cities.iter().any(|c| c.pos == hex && c.team != team)
            },
            |from, to| self.can_cross(from, to, team),
            |from, to| {
                self.is_road_hex(to) || (river_banks.contains(&from) && river_banks.contains(&to))
            },
        )
    }

    /// Like `routes_from`, with `blocked` deciding which hexes goods can't
    /// cross, `crossable` which hex edges they can (walls and others' gates
    /// stop them) and `road` which steps count as half a hex: the real board for the
    /// economy, or what the player knows of it for what's shown to them
    /// (`known_routes`).
    pub(in crate::game) fn routes_from_by(
        &self,
        origin: Hex,
        blocked: impl Fn(Hex) -> bool,
        crossable: impl Fn(Hex, Hex) -> bool,
        road: impl Fn(Hex, Hex) -> bool,
    ) -> Routes {
        let mut result = Routes {
            costs: HashMap::default(),
            toward_origin: HashMap::default(),
        };
        if blocked(origin) {
            return result;
        }
        result.costs.insert(origin, 0);
        let mut pending = BinaryHeap::from([Reverse((0, origin.q, origin.r))]);
        while let Some(Reverse((cost, q, r))) = pending.pop() {
            let hex = Hex::new(q, r);
            if result.costs[&hex] != cost || cost == MAX_ROUTE_COST {
                continue;
            }
            // Goods come in from water tiles but never travel across them.
            if self.grid.terrain(hex).is_water() {
                continue;
            }
            for n in hex.neighbors() {
                if !self.grid.contains(n)
                    || !self.grid.terrain(n).is_workable()
                    || blocked(n)
                    || !crossable(hex, n)
                {
                    continue;
                }
                // Only hexes travelled count, never the terrain they cross.
                let step = if road(hex, n) { ROAD_STEP } else { HEX_STEP };
                let total = cost + step;
                if total <= MAX_ROUTE_COST && result.costs.get(&n).is_none_or(|old| total < *old) {
                    result.costs.insert(n, total);
                    result.toward_origin.insert(n, hex);
                    pending.push(Reverse((total, n.q, n.r)));
                }
            }
        }
        result
    }

    pub(in crate::game) fn barracks_work_rate(&self, city: usize) -> i32 {
        if self.production_speedup {
            self.work_rate(self.barracks_income(city))
        } else {
            self.work_rate(0)
        }
    }

    pub(in crate::game) fn barracks_income(&self, city: usize) -> i32 {
        let c = &self.cities[city];
        let Some(barracks) = c.barracks else {
            return 0;
        };
        if !c
            .clusters
            .iter()
            .any(|cluster| cluster.manager.distance(barracks) == 1)
        {
            return 0;
        }
        let routes = self.routes_from(c.team, barracks);
        // Each cluster whose manager is beside the Barracks (no citizen
        // works a building's tile, so beside it will do) adds its tiles'.
        c.clusters
            .iter()
            .filter(|cluster| cluster.manager.distance(barracks) == 1)
            .flat_map(|cluster| cluster.tiles())
            .map(|tile| {
                let (_, production) = self.tile_yield(tile);
                production
                    * routes
                        .costs
                        .get(&tile)
                        .map_or(0, |cost| delivered_share(*cost))
            })
            .sum()
    }

    /// A worked tile's `tile_goods` as food and production (wood and metal).
    pub(in crate::game) fn tile_yield(&self, hex: Hex) -> (i32, i32) {
        let (food, wood, metal) = self.tile_goods(hex);
        (food, wood + metal)
    }

    pub(in crate::game) fn mill_food_share(&self, city: usize, hex: Hex, cost: i32) -> i32 {
        if self.cities.iter().any(|c| {
            c.team == self.cities[city].team && c.mill.is_some_and(|mill| mill.distance(hex) == 1)
        }) {
            4
        } else {
            delivered_share(cost)
        }
    }

    /// Remote processors collect from up to three owned, unworked sites.
    /// Their sites need a local route, but not an onward route to the city.
    pub(in crate::game) fn cannery_income(&self, city: usize) -> i32 {
        self.remote_site_income(city, Building::Cannery)
    }

    pub(in crate::game) fn smelter_income(&self, city: usize) -> i32 {
        self.remote_site_income(city, Building::Smelter)
    }

    fn remote_site_income(&self, city: usize, building: Building) -> i32 {
        let c = &self.cities[city];
        let Some(processor) = c.placed_site(building) else {
            return 0;
        };
        let routes = self.routes_from(c.team, processor);
        let mut output: Vec<_> = self
            .sites
            .iter()
            .filter_map(|(&hex, site)| {
                if site.team != c.team
                    || match building {
                        Building::Cannery => site.food <= 0,
                        Building::Smelter => site.label != "MINE" || site.production <= 0,
                        _ => unreachable!(),
                    }
                    || self.cities.iter().any(|other| other.works(hex))
                {
                    return None;
                }
                let distance = processor.distance(hex);
                if !(1..=3).contains(&distance) || !routes.costs.contains_key(&hex) {
                    return None;
                }
                // One processor of each kind owns a site; ties go to the older city.
                if self.cities.iter().enumerate().any(|(other_id, other)| {
                    other_id != city
                        && other.team == c.team
                        && other.placed_site(building).is_some_and(|other_site| {
                            other_site.distance(hex) < distance
                                || (other_site.distance(hex) == distance && other_id < city)
                        })
                }) {
                    return None;
                }
                let share = match distance {
                    1 => 4,
                    2 => 3,
                    _ => 2,
                };
                let (food, production) = self.tile_yield(hex);
                Some((
                    if building == Building::Cannery {
                        food
                    } else {
                        production
                    } * share,
                    hex,
                ))
            })
            .collect();
        output.sort_by_key(|&(yield_value, hex)| (-yield_value, hex.q, hex.r));
        output.into_iter().take(3).map(|(value, _)| value).sum()
    }

    /// What `city` delivers to its side's stockpile a turn, before upkeep:
    /// the center's 2 food and 1 wood, each worked tile's
    /// food, wood and metal (`metal_yield`) times its delivery share, and the
    /// Cannery's food and Smelter's metal.
    pub(in crate::game) fn income(&self, city: usize) -> Stock {
        let routes = self.routes(city);
        let center = Stock {
            food: 8,
            wood: 4,
            metal: 0,
        };
        center
            + self.tiles_income(city, &routes, self.cities[city].worked())
            + Stock {
                food: self.cannery_income(city),
                wood: 0,
                metal: self.smelter_income(city),
            }
    }

    /// What one of `city`'s clusters delivers a turn: its tiles' part of
    /// `income`.
    pub(in crate::game) fn cluster_income(&self, city: usize, cluster: usize) -> Stock {
        let routes = self.routes(city);
        let tiles = self.cities[city].clusters[cluster].tiles();
        self.tiles_income(city, &routes, tiles)
    }

    /// What `tiles`, worked by `city`'s citizens, deliver to it along
    /// `routes`: each one's food, wood and metal times its delivery share.
    fn tiles_income(
        &self,
        city: usize,
        routes: &Routes,
        tiles: impl Iterator<Item = Hex>,
    ) -> Stock {
        tiles.fold(Stock::default(), |sum, hex| {
            let (food_share, share) = routes.costs.get(&hex).map_or((0, 0), |&cost| {
                (self.mill_food_share(city, hex, cost), delivered_share(cost))
            });
            let (food, wood, metal) = self.tile_goods(hex);
            sum + Stock {
                food: food * food_share,
                wood: wood * share,
                metal: metal * share,
            }
        })
    }
}
