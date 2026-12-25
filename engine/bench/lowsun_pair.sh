#!/bin/bash
# Pod: the low sun views without and with the long shadow field (ADR 0170), same binary.
# Usage: tools/remote bench/lowsun_pair.sh BIN TAG "name name ..."; writes /root/light-b2-out/TAG/
# {off,on}/NAME.jpg and NAME-ab.jpg (off above on, middle half of the height) for the wide views.
set -uo pipefail
export BIN=$1; O=/root/light-b2-out/$2; mkdir -p "$O"
STW_LONG=0 bench/lowsun_set.sh "$O/off" "$3"
STW_LONG=1 bench/lowsun_set.sh "$O/on" "$3"
python3 - "$O" $3 <<'P'
import sys
import numpy as np
from PIL import Image
o, names = sys.argv[1], sys.argv[2:]
for n in names:
    try:
        a, b = (np.asarray(Image.open(f"{o}/{k}/{n}.jpg").convert("RGB")).astype(float) for k in ("off", "on"))
    except OSError as e:
        print(n, "missing", e)
        continue
    d = (b - a).mean(2)
    print(f"{n}: mean change {d.mean():+.2f} of 255, darker by over 8 on {100 * (d < -8).mean():.2f} %, lighter by over 8 on {100 * (d > 8).mean():.2f} %")
    Image.fromarray(np.clip(128 + 2 * d, 0, 255).astype("uint8")).save(f"{o}/{n}-diff.jpg", quality=85)
P
grep -h "long_shadow" /dev/shm/light-b2/*/log.txt | tail -8
