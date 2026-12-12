#!/bin/bash
# Grass CPU while walking (live replay of apps/stw/scripts/valley-walk-look.txt, owner flags):
# per-frame grass_cpu_ms from the stats. Usage (pod): tools/remote ./layers/grass/tools/hitch.sh
set -e
cargo build --release -p stw-app 2>&1 | tail -1
mkdir -p out/grass/hitch
tools/gpu-lock --shared $CARGO_TARGET_DIR/release/stw --headless --input-script apps/stw/scripts/valley-walk-look.txt --stand 40.701214,-111.858794,156,2 --utc 2012-06-25T21:00 --grass --clouds --trees --materials analytic --stats out/grass/hitch/stats.jsonl > out/grass/hitch/log.txt 2>&1 || tail -5 out/grass/hitch/log.txt
python3 - <<'PY'
import json
fr=[json.loads(l) for l in open('out/grass/hitch/stats.jsonl') if '"frame"' in l]
fr=[f for f in fr if f.get('type')=='frame']
def pct(v,p): v=sorted(v); return v[min(len(v)-1,int(len(v)*p))]
g=[f.get('grass_cpu_ms',0) for f in fr[5:]]
e=[f['engine_cpu_ms'] for f in fr[5:]]
fc=[f.get('frame_cpu_ms',0) for f in fr[5:]]
print('frames',len(fr),'grass cpu p50 %.3f p99 %.3f max %.2f'%(pct(g,.5),pct(g,.99),max(g)),'engine cpu p50 %.2f p99 %.2f max %.1f'%(pct(e,.5),pct(e,.99),max(e)),'frame_cpu p99 %.1f max %.1f'%(pct(fc,.99),max(fc)), 'engine>20ms:',sum(x>20 for x in e))
PY
