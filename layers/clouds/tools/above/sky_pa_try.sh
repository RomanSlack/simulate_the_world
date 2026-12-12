#!/bin/bash
# clouds-0016: clouds.sky cost and ratio per sun-sample cap (NLS) at the owner view.
for nl in ${NLS:-2}; do
  sed -i "s/static const uint SKY_NL = .*;/static const uint SKY_NL = ${nl}u;/" layers/clouds/shaders/march.slang
  bash layers/clouds/tools/above/sky_timing.sh | grep -E "clouds.sky|clocks" | sed "s/^/nl=$nl /"
  grep e_sky_g /workspace/stw/out/c16/skyt/stats.jsonl | tail -1 | python3 -c "import json,sys; r=json.loads(sys.stdin.read()); print('nl=$nl ratio', round(r['e_sky_g']/15.5043,3))"
done
