//! Experimental per-match visibility masks. During play only mountains block
//! these rays, and the map's mountain terrain is fixed.

use std::cell::RefCell;
use std::time::Instant;

use anyhow::{Result, ensure};

use super::{Building, GameState, HashSet, Hex, SIGHT_NUDGE, Team, Terrain};
use crate::game::city::cluster_tiles;
use crate::game::workers::{OUTPOST_SIGHT, StructureKind, WORKER_SIGHT};

#[path = "sight_cache/vulkan.rs"]
mod vulkan;
pub(in crate::game) use vulkan::VulkanSight;

pub(super) const CITY_SIGHT: i32 = 3;
const BARRACKS_SIGHT: i32 = 1;
const WATCHPOST_SIGHT: i32 = 4;
const MAX_RANGE: i32 = 6;
const WORDS: usize = 4;

thread_local! {
    static ACTIVE: RefCell<Option<SightCache>> = const { RefCell::new(None) };
}

pub(in crate::game) struct SightCache {
    offsets: Vec<Hex>,
    index_offsets: Vec<isize>,
    masks: Vec<u32>,
    verify: bool,
}

impl SightCache {
    pub(in crate::game) fn build(
        game: &GameState,
        vulkan: Option<&VulkanSight>,
        verify: bool,
    ) -> Result<Self> {
        let offsets: Vec<_> = (0..=MAX_RANGE)
            .flat_map(|range| {
                crate::game::ai::within(Hex::new(0, 0), range)
                    .filter(move |hex| hex.distance(Hex::new(0, 0)) == range)
            })
            .collect();
        assert!(offsets.len() <= WORDS * 32);
        let (q, r) = game.grid.bounds_half_size();
        let stride = (2 * r + 1) as isize;
        let index_offsets = offsets
            .iter()
            .map(|hex| hex.q as isize * stride + hex.r as isize)
            .collect();
        let mut masks = vec![0; WORDS * game.grid.cells()];
        if let Some(vulkan) = vulkan {
            let mut input = vec![
                q as u32,
                r as u32,
                offsets.len() as u32,
                game.grid.cells() as u32,
                SIGHT_NUDGE.to_bits(),
            ];
            for offset in &offsets {
                input.extend([offset.q as u32, offset.r as u32]);
            }
            // Preserve the original get-by-index behavior for rays at the map edge.
            for col in -q..=q {
                for row in -r..=r {
                    let hex = Hex::new(col, row);
                    input.push(
                        u32::from(game.grid.contains(hex))
                            | (u32::from(game.grid.terrain(hex) == Terrain::Mountains) << 1),
                    );
                }
            }
            let start = Instant::now();
            vulkan.compute(&input, &mut masks)?;
            vulkan.record_call(start.elapsed());
        }
        if vulkan.is_none() || verify {
            for from in game.grid.all_hexes() {
                let index = WORDS * game.grid.index(from).unwrap();
                let mut expected = [0; WORDS];
                for (i, offset) in offsets.iter().enumerate() {
                    let to = Hex::new(from.q + offset.q, from.r + offset.r);
                    if game.grid.contains(to) && game.in_line_of_sight(from, to) {
                        expected[i / 32] |= 1 << (i % 32);
                    }
                }
                let entry = &mut masks[index..index + WORDS];
                if vulkan.is_none() {
                    entry.copy_from_slice(&expected);
                } else {
                    ensure!(entry == expected, "Vulkan sight rays differ at {from:?}");
                }
            }
        }
        Ok(Self {
            offsets,
            index_offsets,
            masks,
            verify,
        })
    }

    pub(in crate::game) fn activate(self) -> ActiveSight {
        let old = ACTIVE.replace(Some(self));
        ActiveSight(old)
    }
}

pub(in crate::game) struct ActiveSight(Option<SightCache>);

impl Drop for ActiveSight {
    fn drop(&mut self) {
        ACTIVE.replace(self.0.take());
    }
}

