#!/bin/bash
# On the pod: one compile, then trials of the four constants on the closed cell (lights 0 to 5). Usage: sweep.sh OUT
O=$1; T=$(cd "$(dirname "$0")" && pwd); cd "$T/../../../.."
for v in 8 35 80; do echo "view $v"; python3 "$T/reference.py" /root/s14mat.bin $v 15; done
TUNE=1 AGREE_OUT=$O JOBS=8 "$T/run.sh" 8 15 all 1 > "$O.base.csv" 2> "$O.err" || { tail -5 "$O.err"; exit 1; }
cut -d, -f1-12,16-20 "$O.base.csv"
one() { # what T1 T2 T3 T4 view job
  T1=$2 T2=$3 T3=$4 T4=$5 nice "$O/agree" $6 15 $1 1 $7 | grep -E ',(120|300|1290|15000),' | grep -v '^walk.*,120,' | cut -d, -f1-12 | sed "s/^/T $1 $2 $3 $4 $5 v$6 /"; }
export -f one; export O
{ for j in 0 1 2 3 4 5; do for v in 8 80; do
    for p in ".6 .9" "1 .6" "1.5 .45" "1 .35"; do echo "near .16 10 $p $v $j"; done
    for p in .3 .45; do echo "far $p 10 .6 .9 $v $j"; done; done; done; } | xargs -P 8 -I{} bash -c 'one {}'
