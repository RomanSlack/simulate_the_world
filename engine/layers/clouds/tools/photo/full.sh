#!/bin/bash
# The review views the clouds change most, with the full scene (vegetation), as bench/swarm_set.sh draws them.
# On the pod: STW_REMOTE_WT=/root/wt tools/remote layers/clouds/tools/photo/full.sh OUT_DIR [names...]
set -uo pipefail
OUT=$(realpath -m "$1"); shift
[ $# -gt 0 ] || set -- owner owner-lowsun
sed -e '/^par; /{/owner\|valley-trees\|blanche\|snow\|olympus\|photo/!d}' bench/swarm_set.sh > /tmp/clouds-full.$$
for n in vv001 vv009 vv014 owner owner-ground owner-lowsun valley-trees olympus-air blanche snow; do
  case " $* " in *" $n "*) ;; *) sed -i -E "/^par; (one|photo) $n /d; s/^(for n in .*) $n( |;)/\1\2/; s/^for n in $n /for n in /" /tmp/clouds-full.$$ ;; esac
done
cp /tmp/clouds-full.$$ bench/.clouds-full.sh; bash bench/.clouds-full.sh "$OUT"; r=$?
rm -f bench/.clouds-full.sh /tmp/clouds-full.$$; exit $r
