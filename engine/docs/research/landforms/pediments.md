# Pediments and old alluvial surfaces, 32 m to 1 m

Lane `form-pediments` (stream 41, not used), 2026-12-25. **No generator of its own:** the old ground is one parameter, `old`, in `layers/terrain/src/landforms/fans.rs` of form-fans.
**M** measured here or by the source, **D** derived, **E** estimate.

## What the lidar shows (M)

UGRC 2013 bare earth, 0.5 m, UTM 12 N, windows of 128 m. The same smooth surface (Catmull-Rom through 32 m block means) is taken off lidar and generator. RMS relief in cm by block size:

| Quiet windows | Fall, deg | 1 m | 2 m | 4 m | 8 m |
|---|---|---|---|---|---|
| Used for the choice: 17 on tiles 419 4473, 421 4463, 422 4462 | 4.8 | 1.91 | 2.66 | 3.93 | 5.47 |
| Held out: 4 on tile 431 4438 | 7.8 | 2.51 | 3.75 | 5.19 | 7.55 |
| Held out: 14 on tile 420 4446 | 1.55 | 1.40 | 1.83 | 2.58 | 3.23 |
| Generator, `old` = 1 | 7.8 | 2.13 | 3.02 | 4.91 | 7.07 |
| Generator, `old` = 1 | 1.55 | 0.94 | 1.34 | 2.18 | 3.14 |

- "Quiet" is a rule, not a taste: blocks of 4 m hold at most 6 cm, scaled to 7 degrees of fall by the square root of the slope. So the numbers say how the quiet ground is built, not that quiet ground exists; that is in the next line.
- 34 of 236 windows on six fan tiles are that quiet (14 %), 37 % are under 9 cm. They lie together in patches of about 250 to 900 m, most of them on 422 4462.
- What is left there: faint swales down the fall, 15 to 40 m apart (E, by eye), and lumps of 2 to 6 m (shrub mounds by their look, E). No levees, lobes or cut channels.
- **Height above the nearest channel does not tell old from young here:** rank correlation with 4 m relief -0.16 over 126 windows (p = 0.07; channels from 5 ha, 1 km tiles, so the drainage is cut off at the edges). On a fan that height mostly counts the way down to the channel. Therefore `old` is not taken from `Site::above_channel`.
- The lidar noise is about 1 cm at 0.5 m blocks (E, from the flattest windows), so that size is not compared.
- A true pediment, bedrock cut smooth, is not among these tiles as far as I can see. All of this is alluvium, much of it washed by Lake Bonneville.

## Process and law

Flows build bars and swales; after the channel leaves, creep, rain splash and dust level them and a pavement forms. [Frankel and Dolan 2007](https://calm.geo.berkeley.edu/ncalm/pdf/Frankel_Dolan_2007_JGR.pdf) (opened, Death Valley): bar and swale relief 0.5 to 1.5 m in active channels, 0.25 to 0.75 m, then 0.1 to 0.5 m on older surfaces, a plane with little or none at about 70 ka; 0 to 0.25 m on still older ones, which gullies then turn into rounded hills. Those gullies are the work of form-washes and form-gullies.

## The parameter

`aged(s, seed, pebbles, old)`: lobes, levees and fresh channels fade with `1 - old`; swales with their shallow channels keep 0.3 of their height; lumps get 1.3 times theirs; bars stay. `old(s, seed)` is a slow streak field on level 14 (0.5 km cells), cut so that 15 % of the ground is fully old and 36 % at least a tenth (lidar: 14 % and 37 %). Cost: 9 hash calls and 1 square root more per call (36 to 45). It changes slowly: a page may take it once per level-18 cell and interpolate.
If a geology map with ages (Qafo, Qafy) ever reaches `Site`, use that for `old` instead.

## Tests

In `fans.rs`: old ground against the two held-out tiles (margin a quarter, set before the run), share of old ground (5 points). Both seen to fail: swales at full height give +53 % at 4 m; the first cut of the field gave 31 % instead of 37 %.
The fan test of form-fans now draws its patches from ground with `old` = 0 and still passes, with the numbers it had.

## What misses

- On the flat tile blocks of 1 and 2 m are 33 % and 27 % too quiet; not asserted in the test. `weight` is 0.14 there, so little of the generator shows.
- Swales are longer and more parallel than in the lidar.
- 420 4446 is a very gentle fan toe or lake plain, not a pediment.

## Tried

- Gain 0.65 on the whole old form: right loudness at 4 m, but swales 30 to 40 % too high at 8 and 16 m and lumps a quarter too low. Dropped.
- Swales 0.4, bars and lumps 1.3, chosen on five windows of 419 4473 alone: within 11 % there, but +25 % and +37 % at 4 and 8 m on 421 4463 and 422 4462, over the margin. Those 12 windows then joined the choice, and 431 4438 and 420 4446 became the held-out tiles. Their raw numbers had been on my screen in a first scan, but no choice used them.