pub(super) fn verifies() -> bool {
    ACTIVE.with_borrow(|active| active.as_ref().is_some_and(|cache| cache.verify))
}

pub(super) fn side_sight(
    game: &GameState,
    team: Team,
    looks: impl Fn(usize) -> bool,
) -> Option<HashSet<Hex>> {
    ACTIVE.with_borrow(|active| {
        let cache = active.as_ref()?;
        let mut seen = HashSet::default();
        let mut visible = vec![false; game.grid.cells()];
        let mut supported = true;
        game.sight_sources(team, looks, |from, range| {
            let Some(index) = game.grid.index(from).filter(|_| game.grid.contains(from)) else {
                supported = false;
                return;
            };
            if !(0..=MAX_RANGE).contains(&range) {
                supported = false;
                return;
            }
            let count = (1 + 3 * range * (range + 1)) as usize;
            for w in 0..count.div_ceil(32) {
                let mut mask = cache.masks[index * WORDS + w];
                if count - w * 32 < 32 {
                    mask &= (1 << (count - w * 32)) - 1;
                }
                while mask != 0 {
                    let bit = w * 32 + mask.trailing_zeros() as usize;
                    mask &= mask - 1;
                    // A mask only contains on-board destinations.
                    let dest = index.wrapping_add_signed(cache.index_offsets[bit]);
                    if !std::mem::replace(&mut visible[dest], true) {
                        let offset = cache.offsets[bit];
                        seen.insert(Hex::new(from.q + offset.q, from.r + offset.r));
                    }
                }
            }
        });
        supported.then_some(seen)
    })
}

impl GameState {
    /// Every hex seen now by the units `looks` picks and by `team`'s
    /// cities, barracks, watchposts, outposts and workers, and every tile a
    /// city of `team` works, whatever the range or mountains: an enemy
    /// standing on one of a side's tiles is always seen. That includes a
    /// tile the city was working until a cut route took its citizen off it
    /// (`remembered_worked`), so an enemy that ends a turn on a worked tile
    /// doesn't vanish when the city reassigns the citizen.
    pub(super) fn sight_of(&self, team: Team, looks: impl Fn(usize) -> bool) -> HashSet<Hex> {
        let mut seen = HashSet::default();
        self.sight_sources(team, looks, |from, range| {
            for dq in -range..=range {
                for dr in (-range).max(-dq - range)..=range.min(-dq + range) {
                    let hex = Hex::new(from.q + dq, from.r + dr);
                    if self.grid.contains(hex)
                        && !seen.contains(&hex)
                        && self.in_line_of_sight(from, hex)
                    {
                        seen.insert(hex);
                    }
                }
            }
        });
        self.include_worked_tiles(team, &mut seen);
        seen
    }

    fn sight_sources(
        &self,
        team: Team,
        looks: impl Fn(usize) -> bool,
        mut look: impl FnMut(Hex, i32),
    ) {
        for (idx, unit) in self.units.iter().enumerate() {
            if looks(idx) {
                look(unit.pos, self.sight(unit));
            }
        }
        for city in self.cities.iter().filter(|c| c.team == team) {
            look(city.pos, CITY_SIGHT);
            if let Some(barracks) = city.barracks {
                look(barracks, BARRACKS_SIGHT);
            }
            if let Some(post) = city.placed_site(Building::Watchpost) {
                look(
                    post,
                    WATCHPOST_SIGHT + i32::from(self.grid.tile(post).hills),
                );
            }
        }
        for (&hex, structure) in &self.structures {
            if structure.team == team && structure.kind == StructureKind::Outpost {
                look(hex, OUTPOST_SIGHT);
            }
        }
        for worker in self.field_workers.iter().filter(|w| w.team == team) {
            look(worker.pos, WORKER_SIGHT);
        }
    }

    pub(super) fn include_worked_tiles(&self, team: Team, seen: &mut HashSet<Hex>) {
        for city in self.cities.iter().filter(|c| c.team == team) {
            seen.extend(city.worked().chain(cluster_tiles(&city.remembered)));
        }
    }
}
