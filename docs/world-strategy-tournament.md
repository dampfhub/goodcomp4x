# World strategy tournament

This experiment compares plans that coordinate settlers, military spending,
research, citizen priorities, and building choices. See the
[policy descriptions](headless.md) for the exact choices they change.

Every map seed is played twice with the policies swapped between Blue and Red.
Both sides use the production AI and game rules. A timeout has no winner.
Mean city difference is the focal policy's city count minus its opponent's
at the end of a match. City leads describe territorial results and do not
count as conquests.

## Screening

Five policies played a complete round robin. Each matchup used 80 World map
seeds from 31000 through 31079 and a 125-turn cap. The first policy in each
row is the focal one.

| Policy | Opponent | Wins | Losses | Caps | Mean city difference |
| --- | --- | ---: | ---: | ---: | ---: |
| Expand early | Land grab | 2 | 3 | 155 | +0.06 |
| Expand early | Armed expansion | 7 | 2 | 151 | +0.16 |
| Expand early | Industrial defense | 11 | 4 | 145 | +1.96 |
| Expand early | Adaptive expansion | 6 | 2 | 152 | +0.14 |
| Land grab | Armed expansion | 5 | 2 | 153 | -0.26 |
| Land grab | Industrial defense | 12 | 1 | 147 | +1.88 |
| Land grab | Adaptive expansion | 5 | 2 | 153 | -0.26 |
| Armed expansion | Industrial defense | 7 | 4 | 149 | +1.70 |
| Armed expansion | Adaptive expansion | 6 | 6 | 148 | -0.03 |
| Industrial defense | Adaptive expansion | 3 | 7 | 150 | -1.71 |

The delayed industrial opening lost ground against all four opponents.
Land grab converted some games to conquest against armed and adaptive
expansion even though it trailed them in final city count. The tight results
against the simple expansion benchmark suggested refining when to mobilize
instead of assuming earlier siege research paid for itself.

## Refinement

Frontier mobilization preserves early settlement but waits for a known enemy
city before prioritizing siege research. Selective expansion uses that
research trigger and raises the settlement threshold after the third city.
They competed on new seeds starting at 41000 with a longer cap.

| Policy | Opponent | Wins | Losses | Caps | Mean city difference |
| --- | --- | ---: | ---: | ---: | ---: |
| Frontier mobilization | Expand early | 9 | 8 | 239 | +0.31 |
| Selective expansion | Expand early | 9 | 5 | 242 | -0.73 |
| Land grab | Expand early | 6 | 14 | 236 | -0.21 |
| Frontier mobilization | Land grab | 11 | 6 | 239 | +0.23 |
| Selective expansion | Frontier mobilization | 7 | 8 | 241 | -0.85 |

Each row used 128 paired seeds and a 160-turn cap. Frontier mobilization
held more cities than both opponents with a positive conquest record.
Selective expansion traded territory for a small conquest edge against
the benchmark, then lost ground against frontier mobilization.

## Holdout

The two-side holdout used 256 paired seeds from 52000 through 52255
and a 220-turn cap. Frontier mobilization's conquest margin over expand
early was 1.56 percentage points. A 95% interval from resampling whole
seed pairs was -0.78 to +3.91 points. That margin is too uncertain to
justify replacing the default.

| Policy | Opponent | Wins | Losses | Caps | Mean city difference |
| --- | --- | ---: | ---: | ---: | ---: |
| Frontier mobilization | Expand early | 38 | 30 | 444 | -0.33 |
| Land grab | Expand early | 26 | 31 | 455 | -0.63 |
| Selective expansion | Expand early | 36 | 34 | 442 | -1.95 |
| Frontier mobilization | Standard | 12 | 11 | 233 | +1.11 |

The standard comparison used 128 separate paired seeds starting at 54000
and a 180-turn cap. Frontier mobilization had a territorial advantage
over standard and a nearly even conquest record. Selective expansion's
much lower city count argues against a blanket pause after the third city.

Two five-side matchups used 128 paired seeds starting at 53000 and a
180-turn cap. The three other seats used standard. All 512 matches hit
the cap. Against its focal opponent, frontier mobilization averaged
0.20 fewer cities and land grab averaged 0.52 fewer than expand early.

Across all 5,184 matches, early expansion remained the most reliable
territorial plan. Frontier mobilization is the candidate to develop for
conquest, with its longer two-side results still compatible with a tie.
Keep both available for future experiments and keep the standard default.

## Reproducing a matchup

```powershell
cargo run --release -- simulate --scenario world --world-sides 2 --games 512 --turns 220 --seed 52000 --paired --blue frontier-mobilization --red expand-early > matches.csv
```

Group the CSV by match ID before counting winners, because each match has
a row for every side slot. Use the policy column to attribute the first
and second match on each seed after the swap. In games with extra standard
bots, a win by a third side is a separate outcome.
