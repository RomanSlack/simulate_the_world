#!/bin/bash
# On the pod: one compile, then trials of the constants, as canopy brightness against the brute-force reference.
# Usage: sweep.sh OUT < trials, each "near|far VIEW CELL(c|o) SEEDS T1=.. T2=.."
O=$1; T=$(cd "$(dirname "$0")" && pwd); cd "$T/../../../.."
TUNE=1 AGREE_OUT=$O JOBS=16 "$T/run.sh" 8 15 near 1 > "$O.base.csv" 2> "$O.err" || { tail -5 "$O.err"; exit 1; }
one() { # job, trial
  j=$1; set -- $2; w=$1 v=$2 s=$4; [ "$3" = o ] && j=$((j + 6)); t="$*"; shift 4
  env "$@" nice "$O/agree" $v 15 $w $s $j | grep -v ^form | sed "s/^/$t;/"; }
export -f one; export O
while read -r t; do for j in 0 1 2 3 4 5; do echo "$j $t"; done; done | xargs -P 20 -I{} bash -c 'x="{}"; one ${x%% *} "${x#* }"' > "$O.trials"
for v in 8 35 80; do echo "view $v: $(python3 "$T/reference.py" /root/s14mat.bin $v 15 | grep ^ref, | sed 's/.*Y \(.*\),rg.*/\1/' | tr '\n' ' ')"; done
python3 - "$O.trials" <<'P'
import sys, collections
r = collections.defaultdict(dict)
for l in open(sys.argv[1]):
    t, c = l.strip().split(";"); c = c.split(",")
    r[(t, c[0], c[4])][(int(c[2]), c[3])] = (float(c[8]), float(c[11]), c[9], c[10], c[19])
K = [(e, s) for e in (20, 45, 65) for s in ("behind", "front")]
for k in sorted(r):
    v = r[k]; print("%-52s %-4s %5s " % k, " ".join("%.4f" % v[x][0] if x in v else "  -   " for x in K), " cover %.3f h95 %s  45: %s %s | %s %s" % (sum(a[1] for a in v.values()) / len(v), v[K[2]][4], *v[K[2]][2:4], *v[K[3]][2:4]))
P
