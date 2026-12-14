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
