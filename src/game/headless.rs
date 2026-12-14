//! Batch bot matches using the same state, planning and playback as the game.

use std::io::{self, BufWriter, Write};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail, ensure};

use super::fog::sight_cache::{SightCache, VulkanSight};
use super::{GameState, Scenario, Team};

pub(super) use super::ai::BotPolicy;
pub(super) mod balance;

const USAGE: &str = "\
Usage: vulkan_engine simulate [OPTIONS]

  --games N       number of matches (default 100)
  --turns N       maximum turns per match (default 100)
  --seed N        first seed (default 0)
  --jobs N        worker threads (default available CPU parallelism)
  --scenario NAME scenario (default cities)
  --blue POLICY   first policy: standard, melee-first, ranged-first
                  expand-early, grow-first, siege-first, land-grab,
                  armed-expansion, industrial-defense, adaptive-expansion,
                  frontier-mobilization, selective-expansion
  --red POLICY    second policy (same choices, default standard)
  --paired        use each seed twice, swapping Blue and Red (even --games)
  --world-sides N number of sides in World (2-7; default varies by seed)
  --reverse-planning  plan bot turns in reverse side order
  --trace         log combat, city state and timing for one match (--games 1)
  --sight MODE    experimental visibility: live (default), cpu-cache, vulkan
  --verify-sight  compare cached rays and every side's visibility to live rules
  --fingerprint   append a cumulative turn checksum to the CSV for parity checks
  --conquest-stats  append capture count, last capture turn, and breached city turns
  --shard N/M     run shard N of M (1-based), keeping paired seeds together
  --damage-pct N  scale combat damage (default 100)
  --health-pct N  scale unit max and starting HP (default 100)
  --yield-pct N   scale tile yields (default 100)
  --work-pct N    scale city and Barracks work per turn (default 100)
                  balance percentages accept whole values from 25 to 400

CSV goes to stdout and throughput to stderr. Other sides use standard.";

struct Options {
    games: usize,
    turns: u32,
    seed: u64,
    jobs: usize,
    scenario: Scenario,
    blue: BotPolicy,
    red: BotPolicy,
    paired: bool,
    world_sides: Option<usize>,
    reverse_planning: bool,
    trace: bool,
    fingerprint: bool,
    conquest_stats: bool,
    shard: (usize, usize),
    balance: balance::Balance,
    sight: SightMode,
    verify_sight: bool,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum SightMode {
    #[default]
    Live,
    CpuCache,
    Vulkan,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            games: 100,
            turns: 100,
            seed: 0,
            jobs: thread::available_parallelism().map_or(1, usize::from),
            scenario: Scenario::Cities,
            blue: BotPolicy::Standard,
            red: BotPolicy::Standard,
            paired: false,
            world_sides: None,
            reverse_planning: false,
            trace: false,
            fingerprint: false,
            conquest_stats: false,
            shard: (1, 1),
            balance: balance::Balance::default(),
            sight: SightMode::Live,
            verify_sight: false,
        }
    }
}

fn policy(name: &str) -> Result<BotPolicy> {
    Ok(match name {
        "standard" => BotPolicy::Standard,
        "melee-first" => BotPolicy::MeleeFirst,
        "ranged-first" => BotPolicy::RangedFirst,
        "expand-early" => BotPolicy::ExpandEarly,
        "grow-first" => BotPolicy::GrowFirst,
        "siege-first" => BotPolicy::SiegeFirst,
        "land-grab" => BotPolicy::LandGrab,
        "armed-expansion" => BotPolicy::ArmedExpansion,
        "industrial-defense" => BotPolicy::IndustrialDefense,
        "adaptive-expansion" => BotPolicy::AdaptiveExpansion,
        "frontier-mobilization" => BotPolicy::FrontierMobilization,
        "selective-expansion" => BotPolicy::SelectiveExpansion,
        _ => bail!("unknown bot policy {name:?}"),
    })
}

