# Ribs and buttresses on rock faces

Lane form-ribs, 2026-12-25. Work in progress: the generator is `layers/terrain/src/landforms/ribs.rs`, not yet checked on the test windows.

## Measured on the lidar (Mount Olympus quartzite, 256 m windows, 32 m block means taken out, ground over 45 degrees)

Fit windows (UTM 12 N): E435082 N4501078, E434506 N4500886, E436618 N4500310. Test windows: E434890 N4501462, E435466 N4500310.

- **The lines of the relief follow two fixed plane sets, not the fall.** Mean cosine of twice the angle between line and trace (1 is exact), test windows, bands of 8 and 16 m: planes 65 toward 340 and 90 toward 107.9 give 0.85 and 0.88. The same pair turned to other azimuths gives 0.39. The fall gives -0.21 and -0.28.
- The second set is joint set B of the drawn cracks. The first was fitted. The mapped beds (52.7 toward 340.1) in its place give 0.58 and 0.56, against 0.45 turned.
- **Crest and hollow mirror each other:** skewness across the fall is near 0 in ten windows (each within about 0.45), and rib and gully lines are equally long, about 1.2 times the band.
- Relief does not grow with the run of slope above: 16 m band 2.07, 1.99, 1.91, 1.53, 1.84 m for fifths from 16 to 1160 m.
- Not shown for granite: a pair fitted on three Hogum windows failed on three others (0.46 and 0.28, turned pairs 0.5).

## Tried

- Even blocks, long along the 80/100 planes: numbers near, but the hillshade was pleated cloth, the known fault.
- Broken patches and squared offsets: alone, near the lidar's relief at 1 to 16 m on the fit windows; ledges on top make it too rough. F2 still streaky.
- Slabs along the 65/340 planes instead: not measured yet.
