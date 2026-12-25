#!/bin/bash
# The table of docs/research/agree-broadleaf-2026-12-25.md. Run on a pod after
#   AGREE_DIR=DIR cargo test --release -p stw-trees-broadleaf --test agree
# usage: sweep.sh DIR OUT.tsv
D=$1; O=$2; mkdir -p "$(dirname "$O")"
one() {
  r=$(timeout 300 nice "$1/agree" "$1/crowns.bin" $2 | awk '/^ground/{g=$3} /^leaves/{l=$3; la=$5" "$6" "$7} /^wood/{w=$3; wa=$5" "$6" "$7} /^trees alb/{t=$3" "$4" "$5} /^all/{a=$3" "$4" "$5} /^height/{h=$2" "$4" "$6} END{print "ground",g,"leaf",l,"wood",w,"| leafalb",la,"| woodalb",wa,"| trees",t,"| all",a,"| h nz lit",h}')
  echo "$2 => $r"
}
export -f one
jobs() {
  for sp in 6 -1; do
    c=0.78; [ $sp = -1 ] && c=0.62
    for d in 60 120 225 260 450 700 1200 2300; do
      h=15; s=60; [ $d -gt 400 ] && { h=45; s=130; }
      b="species=$sp cover=$c dist=$d half=$h size=$s"
      for az in 0 180; do for el in 15 40; do echo "$b el=$el az=$az sun=45"; done; done
      echo "$b el=90 az=0 sun=45"
      for sun in 20 65; do for az in 0 180; do echo "$b el=40 az=$az sun=$sun"; done; done
      echo "$b el=40 az=0 sun=45 cloud=1"
      echo "$b el=40 az=0 sun=45 thin=0"
      [ $d -gt 250 ] && echo "$b el=40 az=0 sun=45 map=1"
    done
  done
}
jobs | xargs -P 6 -d '\n' -I{} bash -c 'one "$0" "$1"' "$D" {} > "$O"
wc -l "$O"
