#!/bin/bash
# All gallery shots in one pod session (tools/remote spikes/s15-valley-shot/batch.sh [shot:stage ...]).
# Default: the hero at every stage, then the two variants at the last stage.
set -e
list=("$@")
[ ${#list[@]} -eq 0 ] && list=(hero:2 hero:3 hero:4 morning:4 era5:4)
for js in "${list[@]}"; do
  spikes/s15-valley-shot/run.sh "${js%%:*}" "${js##*:}" | grep -E '"render_wall"|metered|error|panic' || true
done
