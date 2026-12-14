# Headless bot matches

Build once with `cargo build --release`, then run the release executable.
The standard build still needs the shader compiler (see the repository README).
The simulator runs without a display, GPU, Vulkan device, or network session.

```powershell
.\target\release\vulkan_engine.exe simulate --scenario cities --games 1000 --turns 100 --seed 42 --blue melee-first --red ranged-first --paired > matches.csv
```

`simulate --help` lists the options. By default, the runner uses the
available CPU threads. Use `--jobs` to limit concurrency. It writes CSV in
match order to stdout and reports elapsed time and throughput on stderr.
Changing the thread count does not change the results.

For large runs, give every machine the same executable and match options,
and a different `--shard N/M` value. Shards cover contiguous ranges of
match IDs and keep both matches of a paired seed together. Concatenate the
CSV rows in shard order, keeping only the first header. Shards can also
be run separately on one machine to save completed batches as you go.

The shard driver saves completed CSVs and skips them on retry. Use `1/1`
on one computer, or assign `1/2` and `2/2` to two computers with the same
release binary and options. Keep each machine's output directory local,
then collect the CSVs. The manifest records the executable hash and
arguments. If a terminated driver leaves a `.lock` file, remove it only
after confirming that shard's simulator process has stopped.

```powershell
node tools/sim-shards.mjs .\target\release\vulkan_engine.exe .\results 8 1/1 -- --scenario world --world-sides 2 --games 512 --turns 500 --seed 81000 --paired
```

```powershell
.\target\release\vulkan_engine.exe simulate --scenario world --world-sides 2 --games 10000 --turns 120 --seed 1000 --paired --blue expand-early --red standard --shard 1/10 > shard-01.csv
```

`--fingerprint` adds a cumulative checksum of the resolved turns to each
match. Use it when comparing worker counts or verifying an optimization
against another build of the same toolchain. It uses the multiplayer
checksum and covers more state than the result columns. It adds work on
every turn, so omit it when measuring ordinary batch throughput.

### Experimental Vulkan visibility

On the GPU experiment branch, `--sight vulkan` computes each generated
board's short-range line-of-sight masks in a Vulkan compute shader at
match setup. It uses a compute queue without creating a window. The CPU
uses the masks for bot visibility throughout the match. Terrain features
such as forests may change, but the mountains that block these sight rays
are fixed. Sight sources, their ranges, worked tiles, fog memory, bot
decisions, and turn resolution come from the shared game code.

Use `--sight live` for the default visibility rules or `--sight cpu-cache`
to isolate the effect of caching from the Vulkan precompute. For parity,
compare output with `--fingerprint` and add `--verify-sight` in either
cache mode. Verification also checks the active visibility set at every
bot planning phase, and checks every precomputed ray on Vulkan.

```powershell
.\target\release\vulkan_engine.exe simulate --scenario world --world-sides 2 --games 16 --turns 250 --seed 81000 --paired --blue frontier-mobilization --red expand-early --sight vulkan --verify-sight --fingerprint
```

### Balance sweeps

The release executable can change one or more simulation parameters without
recompiling. All four flags accept whole percentages from 25 through 400,
default to 100, and apply to every side in the batch. The runner prints
the effective percentages to stderr. Keep that log with the CSV.

| Flag | What it scales |
| --- | --- |
| `--damage-pct` | Damage from the shared combat formula, including interior combat and retaliation |
| `--health-pct` | Base unit maximum and starting HP, including animals and interior copies |
| `--yield-pct` | Each raw tile good after bonuses, rounded to a whole good before delivery. City center income is separate. |
| `--work-pct` | Work per turn on city and Barracks queues, rounded to a whole work unit. Worker jobs and research are separate. |

Use the same seed range, policies, sides and cap for control and treatment.
Keep the two seats paired and score conquests independently from capped
games. For example, compare this with a run that omits `--damage-pct 125`:

```powershell
cargo run --release -- simulate --scenario world --world-sides 2 --games 100 --turns 500 --seed 82000 --paired --blue frontier-mobilization --red expand-early --damage-pct 125 > damage.csv
```

`--conquest-stats` appends match-wide capture count, the last capture's
turn (zero if none), and breached city turns. A city contributes one
breached city turn when its command post is still breached at the end
of a turn. These fields repeat for each side row; count them once per match.

In bot matches, the shared turn resolver skips player fog refreshes,
camera and animation updates, and player queue replanning.

