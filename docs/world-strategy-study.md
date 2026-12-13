# World bot strategy study

The best two-side candidate was **expand early**. It tries to train the
first legal, affordable settler at population 3 instead of waiting for 4.
It led on final city count against every opponent in the confirmation
round. Most matches reached the cap, so the result supports an expansion
advantage, with too few conquests to establish a dominant winning strategy.

## Screening

Each row is 64 matches on two-side World maps, seeds 100 through 131,
with the policies swapped once per seed and a cap of 180 turns.
City difference is the mean at match end, including conquests and timeouts.
The standard row compares Blue to Red as a check on the set of maps.

| Policy against standard | Wins | Losses | Cap | Mean city difference |
| --- | ---: | ---: | ---: | ---: |
| Standard | 8 | 6 | 50 | -0.69 |
| Melee first | 7 | 5 | 52 | -0.02 |
| Ranged first | 3 | 8 | 53 | -1.77 |
| Expand early | 5 | 2 | 57 | +2.13 |
| Grow first | 4 | 8 | 52 | -2.25 |
| Siege first | 7 | 6 | 51 | +0.17 |

## Confirmation

Each two-side row repeats the pairing on fresh seeds 900 through 931 with
a cap of 220 turns. The five-side row uses seeds 900 through 915 with three
additional standard bots and a cap of 180 turns. It compares the city
counts of the two focal seats.

| Expand early against | Sides | Wins | Losses | Cap | Mean city difference |
| --- | ---: | ---: | ---: | ---: | ---: |
| Standard | 2 | 3 | 2 | 59 | +2.67 |
| Melee first | 2 | 5 | 4 | 55 | +1.11 |
| Siege first | 2 | 5 | 1 | 58 | +2.69 |
| Standard | 5 | 0 | 0 | 32 | 0.00 |

Early expansion's city lead did not carry over to the five-side sample.
Keep the standard AI as the default while multiplayer strategy gets more testing.

```powershell
cargo run --release -- simulate --scenario world --world-sides 2 --games 64 --turns 220 --seed 900 --paired --blue expand-early --red standard > matches.csv
```

## Cities opening and speed

The attack planner now uses the starting position for units that fire before
moving, including troops gathering outside a den. Before that fix, Blue's
ranged unit in Cities tried a turn 2 shot that would only be in range after
its move. With the fix, the illegal plan disappears and Red still wins on
turn 10.

In a diagnostic build, reversing Red's coordinate tie breaks for troop
targeting and movement made the first ranged and siege orders mirror Blue's.
Both sides moved those troops away from the pass, and the game reached the
100-turn cap. This isolates a source of opening bias. A general tie policy
for the production AI still needs its own evaluation.

The AI's ring search now reuses its buffers and skips passability queries
for visited cells. The isolated change produced identical CSV for 24
two-side World matches and 2,636 turns. It took 11.30 seconds instead of
11.65 seconds in that comparison. Other local jobs were active, so treat
the timing as an estimate.
