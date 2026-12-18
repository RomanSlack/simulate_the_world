#!/bin/bash
# From the repo root: layers/grass/tools/shimmer.sh OUT_DIR
# Use a fresh directory per build. Requires v4n, ERA5, May snow, ffmpeg and NumPy.
set -euo pipefail
out=${1:?supply an output directory}
mkdir -p "$out"
bin=${CARGO_TARGET_DIR:-target}/release/stw
export STW_TERRAIN_PAGES=${STW_DATA:-/data/stw}/derived/terrain/v4n
export STW_GRASS_AA=0
unset STW_RECORD_DOWNSCALE STW_TAA
capture() {
    local name=$1 size=$2 scale=$3 taa=on spp=0
    local flags=(--path layers/grass/tools/shimmer.path.toml --frames 0:150 --exif 8,0.002,100)
    [ ! -f "$out/$name.mp4" ] || return 0
    export STW_RECORD_CRF=0
    case $name in
        reference) taa=off; spp=16 ;;
        walk-*) flags=(--path layers/grass/tools/shimmer-walk.path.toml --frames 0:900)
                export STW_RECORD_CRF=21 ;;
    esac
    STW_GRASS_PPR_SCALE=$scale STW_REF_SPP=$spp STW_POSE_LOG="$out/$name.pose" \
        tools/gpu-lock --shared timeout 270 "$bin" --headless --no-hud --size "$size" \
        --window 1920x1080 --step 2 --record-fps 50 --record "$out/$name.tmp.mp4" \
        --utc 2012-05-10T21:00 --snow --grass --trees --shrubs --materials analytic \
        --clouds --clouds-snapshot era5-2012-05-10T21 --clouds-profile valley-view \
        --forest --rock --sky-vis --near-shadows --aod 0.05 --wb scene --response dorf \
        --no-vignetting --taa "$taa" "${flags[@]}" >"$out/$name.log" 2>&1
    mv "$out/$name.tmp.mp4" "$out/$name.mp4"
}
capture reference 1920x1080 1
capture native 1920x1080 1
capture resolve 3840x2160 0.5
cmp "$out/reference.pose" "$out/native.pose"
cmp "$out/reference.pose" "$out/resolve.pose"
# Score after warmup, separately during the hold and the turn. Keep luma lossless.
for start in 0.16 0.94; do
    for name in reference native resolve; do
        ffmpeg -v error -y -threads 4 -ss "$start" -i "$out/$name.mp4" -frames:v 18 \
            -c:v libx264 -crf 0 -preset ultrafast -threads 4 "$out/$name-$start.mp4"
    done
    python3 apps/stw/tools/flicker_vs_ref.py "$out"/{reference,native,resolve}-"$start".mp4 \
        | tee "$out/scores-$start.jsonl"
done
capture walk-native 1920x1080 1
capture walk-resolve 3840x2160 0.5
cmp "$out/walk-native.pose" "$out/walk-resolve.pose"
