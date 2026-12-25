#!/bin/bash
# The render and timing scripts against a stand-in stw (no GPU, seconds): bash bench/tests/scripts.sh
# What a failed, flat or never-finished run leaves behind must not look like a result.
set -uo pipefail
cd "$(dirname "$0")/../.."
T=$(mktemp -d); mkdir -p "$T/target/release"; bad=0
export CARGO_TARGET_DIR=$T/target STW_GPU_LOCK_HELD=shared RETRY_S=0  # "held": gpu-lock runs the command directly
check() { if eval "$2"; then echo "ok   $1"; else echo "FAIL $1"; bad=1; fi; }
# Stand-in: writes a picture of level $LEVEL, fails for views named in $BROKEN, draws one tone for $FLAT.
cat > "$T/target/release/stw" <<'S'
#!/bin/bash
while [ $# -gt 0 ]; do [ "$1" = --shots-dir ] && d=$2; shift; done
n=$(basename "$d")
case " ${BROKEN:-} " in *" $n "*) echo "device lost" >&2; exit 1;; esac
f=0; case " ${FLAT:-} " in *" $n "*) f=1;; esac
python3 -c "
import sys; f=int(sys.argv[2]); L=int(sys.argv[3])
open(sys.argv[1]+'/shot-00000.ppm','wb').write(b'P6\n64 32\n255\n'+bytes((0 if f else min(255,L+x)) for y in range(32) for x in range(64) for c in range(3)))" "$d" $f "${LEVEL:-10}"
echo "stw: shot 0 -> $d" >&2
S
chmod +x "$T/target/release/stw"
desk() { mkdir -p "$T/desk"; cp -ru "$T/out/." "$T/desk/"; }  # tools/remote's pull: newer files, no deletes

LEVEL=10 bench/swarm_set.sh "$T/out" > "$T/1.txt" 2>&1; rc=$?; desk
check "swarm_set: ten good views pass" "[ $rc = 0 ] && [ $(find "$T/desk" -maxdepth 1 -name '*.jpg' -size +0 | wc -l) = 10 ]"
sleep 1.1
BROKEN=owner FLAT=snow LEVEL=90 bench/swarm_set.sh "$T/out" > "$T/2.txt" 2>&1; rc=$?; desk
check "swarm_set: a failed and a flat view fail the script" "[ $rc = 1 ] && grep -q 'missing: owner$' '$T/2.txt' && grep -q 'missing: snow$' '$T/2.txt'"
check "swarm_set: no picture of the last run stays on the desktop" "[ ! -s '$T/desk/owner.jpg' ] && [ ! -s '$T/desk/snow.jpg' ] && [ -s '$T/desk/blanche.jpg' ]"

A=$T/target/release/stw; mkdir -p "$T/b"; sed 's/LEVEL:-10/LEVEL:-60/' "$A" > "$T/b/stw"; printf '#!/bin/bash\nexit 1\n' > "$T/b/dead"; chmod +x "$T/b/stw" "$T/b/dead"
bench/swarm_ab.sh "$T/ab" "$A" "$T/b/stw" owner > "$T/3.txt" 2>&1; rc=$?
check "swarm_ab: compares two builds" "[ $rc = 0 ] && grep -q 'A-B  mean 50' '$T/3.txt'"
bench/swarm_ab.sh "$T/ab" "$A" "$T/b/dead" owner > "$T/4.txt" 2>&1; rc=$?
check "swarm_ab: a dead build B is not compared with its older picture" "[ $rc = 1 ] && ! grep -q 'A-B' '$T/4.txt'"

stats() { mkdir -p "$1"; python3 -c "
import json,sys
for i in range(int(sys.argv[2])):
    print(json.dumps({'type':'gpu','gpu_ms_total':float(i%240+1),'passes':{'p':1.0}})); print(json.dumps({'type':'frame','wall_ms':1.0}))" "$1" "$2" > "$1/stats.jsonl"; echo "$3" > "$1/log.txt"; }
stats "$T/perf/good" 480 "stw: shot 0 -> x"; stats "$T/perf/stuck" 300 "stw: frame 200"
python3 bench/swarm_perf.py "$T/perf" > "$T/5.txt" 2>&1; rc=$?
check "swarm_perf: a run that never finished has no column" "[ $rc = 1 ] && grep -q 'FAILED.*stuck' '$T/5.txt' && ! grep 'ms p50' '$T/5.txt' | grep -q stuck"
check "swarm_perf: p99 is the nearest rank (238 of 1..240)" "grep 'gpu total p99' '$T/5.txt' | grep -q '238.000'"
echo "files in $T"; exit $bad
