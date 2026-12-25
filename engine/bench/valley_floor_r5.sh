#!/bin/bash
# Round 5, on the pod: waits for round 4's renders (they use the same binary), builds, renders the drawn plants, walks.
until ! pgrep -f "valley_floor_(pair|walk).sh r4b" > /dev/null; do sleep 4; done
MODES=2 bench/valley_floor_go.sh r5 vv009 vv001 owner lowsun air olympus-air
MODES=2 bench/valley_floor_walk.sh r5
