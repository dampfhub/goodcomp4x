use super::{
    AI_BUILDINGS, AI_RESEARCH, AI_SETTLE_POPULATION, Build, BuildUnit, Building, GameState,
    Knowledge, Stock, Team, Unlock,
};
use crate::game::city::{Good, Priorities};

/// Strategy variants for headless experiments.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::game) enum BotPolicy {
    #[default]
    Standard,
    MeleeFirst,
    RangedFirst,
    ExpandEarly,
    GrowFirst,
    SiegeFirst,
    LandGrab,
    ArmedExpansion,
    IndustrialDefense,
    AdaptiveExpansion,
    FrontierMobilization,
    SelectiveExpansion,
}

impl BotPolicy {
    pub(super) fn prefer_ranged(self, standard: bool) -> bool {
        match self {
            Self::MeleeFirst | Self::IndustrialDefense => false,
            Self::RangedFirst => true,
            _ => standard,
        }
    }

    pub(super) fn settle_now(
        self,
        game: &GameState,
        city: usize,
        known: &Knowledge,
        army: usize,
    ) -> bool {
        let c = &game.cities[city];
        let threatened = known.enemies.iter().any(|h| h.distance(c.pos) <= 5);
        let threshold = match self {
            Self::ExpandEarly | Self::LandGrab => 3,
            Self::GrowFirst | Self::IndustrialDefense => 6,
            Self::ArmedExpansion if army != 0 => 3,
            Self::AdaptiveExpansion if !threatened || army >= 2 => 3,
            Self::AdaptiveExpansion => 6,
            Self::FrontierMobilization if !threatened || army >= 2 => 3,
            Self::FrontierMobilization => 6,
            Self::SelectiveExpansion => {
                if game
                    .cities
                    .iter()
                    .filter(|city| city.team == c.team)
                    .count()
                    < 3
                    && (!threatened || army >= 2)
                {
                    3
                } else {
                    6
                }
            }
            _ => AI_SETTLE_POPULATION,
        };
        c.population >= threshold && (self != Self::IndustrialDefense || army >= 3)
    }

    pub(super) fn train_now(
        self,
        game: &GameState,
        city: usize,
        known: &Knowledge,
        settling: bool,
        army: usize,
        spare: Stock,
    ) -> bool {
        let c = &game.cities[city];
        if self != Self::LandGrab
            || army == 0
            || settling
            || c.population < 3
            || !c.queue.is_empty()
        {
            return true;
        }
        let threatened = known.enemies.iter().any(|h| h.distance(c.pos) <= 5);
        threatened
            || !spare.covers(Build::Settler.price())
            || game.ai_city_site(c.team, c.pos, known, false).is_none()
    }

    pub(super) fn research(self, enemy_city_known: bool) -> impl Iterator<Item = Unlock> {
        let first = match self {
            Self::LandGrab => Some(Unlock::Building(Building::Cannery)),
            Self::IndustrialDefense => Some(Unlock::Building(Building::FieldHospital)),
            Self::ArmedExpansion | Self::AdaptiveExpansion => Some(Unlock::Unit(BuildUnit::Siege)),
            Self::FrontierMobilization | Self::SelectiveExpansion if enemy_city_known => {
                Some(Unlock::Unit(BuildUnit::Siege))
            }
            _ => None,
        };
        first
            .into_iter()
            .chain(AI_RESEARCH.into_iter().map(Unlock::Unit))
    }

    pub(super) fn buildings(self) -> impl Iterator<Item = Building> {
        let order = match self {
            Self::LandGrab => [
                Building::Cannery,
                Building::Mill,
                Building::Stable,
                Building::Forge,
            ],
            Self::IndustrialDefense => [
                Building::Forge,
                Building::Stable,
                Building::Mill,
                Building::Cannery,
            ],
            _ => AI_BUILDINGS,
        };
        (self == Self::IndustrialDefense)
            .then_some(Building::FieldHospital)
            .into_iter()
            .chain(order)
    }

    pub(super) fn siege_share(self, standard: usize) -> usize {
        if matches!(
            self,
            Self::SiegeFirst
                | Self::ArmedExpansion
                | Self::AdaptiveExpansion
                | Self::FrontierMobilization
                | Self::SelectiveExpansion
        ) {
            2
        } else {
            standard
        }
    }
}

impl GameState {
    pub(super) fn apply_bot_priorities(&mut self, team: Team, known: &Knowledge) {
        let policy = self.bot_policies[team.index()];
        for city in 0..self.cities.len() {
            let c = &self.cities[city];
            if c.team != team {
                continue;
            }
            let first = match policy {
                BotPolicy::LandGrab if c.population >= 3 => Good::Wood,
                BotPolicy::IndustrialDefense if c.population >= 3 => Good::Metal,
                BotPolicy::ArmedExpansion
                | BotPolicy::AdaptiveExpansion
                | BotPolicy::FrontierMobilization
                    if known.enemies.iter().any(|h| h.distance(c.pos) <= 5) =>
                {
                    Good::Metal
                }
                BotPolicy::SelectiveExpansion if c.population >= 4 && !known.cities.is_empty() => {
                    Good::Metal
                }
                BotPolicy::LandGrab
                | BotPolicy::IndustrialDefense
                | BotPolicy::ArmedExpansion
                | BotPolicy::AdaptiveExpansion
                | BotPolicy::FrontierMobilization
                | BotPolicy::SelectiveExpansion => Good::Food,
                _ => continue,
            };
            let priorities = Priorities::default().with_first(first);
            if c.priorities != priorities {
                self.cities[city].priorities = priorities;
                self.auto_assign_city(city);
            }
        }
    }
}
