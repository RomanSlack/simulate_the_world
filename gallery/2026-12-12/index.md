# 2026-12-12

- `1064-geology-quartzite-far-cracks.jpg`: **live engine** (L40S, `--rock`, field v17, vv014 pose, face crop 700x500 of 1920x1285). Left: the photo vv014. Middle: 1063 (12 m bed packages drawn as diagonal stripes across the face). Right: geology-0001 now. The packages fade out from 1.5 to 2.5 km until the bed dip is measured. Open cracks along both joint sets (16 and 14 m apart, 1 to 3 m wide, broken along half their length) show only where a set's trace runs near the fall line. The far lichen patches are softer. Rock p95/p5 25.6 (1063: 26.8, photo 33.5).
- `1065-geology-vv014-blotch-source.jpg`: **live engine** (L40S, vv014 pose, face crop), a diagnostic sheet.
  - Top left: the photo.
  - Top right: `--rock --no-rock-material`. The 50 to 100 m olive blotches and the diagonal banding are already there.
  - Bottom left: geology-0001 now, with sun-shaded cracks and joint blocks.
  - Bottom right: a temporary resolve edit (not committed) that draws rock over every rock cell, with the material off. The blotches and banding vanish.
  - Source: the class 1 rest composite (`e x rock + (1 - e) x crown` washes dark crowns to olive). forest1 fixes it on trees-conifer 0024. Band powers: `layers/geology/tools/vv014_spectrum.py`.