fn policy_name(policy: BotPolicy) -> &'static str {
    match policy {
        BotPolicy::Standard => "standard",
        BotPolicy::MeleeFirst => "melee-first",
        BotPolicy::RangedFirst => "ranged-first",
        BotPolicy::ExpandEarly => "expand-early",
        BotPolicy::GrowFirst => "grow-first",
        BotPolicy::SiegeFirst => "siege-first",
        BotPolicy::LandGrab => "land-grab",
        BotPolicy::ArmedExpansion => "armed-expansion",
        BotPolicy::IndustrialDefense => "industrial-defense",
        BotPolicy::AdaptiveExpansion => "adaptive-expansion",
        BotPolicy::FrontierMobilization => "frontier-mobilization",
        BotPolicy::SelectiveExpansion => "selective-expansion",
    }
}

pub(crate) fn run(mut args: impl Iterator<Item = String>) -> Result<()> {
    let mut options = Options::default();
    while let Some(flag) = args.next() {
        match flag.as_str() {
            "--help" | "-h" => {
                println!("{USAGE}");
                return Ok(());
            }
            "--paired" => {
                options.paired = true;
                continue;
            }
            "--trace" => {
                options.trace = true;
                continue;
            }
            "--verify-sight" => {
                options.verify_sight = true;
                continue;
            }
            "--fingerprint" => {
                options.fingerprint = true;
                continue;
            }
            "--conquest-stats" => {
                options.conquest_stats = true;
                continue;
            }
            "--reverse-planning" => {
                options.reverse_planning = true;
                continue;
            }
            "--games" | "--turns" | "--seed" | "--jobs" | "--scenario" | "--blue" | "--red"
            | "--world-sides" | "--shard" | "--damage-pct" | "--health-pct" | "--yield-pct"
            | "--work-pct" | "--sight" => {}
            _ => bail!("unknown simulation option {flag:?}; see simulate --help"),
        }
        let value = args
            .next()
            .with_context(|| format!("{flag} needs a value"))?;
        let invalid = || format!("invalid value for {flag}: {value:?}");
        match flag.as_str() {
            "--games" => options.games = value.parse().with_context(invalid)?,
            "--turns" => options.turns = value.parse().with_context(invalid)?,
            "--seed" => options.seed = value.parse().with_context(invalid)?,
            "--jobs" => options.jobs = value.parse().with_context(invalid)?,
            "--scenario" => options.scenario = Scenario::from_name(&value).with_context(invalid)?,
            "--blue" => options.blue = policy(&value)?,
            "--red" => options.red = policy(&value)?,
            "--sight" => {
                options.sight = match value.as_str() {
                    "live" => SightMode::Live,
                    "cpu-cache" => SightMode::CpuCache,
                    "vulkan" => SightMode::Vulkan,
                    _ => bail!("{}", invalid()),
                };
            }
            "--world-sides" => options.world_sides = Some(value.parse().with_context(invalid)?),
            "--damage-pct" => {
                options.balance.damage = balance::percent(&value).with_context(invalid)?
            }
            "--health-pct" => {
                options.balance.health = balance::percent(&value).with_context(invalid)?
            }
            "--yield-pct" => {
                options.balance.yields = balance::percent(&value).with_context(invalid)?
            }
            "--work-pct" => {
                options.balance.work = balance::percent(&value).with_context(invalid)?
            }
            "--shard" => {
                let (index, count) = value.split_once('/').with_context(invalid)?;
                options.shard = (
                    index.parse().with_context(invalid)?,
                    count.parse().with_context(invalid)?,
                );
            }
            _ => unreachable!(),
        }
    }
    ensure!(
        options.games > 0 && options.turns > 0 && options.jobs > 0,
        "--games, --turns and --jobs must be positive"
    );
    ensure!(
        !options.paired || options.games.is_multiple_of(2),
        "--paired requires an even --games"
    );
    ensure!(
        options.scenario != Scenario::Combat,
        "combat has no cities or settlers; choose a city conquest scenario"
    );
    let seeds = options.games / if options.paired { 2 } else { 1 };
    let (shard, shards) = options.shard;
    ensure!(
        shard > 0 && shard <= shards && shards <= seeds,
        "--shard requires 1 <= N <= M <= number of seeds"
    );
    ensure!(
        options.seed.checked_add((seeds - 1) as u64).is_some(),
        "seed range overflows u64"
    );
    if let Some(sides) = options.world_sides {
        ensure!(
            options.scenario == Scenario::World && (2..=Team::ALL.len()).contains(&sides),
            "--world-sides requires World and a count from 2 through 7"
        );
    }
    if options.trace {
        ensure!(options.games == 1, "--trace requires --games 1");
        env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info"))
            .format_timestamp(None)
            .try_init()?;
    }
    ensure!(
        !options.verify_sight || options.sight != SightMode::Live,
        "--verify-sight requires --sight cpu-cache or vulkan"
    );
    batch(&options)
}

