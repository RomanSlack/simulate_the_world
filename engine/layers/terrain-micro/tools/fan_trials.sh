#!/bin/bash
# Trial settings of the stone walk against the Sundial fan: compiles in one build slot, then tests and surveys. STW_FAN =
# passing share, block friction low and spread, block energy cap, soil factor of stones and of blocks, coarse apron by blocks, toe share.
# On a pod: tools/remote bash layers/terrain-micro/tools/fan_trials.sh
cd "$(dirname "$0")/../../.."
echo "== wait $(date +%T)"
/root/l2/l2slot env CARGO_BUILD_JOBS=3 bash -c 'echo "== slot $(date +%T)"; cargo test --release --no-run -p stw-geology -p stw-terrain-micro --lib 2>&1 && cargo build --release -p stw-terrain-micro --bin talus-fan 2>&1' > /tmp/fr-build.log; echo "compile exit $?"
grep -E "^(warning|error)|-->|Finished|Executable|== slot" /tmp/fr-build.log | head -40
T=$(sed -n 's/.*Executable.*(\(.*\))$/\1/p' /tmp/fr-build.log)
[ -n "$T" ] || exit 1
echo "== tests $(date +%T)"
for t in $T; do (cd layers/$(case $t in *geology*) echo geology;; *) echo terrain-micro;; esac); STW_SKIP_GPU=1 $CARGO_TARGET_DIR/../fu-rock/${t#*fu-rock/} --nocapture 2>&1 | grep -E "^test |panicked|by tenth|border|result"); done
M=$(echo "$T" | grep terrain_micro)
for s in 0.2 0.2,0.44,0.30,3; do echo "== talus tests STW_FAN=$s"; STW_FAN=$s STW_SKIP_GPU=1 $CARGO_TARGET_DIR/../fu-rock/${M#*fu-rock/} talus --nocapture 2>&1 | grep -E "^test |panicked|by tenth|result"; done
for s in 0 0.2 0.2,0.36,0.26,7,0.55,0.65 0.2,0.44,0.30,3,0.55,0.65,1; do
  echo "== survey STW_FAN=$s $(date +%T)"; STW_FAN=$s RAYON_NUM_THREADS=6 timeout 300 nice $CARGO_TARGET_DIR/release/talus-fan 40.601239 -111.688362 120 2>&1 | grep -v "^stw"
done
