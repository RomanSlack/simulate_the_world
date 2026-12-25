# Second check: tintic, mutual, big-cottonwood, ophir, limestones

Lane vt-rock-quartzite, 2026-12-25. Work in progress. Forms and tables read from `origin/swarm/rock-*`; col-rocks' copies are equal to them.

## Wrong or missing, worst first

1. **Big Cottonwood, contact table `OLYMPUS`: the argillite under the Mutual is missing.** The form has quartzite from -230 to +30 m.
   In the UGS polygons the base of the Mutual touches argillite (Zbcs) over 1,348 m and quartzite over 0 m between 1,200 m west and 800 m east
   of the summit, and the unit text of Zm names "the argillite unit". On 1 m lidar every one of 130 strips of 10 m along strike
   (800 m west to 500 m east) crosses it. It bends by 130 m against the engine's plane, so the lane's vote in 10 m steps over 800 m of strike hid it.
   With a bent band 24 m thick the map agreement for -200 < s < 320 m goes from 0.878 to 0.919, and argillite found from 0 to 53 %.
2. **Ophir and limestones: another hash.** Their `pcg3d` shifts after both rounds, procgen-core's (CPU and Slang) after the first only.
   ophir.rs says "as in the shaders". A port would choose other chips and beds than the CPU. With the right hash all their tests pass (run).
3. **Gardison beds.** The map of Neffs Canyon says "medium- to very thick bedded"; the form follows the Cottonwoods' "mostly less than a foot thick".
   Both sources say what they say; the table does not mention the conflict.
4. **Dips.** Ophir: four symbols lie on the shale itself, mean 44.7 toward 333.2 (row 47.4, 342.5 from the Tintic; the table says not measured).
   Gardison: five symbols, 39.6 toward 323.3 (row 44, 330).
