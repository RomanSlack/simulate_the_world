#!/bin/bash
# Pod only: builds the baseline bench from the sources saved in /root/cb/base_* in a copy of this tree.
set -euo pipefail
mkdir -p /root/wt/cost-boulders-base
cp -r . /root/wt/cost-boulders-base/
cd /root/wt/cost-boulders-base
cp /root/cb/base_pass.rs layers/terrain-micro/src/talus_pass.rs
cp /root/cb/base_shape.rs layers/terrain-micro/src/block_shape.rs
cp /root/cb/base_talus.slang layers/terrain-micro/shaders/talus.slang
export CARGO_TARGET_DIR=/root/target/cost-boulders-base
/root/l2/l2slot env CARGO_BUILD_JOBS=3 cargo build --release -p stw-terrain-micro --bin talus-bench 2>&1 | tail -30
cp $CARGO_TARGET_DIR/release/talus-bench /root/cb/bench1
echo base built
