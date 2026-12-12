#!/bin/bash
# Herb statistics table: reference photo bands vs render bands (grass-0004).
# Usage: layers/grass/tools/herb_table.sh RENDER_DIR [more RENDER_DIRs]
R=${STW_DATA:-/data/stw}/refs/valley-view/herb
specs=("$R/h008.jpg:0.55:1.0" "$R/h005.jpg:0:1" "$R/h049.jpg:0.55:0.95" "$R/h050.jpg:0.40:0.62:0.10:0.90")
for d in "$@"; do specs+=("$d/stand.png:0.6:1.0" "$d/feet.png:0:1" "$d/a100.png:0.3:1.0" "$d/a1000.png:0.3:1.0"); done
python3 "$(dirname "$0")/herb_stats.py" "${specs[@]}" | python3 -c "
import json,sys
keys=['share_bare','share_shadow','share_green','share_cured','share_flower','chroma_p50','variety_ab','entropy_ab','cv_L_6','cv_L_48','patch_slope','green_patch_per100k']
print('%-34s'%'band'+''.join('%9s'%k.replace('share_','')[:9] for k in keys))
for l in sys.stdin:
    d=json.loads(l); n=d['spec'].split('/'); print('%-34s'%('/'.join(n[-2:])[:34])+''.join('%9s'%(round(d[k],3) if isinstance(d[k],float) else d[k]) for k in keys))
"
