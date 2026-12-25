#!/bin/bash
# The lane's poses and the swarm's ten views with two binaries of /root/one-light-bin (on the pod).
#   bench/one_light_views.sh BEFORE AFTER OUT
A=$1 B=$2 O=$3
bench/one_light.sh "$O/${A}_day=$A $O/${B}_day=$B" "creek bank slope foot gullyair shore lakeair jordan vv014"
UTC=2012-06-26T02:20 bench/one_light.sh "$O/${A}_low=$A $O/${B}_low=$B" "creek foot air shore lakeair jordan"
for b in $A $B; do
  mkdir -p /root/one-light-bin/ten-$b/release; ln -sf /root/one-light-bin/$b /root/one-light-bin/ten-$b/release/stw
  CARGO_TARGET_DIR=/root/one-light-bin/ten-$b JOBS=3 RETRY_S=30 bench/swarm_set.sh $O/ten_$b
done
echo views done
