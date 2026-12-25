#!/bin/bash
# Old and new sun maps against the CPU density (clouds_bench shadow). Pod only. Usage: OUT_DIR [HOUR...]
OUT=$(realpath -m "$1"); shift; mkdir -p "$OUT"
B=$CARGO_TARGET_DIR/release/examples/clouds_bench
for h in "${@:-21}"; do
  for o in shadow none; do
    STW_COST_OLD=$o tools/gpu-lock --shared timeout 240 "$B" shadow --utc-hour "$h" --n 1500 > "$OUT/$h-$o.json" 2> "$OUT/$h-$o.log" || tail -2 "$OUT/$h-$o.log"
    python3 -c "
import json,sys
r=json.load(open(sys.argv[1]))
f=lambda x:{k:(round(v,5) if isinstance(v,float) else v) for k,v in x.items()} if isinstance(x,dict) else x
print(sys.argv[2],'sun %.1f'%r['sun_elev_deg'],'shadowed',r['cpu_shadowed'])
for k in ('texel_centre_abs_err','texel_centre_frac_over_0.02','texel_centre_whole_line_abs_err','texel_centre_whole_line_frac_over_0.02','abs_err','binary_agree'): print('   ',k,f(r[k]))" "$OUT/$h-$o.json" "$h old=$o"
    grep '^map:' "$OUT/$h-$o.log" | cut -c1-80
  done
done
