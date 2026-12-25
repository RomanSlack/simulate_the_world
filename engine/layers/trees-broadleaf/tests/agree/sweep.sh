#!/bin/bash
# The table of docs/research/agree-broadleaf-2026-12-25.md. Run on a pod after
#   AGREE_DIR=DIR cargo test --release -p stw-trees-broadleaf --test agree
# usage: sweep.sh DIR SPECIES OUT   (species 6: aspen, -1: the riparian mix)
D=$1; SP=$2; O=$3; mkdir -p "$(dirname "$O")"
one() {
  r=$(timeout 280 nice "$1/agree" "$1/crowns.bin" $2 | awk '/^ground/{g=$3} /^leaves/{l=$3; la=$5" "$6" "$7} /^wood/{w=$3; wa=$5" "$6" "$7} /^trees alb/{t=$3" "$4" "$5} /^all/{a=$3" "$4" "$5} /^height/{h=$2" "$4" "$6} END{print "ground",g,"leaf",l,"wood",w,"| leafalb",la,"| woodalb",wa,"| trees",t,"| all",a,"| h nz lit",h}')
  echo "$2 => $r"
}
export -f one
views() {
  c=0.78; [ "$SP" = -1 ] && c=0.62
  for d in 100 225 260 700 2000; do
    h=10; s=45; [ $d -gt 400 ] && { h=40; s=90; }
    b="species=$SP cover=$c dist=$d half=$h size=$s"
    echo "$b el=40 az=0 sun=45"; echo "$b el=40 az=180 sun=45"
    echo "$b el=90 az=0 sun=70"; echo "$b el=90 az=0 sun=45"; echo "$b el=40 az=0 sun=45 cloud=1"
    echo "$b el=40 az=0 sun=20"; echo "$b el=40 az=180 sun=20"
    echo "$b el=40 az=0 sun=65"; echo "$b el=40 az=180 sun=65"
    [ $d -gt 250 ] && echo "$b el=40 az=0 sun=45 map=1"
  done
}
views | xargs -P 5 -d '\n' -I{} bash -c 'one "$0" "$1"' "$D" {} > "$O"
wc -l "$O"
