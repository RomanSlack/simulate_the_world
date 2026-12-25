#!/bin/bash
# watch.sh LAST: waits for a push to the swarm branch after LAST, checks it with flight.sh against LAST, then exits (run it in the background). Stops at 01:35.
cd "$(dirname "$0")"; L=$1
while [ "$(date +%s)" -lt "$(date -d "${END:-2026-12-25 01:35}" +%s)" ]; do
  git fetch -q origin swarm/2026-12-25 2>/dev/null; H=$(git rev-parse --short=8 origin/swarm/2026-12-25)
  if [ "$H" != "$L" ]; then
    echo "$(date +%T) new head $H (was $L)"; git log --oneline --first-parent "$L..$H" | head -20
    ssh -F /data/stw/runpod/ssh_config "$(cat /data/stw/runpod/pod-of/flight)" "cd /dev/shm/flight && ls -d */ | grep -v -e $L -e $H | xargs -r rm -r"
    exec ./flight.sh "$H" "$L"
  fi
  sleep 45
done
echo "01:35 reached, last checked $L"
