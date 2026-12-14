# Why World matches run out of turns

## Longer games with the current rules

The two-side batch played Frontier Mobilization against Expand Early on
64 paired seeds, starting at 61000. The five-side batch used the same
two policies and three Standard bots on 16 paired seeds starting at 61100.
Each match ran until conquest or turn 360. Earlier rows count conquests
that had already happened at each cutoff in those same runs.

| Turn cap | Two-side conquests | Two-side simulated turns | Five-side conquests |
| ---: | ---: | ---: | ---: |
| 100 | 1 / 128 | 12,792 | 0 / 32 |
| 180 | 6 / 128 | 22,764 | 0 / 32 |
| 220 | 9 / 128 | 27,625 | 0 / 32 |
| 300 | 14 / 128 | 36,944 | 0 / 32 |
| 360 | 15 / 128 | 43,776 | 0 / 32 |

Raising the cap from 220 to 360 added about 58% more turns for six more
conquests. The last 60 turns added 6,832 simulated turns for one conquest.
Of the 113 two-side matches that capped, 110 had at least one breached
city turn, 91 had a lead of five or more cities, and 19 had one side down
to its last city. Nineteen is a subset of the capped matches, regardless
of whether a breach was observed. Neither a city lead nor a breach is
counted as a win.

A separate 512-match screen on 256 paired seeds starting at 61500
finished 47 matches at turn 180, up from 27 by turn 100. It took
88,299 simulated turns. Frontier Mobilization won 27 of the final
conquests and Expand Early won 20.

```powershell
cargo run --release -- simulate --scenario world --world-sides 2 --seed 61000 --games 128 --turns 360 --paired --blue frontier-mobilization --red expand-early --conquest-stats > long-two.csv
```

## A reproducible blockade

With Frontier Mobilization on Blue and Expand Early on Red, seed 52009
reached turn 450 with Red owning 17 cities and 272 units against Blue's
last city and two exterior units. Blue's last command post had been
breached since turn 190. Several attackers repeatedly chose the same
interior destination, including the empty command post tile. The resolver
rejects moves when multiple units claim the same tile, so they blocked one
another even when no defender remained inside.

A local experiment reserved destinations among allied interior bots.
Reservations alone finished this replay on turn 183. The combined variant
also allowed a bot to attack a defender occupying a breached command post.
On 16 paired seeds starting at 52000, the combined variant finished
26 of 32 matches at a 450-turn cap, up from 4 of 32. It preserved all four
original conquest winners, and the batch required 8,704 simulated turns
instead of 13,451. The experimental bot rules were kept out of the PR.

| Batch | Baseline finishes | Reservations only | Reservations + defended-center targeting |
| --- | ---: | ---: | ---: |
| 52000–52015, 450 turns | 4 / 32 | 27 / 32 | 26 / 32 |
| 63000–63015, 330 turns | 4 / 32 | 19 / 32 | 19 / 32 |

Reservations alone cut the first batch to 8,528 simulated turns, down
37%. On the fresh seeds, reservations alone cut total turns from
9,820 to 8,225, down 16%. The combined variant took 8,203 turns and
preserved all four original winners.

## Strategic experiment

A local Siege Campaign bot used Frontier Mobilization's economy and
concentrated a group of at least three fighters near a known enemy city if
its local strength justified the attack. At a 300-turn cap on paired seeds
starting at 57000, it went 4 wins, 1 loss, 35 caps against Frontier
Mobilization and 2 wins, 2 losses, 28 caps against Expand Early under the
current interior AI. With the combined interior change, the identical
40-game Frontier comparison finished 28 games instead of five and had a
conquest score of 15–13. The drop from 11,546 to 9,762 turns shows that
both strategies benefit from finishing the siege. The matchup provides
little evidence of dominance by the coordinated offensive.
Against Expand Early with the same interior change, Siege Campaign
went 11–12 with nine caps, down from 28 caps on the original AI.

## Resolver throughput and parity

The shared resolver indexes positions for collision checks and stops
move validation as soon as it finds a path to the one requested hex.
Headless turns also skip player-only updates. An earlier implementation
of the cleanup matched 20 paired two-side runs through turn 120.
The final optimized build matched baseline CSV and cumulative turn
fingerprints on both 250-turn workloads below.

These ranges are from alternating one-worker release replays on seed 1600.
Other local simulations ran during some passes, so treat the wall-clock
gains as estimates.

| World size | Baseline wall time | Optimized wall time |
| --- | ---: | ---: |
| Two sides | 1.99–4.04 s | 2.06–2.15 s |
| Five sides | 8.51–9.43 s | 8.13–8.39 s |

The five-side replay ran faster in both comparison pairs. The two-side
timings were inconclusive. The reduction in turns from resolving the
interior blockage is the largest measured throughput gain in this study.
