#!/bin/bash
# flight.sh COMMIT [PREVIOUS]: exact commit from git plus patch.py -> pod build, four clips, measure against PREVIOUS (its clips must still be on the pod).
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd); C=$(git -C "$HERE" rev-parse --short=8 "$1"); P=${2:-}; P=${P:0:8}; NAME=$C${TAG:-}
CFG=/data/stw/runpod/ssh_config; POD=$(cat /data/stw/runpod/pod-of/flight); SSH="ssh -F $CFG"
SRC=/home/roman/stw-swarm/flight-src; rm -rf "$SRC"; mkdir -p "$SRC"
git -C "$HERE/../../.." archive "$C" engine ':(exclude)engine/gallery' | tar -x -C "$SRC"
mkdir -p "$SRC/engine/bench/flight"; cp "$HERE"/* "$SRC/engine/bench/flight/"; python3 "$HERE/patch.py" "$SRC/engine"
# by content, without file times: a changed shader gets a new time and cargo rebuilds it
$SSH "$POD" mkdir -p /root/wt/flight; rsync -rlpzc --delete -e "$SSH" "$SRC/engine/" "$POD:/root/wt/flight/"
$SSH "$POD" "cd /root/wt/flight && ${ENVS:-} bench/flight/pod.sh $NAME"
$SSH "$POD" "cd /root/wt/flight && nice python3 bench/flight/measure.py /dev/shm/flight/$NAME ${P:+/dev/shm/flight/$P}"
O=/home/roman/stw-swarm/flight-out/$NAME; mkdir -p "$O"
rsync -az -e "$SSH" --exclude='*.rgb' --exclude='*.depth' "$POD:/dev/shm/flight/$NAME/" "$O/"
echo "done $NAME: $O"
