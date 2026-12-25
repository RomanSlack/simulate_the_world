#!/bin/bash
# On the pod, one job: build, sweep STW_TH settings, the old method at the same poses, then the crate's tests.
# night.sh OUT "poses" SET...
o=$1; v=$2
NO_SHEET=1 layers/clouds/tools/photo/b2.sh "$o" || exit 1
layers/clouds/tools/photo/sweep.sh "$@"
STW_CLOUDS_THERMALS=0 layers/clouds/tools/photo/views.sh "$o/old" $v above
