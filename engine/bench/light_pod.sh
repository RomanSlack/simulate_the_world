#!/bin/bash
# syncs this worktree to the pod and starts CMD there detached (survives ssh). Log: /root/wt/light-NAME.log, ends with "rc N".
# usage (desktop): bench/light_pod.sh NAME 'CMD'
set -e
cd "$(dirname "$0")/.."; H=$(cat /data/stw/runpod/pod-of/light 2>/dev/null || echo stw-pod); S="ssh -F /data/stw/runpod/ssh_config"
rsync -az --delete --exclude=/target --exclude=.git --exclude=/.claude --exclude=/gallery --exclude=/out -e "$S" ./ $H:/root/wt/light/
$S $H "cat > /root/wt/light-$1.sh; cd /root/wt/light; setsid nohup bash /root/wt/light-$1.sh > /root/wt/light-$1.log 2>&1 < /dev/null & " <<X
. /workspace/env.sh; cd /root/wt/light; export CARGO_TARGET_DIR=/workspace/target/light CARGO_BUILD_JOBS=4
( $2 ); echo "rc \$?"
X
