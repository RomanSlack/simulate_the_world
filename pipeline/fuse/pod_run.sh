#!/bin/bash
# Fuse stage end to end on the cloud pod (data-pipeline-0006). From the repo root:
#
#   STW_PUSH_DATA="raw/esa_worldcover" \
#   STW_PULL_DATA="derived/fuse/x43y450 builds/s4-lidar1m-x43y450-fused" \
#   tools/remote env STW_CODE_VERSION=<rev> bash pipeline/fuse/pod_run.sh [steps]
#
# steps (default all): fetch fuse copernicus tile. Inputs are fetched on the pod from the
# providers' public URLs and verified against the catalog sha256 (ingest.assets); only the
# 0.3 MB WorldCover window is pushed (the owner's uplink is about 0.2 MB/s).
set -euo pipefail
PY=${PY:-/workspace/venv-pipe/bin/python}
STEPS=${*:-fetch fuse copernicus tile}
run() { echo "== $*"; local t0=$SECONDS; "$PY" -I pipeline/run.py "$@"; echo "   $((SECONDS - t0)) s wall"; }
for s in $STEPS; do
  case $s in
    fetch)
      for it in usgs-3dep-1m-ut-wasatch-l4-2013 usgs-3dep-1m-ut-statewide-ncentral-2020 usgs-3dep-1m-ut-2023-saltlakeco; do
        run ingest.assets "$it" dem
      done
      run ingest.assets geoid18-conus grid
      run ingest.assets geoid12b-conus grid
      run ingest.assets copernicus-glo30-utah N40_00_W112_00_DEM
      run ingest.assets egm2008-2_5 grid ;;
    fuse) OMP_NUM_THREADS=8 run fuse.lidar ;;
    copernicus) OMP_NUM_THREADS=8 run fuse.copernicus ;;
    tile) run tile.s4 fused 32 ;;
    *) echo "unknown step $s"; exit 2 ;;
  esac
done
