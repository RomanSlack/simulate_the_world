#!/bin/bash
# ab.sh OUT "ENV=.. ENV=.." extra flags: ten review views
set -u
O=$1; shift
JOBS=${JOBS:-2} bench/swarm_set.sh $O "$@"
grep -h 'wetland\|wgpu error\|panicked\|WARNING' $O/raw/*/log.txt | sort | uniq -c | sort -rn | head
