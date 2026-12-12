#!/bin/bash
# Crown stats on the fixed crops of a crown_shots.sh run.
#   crown_crops.sh RUN_DIR [MASK_DIR]   (RUN_DIR holds <view>/shade/shot.png; masks from
#   MASK_DIR/<view>/mask/shot.png, default RUN_DIR)
# Crops (1920x1080, fov_y 40): creeknear right ~20 m, left ~55 m, middle group ~115 m;
# creek ~230 m (tree heights in px against 12 to 18 m trees).
T=$(dirname "$0")/crown_stats.py
R=${1:?run dir}; M=${2:-$R}
K="C_mean h_mean C_bright h_bright C_dark h_dark L_bright L_dark p75_p25 dark_frac clump hole_frac"
crop() {
  [ -f "$R/$1/shade/shot.png" ] || return 0
  python3 $T "$R/$1/shade/shot.png" $3 --mask "$M/$1/mask/shot.png" --json | python3 -c "
import json,sys; d=json.load(sys.stdin); print('$2'.ljust(13), ' '.join(f'{k}={d[k]:.2f}' for k in '$K'.split() if k in d))"
}
crop creeknear near20 "1520 0 1920 384"
crop creeknear near55 "0 264 304 544"
crop creeknear mid115 "696 384 1200 544"
crop creek far230 "800 470 1400 570"
crop creek_g far230_g "800 470 1400 570"
crop creek_back back230 "0 300 1920 600"