#[derive(Default)]
struct Side {
    cities: usize,
    population: usize,
    units: usize,
}

fn play(options: &Options, index: usize, vulkan: Option<&VulkanSight>) -> Result<(String, u32)> {
    use std::fmt::Write as _;

    let (seed, swapped) = if options.paired {
        (options.seed + (index / 2) as u64, index % 2 == 1)
    } else {
        (options.seed + index as u64, false)
    };
    let (blue, red) = if swapped {
        (options.red, options.blue)
    } else {
        (options.blue, options.red)
    };
    let start = Instant::now();
    let mut game = GameState::new();
    if let Some(sides) = options.world_sides {
        game.settings.world_ai = sides - 1;
    }
    game.reseed(seed);
    game.switch_scenario(options.scenario);
    game.bot_policies[Team::Blue.index()] = blue;
    game.bot_policies[Team::Red.index()] = red;
    game.humans.clear();
    game.settings.instant_playback = true;
    game.settings.turn_transition = false;
    // Frontier reserves a Red scout for the local player in the sandbox.
    game.player_controlled_units.clear();
    let _sight = if options.sight == SightMode::Live {
        None
    } else {
        Some(
            SightCache::build(&game, vulkan, options.verify_sight)
                .with_context(|| {
                    format!("building sight cache for match {} (seed {seed})", index + 1)
                })?
                .activate(),
        )
    };
    let setup = start.elapsed();
    let mut planning = Duration::ZERO;
    let mut resolving = Duration::ZERO;
    let mut fingerprint = 0_u64;
    let mut city_owners = super::fast_hash::HashMap::default();
    let (mut captures, mut last_capture, mut breached_city_turns) = (0_u64, 0, 0_u64);

    let mut ever_owned_city = [false; Team::ALL.len()];
    let (sides, outcome, winner) = loop {
        if options.trace {
            for city in &game.cities {
                let garrison = city.interior.fighters.len();
                eprintln!(
                    "turn {} city {} {:?} at ({},{}) population {} command post {:.1} fighters {garrison}",
                    game.turn,
                    city.id,
                    city.team,
                    city.pos.q,
                    city.pos.r,
                    city.population,
                    city.interior.core_hp
                );
            }
        }
        let mut sides: [Side; Team::ALL.len()] = Default::default();
        let mut has_settler = [false; Team::ALL.len()];
        for city in &game.cities {
            if options.conquest_stats {
                if city_owners
                    .insert(city.id, city.team)
                    .is_some_and(|owner| owner != city.team)
                {
                    captures += 1;
                    last_capture = game.turn;
                }
                breached_city_turns += u64::from(city.interior.core_hp <= 0.0);
            }
            let side = &mut sides[city.team.index()];
            side.cities += 1;
            side.population += city.population;
            ever_owned_city[city.team.index()] = true;
        }
        for unit in game
            .units
            .iter()
            .flat_map(|unit| std::iter::once(unit).chain(&unit.cargo))
        {
            if unit.team.is_side() {
                sides[unit.team.index()].units += 1;
                has_settler[unit.team.index()] |= game.settlers.contains(&unit.id);
            }
        }
        let mut remaining = Team::ALL.into_iter().filter(|team| {
            let i = team.index();
            sides[i].cities > 0 || (!ever_owned_city[i] && has_settler[i])
        });
        match (remaining.next(), remaining.next()) {
            (Some(team), None) if sides[team.index()].cities > 0 => {
                break (sides, "city_conquest", Some(team));
            }
            _ if game.turn >= options.turns => break (sides, "turn_limit", None),
            _ => {
                let start = options.trace.then(Instant::now);
                game.resolve_turn_with_bot_order(options.reverse_planning);
                if let Some(start) = start {
                    planning += start.elapsed();
                    for unit in game.units.iter().filter(|unit| unit.team.is_side()) {
                        log::info!(
                            "{unit} at {:?}, move {:?}, attack {:?}",
                            unit.pos,
                            unit.planned_move,
                            unit.planned_attack
                        );
                    }
                }
                let start = options.trace.then(Instant::now);
                game.update_turn(0.0, false);
                if options.fingerprint {
                    fingerprint = fingerprint.rotate_left(7) ^ game.checksum();
                }
                if let Some(start) = start {
                    resolving += start.elapsed();
                }
            }
        }
    };
    if options.trace {
        eprintln!("setup {setup:?}, bot planning {planning:?}, turn update {resolving:?}");
    }
    let winner = winner.map_or(String::new(), |team| format!("{team:?}"));
    let mut rows = String::new();
    for (team, side) in Team::ALL.into_iter().zip(sides) {
        let policy = game.bot_policies[team.index()];
        write!(
            rows,
            "{},{seed},{},{},{outcome},{winner},{team:?},{},{},{},{}",
            index + 1,
            options.scenario.name(),
            game.turn,
            policy_name(policy),
            side.cities,
            side.population,
            side.units,
        )
        .expect("writing to a String cannot fail");
        if options.fingerprint {
            write!(rows, ",{fingerprint:016x}").expect("writing to a String cannot fail");
        }
        if options.conquest_stats {
            write!(rows, ",{captures},{last_capture},{breached_city_turns}")
                .expect("writing to a String cannot fail");
        }
        rows.push('\n');
    }
    Ok((rows, game.turn))
}

