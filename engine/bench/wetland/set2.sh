#!/bin/bash
# set2.sh BIN OUT [flags]: cut banks seen from the bar across the river (poses printed by tests/build_time.rs), and from 500 m.
B=$1; O=$2; shift 2
bench/wetland/multi.sh $B $O ${WARM:-60} 2012-06-25T18:30 "over:40.6860,-111.9208,0,-35:500:50;swamp:40.8121,-111.9418,0,-35:500:50;c1:40.685414,-111.919309,52,-6:1.7:40;c2:40.652468,-111.923838,294,-6:1.7:40;c3:40.567802,-111.911729,264,-6:1.7:40;c4:40.787806,-111.936125,241,-6:1.7:40" "$@"
[ -n "${NOLOW:-}" ] || bench/wetland/multi.sh $B $O ${WARM:-60} 2012-06-26T01:45 "marsh2:40.774631,-111.931172,222,-7:1.7:40;low:40.399140,-111.897682,95,-6:1.7:40" "$@"
