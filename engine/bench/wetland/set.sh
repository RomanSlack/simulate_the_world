#!/bin/bash
# set.sh BIN OUT [flags]: the lane's review poses, one process per light, all near the Jordan.
# River poses lie more than 700 m apart, so far conifers may be off between them: judge the ground.
B=$1; O=$2; shift 2
bench/wetland/multi.sh $B $O ${WARM:-90} 2012-06-25T21:00 "over:40.6860,-111.9208,0,-35:500:50;bank:40.745276,-111.920882,98,-6:1.7:40;bank2:40.639244,-111.922542,271,-6:1.7:40;close:40.639244,-111.922542,271,-4:1.7:14;swamp:40.8121,-111.9418,0,-35:500:50" "$@"
[ -n "${NOLOW:-}" ] || bench/wetland/multi.sh $B $O ${WARM:-90} 2012-06-26T01:45 "marsh2:40.774631,-111.931172,222,-7:1.7:40;banklow:40.639244,-111.922542,271,-6:1.7:40" "$@"
