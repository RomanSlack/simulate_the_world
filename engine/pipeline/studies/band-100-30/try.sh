#!/bin/sh
# Copies the generator and scripts to the pod and judges: try.sh fit|test NAME
set -e
cd "$(dirname "$0")"
S="-F /data/stw/runpod/ssh_config"; D=/root/l6/band-100-30/w/$2
ssh $S stw-pod4 "mkdir -p $D/pipeline/studies/band-100-30 $D/layers/terrain/src/landforms"
scp -q $S *.py ffi.rs stw-pod4:$D/pipeline/studies/band-100-30/
scp -q $S ../../../layers/terrain/src/landforms/site.rs ../../../layers/terrain/src/landforms/fill_100_30.rs stw-pod4:$D/layers/terrain/src/landforms/
ssh $S stw-pod4 "cd $D/pipeline/studies/band-100-30 && export RUSTUP_HOME=/workspace/rustup CARGO_HOME=/workspace/cargo PYTHONPATH=/root/l6/band-100-30/lib OMP_NUM_THREADS=2 OPENBLAS_NUM_THREADS=2; time /workspace/cargo/bin/rustc --edition 2024 -O -C target-cpu=native --crate-type cdylib ffi.rs -o libffi.so && time timeout 150 /root/l6/venv/bin/python judge.py /root/l6/band-100-30/g19.npz ./libffi.so --set $1 --jpg $2.jpg"
mkdir -p /home/roman/stw-swarm-scratch/live6
scp -q $S stw-pod4:$D/pipeline/studies/band-100-30/$2.jpg /home/roman/stw-swarm-scratch/live6/band-100-30-$2.jpg