The runner uses the live game's scenario setup, AI planner, and turn resolver.
Every seat is controlled by the AI, including during city assaults.
`standard` is the ordinary AI. `melee-first` and `ranged-first` change
which basic Barracks troop it tries first. `expand-early` and `grow-first`
change the population threshold for training settlers from 4 to 3 or 6.
`siege-first` raises the permitted share of siege troops from one in
three to one in two, with the usual price and enemy city checks.

Compound policies also change how the AI spends and reacts to contact:

- `land-grab` settles at population 3, prioritizes wood once it reaches
  that size, and puts Canneries and Mills ahead of military support
  buildings. A safe city can defer new troop orders to afford a settler.
- `armed-expansion` settles at 3 once it has a troop, funds troops in
  parallel, and researches siege first once research begins.
- `industrial-defense` waits until population 6 and three troops to
  settle. It favors metal, Melee, and hospitals near damaged troops.
- `adaptive-expansion` follows siege research like armed expansion, but
  settles at 3 in safety and waits until 6 when the city sees a nearby
  enemy and the side has fewer than two troops.
- `frontier-mobilization` keeps the adaptive settlement rule but moves
  siege research to the point when an enemy city is known. Threatened
  cities favor metal, while safer ones favor food.
- `selective-expansion` pushes for three cities before raising the
  settlement threshold to 6. After enemy cities are known, its cities
  of population 4 and above favor metal and its research favors siege.
With `--paired`, each seed runs twice with the two policies on opposite sides.
The World scenario can have more than two sides, with standard bots in the
other seats. The Cities scenario gives a two-sided matchup.

In the simulator, a side wins by taking every rival's last city, including
cities founded during the match. A side that starts with a settler stays
in contention until it loses that settler or founds its first city. The
Combat scenario has no cities or settlers and is unavailable in this mode.
The default cap is 100 turns, configurable with `--turns`.
The CSV includes one row
per side slot, including empty slots. Each row includes its assigned policy
and final cities, total population, and unit count (including embarked units).
Filter for `outcome=city_conquest` to count wins by the `winner` column
(count each match once). A `turn_limit` result has no winner. Compare
city count, population, and units at the cap to see where stalemates favored
one side without counting those matches as wins.

## Investigating a match

```powershell
.\target\release\vulkan_engine.exe simulate --scenario cities --games 1 --trace 2> cities.log
.\target\release\vulkan_engine.exe simulate --scenario cities --games 1 --trace --reverse-planning 2> cities-reversed.log
.\target\release\vulkan_engine.exe simulate --scenario world --world-sides 2 --games 12 --turns 600 --seed 42 > world.csv
```

The trace shows unit positions and planned orders, the normal combat and
economy log, city ownership and command post health after each turn, and
time spent setting up, planning, and updating turns. Set `RUST_LOG=off`
to suppress the gameplay log when measuring phase timings. Trace mode is
limited to one match so logs stay readable.

`--reverse-planning` changes the order in which the bots make decisions.
Combat still uses the normal simultaneous steps by unit type. Use
`--world-sides` to set the number of players on a generated World map.
With two sides, both seats use the selected policies and there are no
additional standard bots.

See the [World bot strategy study](world-strategy-study.md) for paired
benchmarks and the Cities opening investigation.

See the [World conquest study](world-conquest-study.md) for longer match
results, throughput checks, and the city capture blockage.

## Scaling tournament runs

On an 8-core, 16-thread Ryzen 7 5800X3D, a release batch of 128 paired
two-side World matches (seed 71000, 60-turn cap) took 8.03–10.02 s
with one worker, 1.49–1.54 s with eight, and 1.07 s with sixteen.
All worker counts produced identical CSV. Use several worker counts on
your own workload before choosing one, then distribute independent shards
across machines if one machine is too slow.

A GPU experiment should start with a measured bottleneck, such as batched
sight or path queries, and include board packing and CPU/GPU transfers in
its timing. Existing World traces put substantial time in both planning
and turn resolution. Even making the entire planning phase free would
not deliver a 10x speedup in those traces. A larger gain on one machine
would require changes across multiple phases and keeping much more board
state on the device, which risks maintaining a second rules engine.
Use fixed seeds and turn fingerprints to check any prototype against the
production resolver. See [NVIDIA's guide to minimizing transfers](https://docs.nvidia.com/cuda/cuda-c-best-practices-guide/index.html#data-transfer-between-host-and-device).
