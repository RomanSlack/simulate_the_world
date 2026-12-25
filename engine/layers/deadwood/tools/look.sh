#!/bin/bash
# Bench views of the dead wood alone (examples/look.rs), a few seconds of GPU: look.sh NAME [views]
set -uo pipefail
N=$1; shift
export STW_REMOTE_WT=${STW_REMOTE_WT:-/root/wt}
tools/remote bash -c "export CARGO_TARGET_DIR=/root/target/deadwood-t; touch layers/deadwood/shaders/*.slang
CARGO_BUILD_JOBS=8 cargo build --release -p stw-deadwood --example look 2>&1 | grep -E '^(error|warning)|slangc|slang\(|panicked' -A12 | head -60
O=/root/dw/look/$N; mkdir -p \$O; tools/gpu-lock --shared timeout 100 /root/target/deadwood-t/release/examples/look \$O $* 2>&1 | tail -12
cd \$O && python3 -c \"
from PIL import Image; import glob,os
for f in glob.glob('*.ppm'): Image.open(f).resize((1280,720),Image.LANCZOS).save(f[:-3]+'jpg',quality=93); os.remove(f)\""
mkdir -p out/look-$N; rsync -az -e "ssh -F /data/stw/runpod/ssh_config" "$(cat /data/stw/runpod/pod-of/deadwood):/root/dw/look/$N/" out/look-$N/