fn batch(options: &Options) -> Result<()> {
    let balance::Balance {
        damage,
        health,
        yields,
        work,
    } = options.balance;
    eprintln!(
        "balance percentages: damage={damage} health={health} tile_yields={yields} work={work}"
    );
    let start = Instant::now();
    let vulkan = (options.sight == SightMode::Vulkan)
        .then(VulkanSight::new)
        .transpose()?;
    let (shard, shards) = options.shard;
    let matches_per_seed = if options.paired { 2 } else { 1 };
    let seeds = options.games / matches_per_seed;
    let first = (seeds / shards * (shard - 1) + (shard - 1).min(seeds % shards)) * matches_per_seed;
    let games = (seeds / shards + usize::from(shard <= seeds % shards)) * matches_per_seed;
    let jobs = options.jobs.min(games);
    let next = AtomicUsize::new(0);
    let results = thread::scope(|scope| {
        let workers: Vec<_> = (0..jobs)
            .map(|_| {
                let next = &next;
                let vulkan = vulkan.as_ref();
                thread::Builder::new().spawn_scoped(scope, move || {
                    balance::with_balance(options.balance, || {
                        std::iter::from_fn(|| {
                            let index = next.fetch_add(1, Ordering::Relaxed);
                            (index < games).then(|| first + index)
                        })
                        .map(|index| play(options, index, vulkan).map(|result| (index, result)))
                        .collect::<Result<Vec<_>>>()
                    })
                })
            })
            .collect::<io::Result<_>>()?;
        let mut results = Vec::with_capacity(games);
        for worker in workers {
            results.extend(
                worker
                    .join()
                    .map_err(|_| anyhow::anyhow!("simulation worker panicked"))??,
            );
        }
        Ok::<_, anyhow::Error>(results)
    })?;
    let mut results = results;
    results.sort_unstable_by_key(|(index, _)| *index);
    let mut out = BufWriter::new(io::stdout().lock());
    writeln!(
        out,
        "match,seed,scenario,turns,outcome,winner,side,policy,cities,population,units{}{}",
        if options.fingerprint {
            ",fingerprint"
        } else {
            ""
        },
        if options.conquest_stats {
            ",captures,last_capture,breached_city_turns"
        } else {
            ""
        }
    )?;
    let mut turns = 0_u64;
    for (_, (rows, count)) in results {
        out.write_all(rows.as_bytes())?;
        turns += u64::from(count);
    }
    out.flush()?;
    if let Some(vulkan) = vulkan {
        vulkan.report();
    }
    let seconds = start.elapsed().as_secs_f64();
    eprintln!(
        "{games} matches, {turns} turns, {jobs} workers in {seconds:.2}s ({:.1} matches/s, {:.1} turns/s)",
        games as f64 / seconds,
        turns as f64 / seconds
    );
    Ok(())
}
