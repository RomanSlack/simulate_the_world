C="-F /data/stw/runpod/ssh_config"; cd /data/stw/swarm/form-rockglaciers
scp -q $C engine/layers/terrain/src/landforms/{site,rockglaciers}.rs stw-pod5:/root/l6/form-rockglaciers/out/
timeout 550 ssh $C stw-pod5 'cd /root/l6/form-rockglaciers/out && . ~/.cargo/env 2>/dev/null; export RUSTUP_TOOLCHAIN=1.92.0 PATH=$PATH:/workspace/cargo/bin; time nice -n 15 rustc --edition 2024 -O --test rockglaciers.rs -o rg_test3 && RG_OUT=gen.bin nice -n 15 ./rg_test3 --include-ignored --nocapture tests:: --test-threads 2'

timeout 60 ssh $C stw-pod5 "/root/l6/venv/bin/python /root/l6/form-rockglaciers/py/look.py $1"; scp -q $C stw-pod5:/root/l6/form-rockglaciers/out/$1.jpg /home/roman/stw-swarm-scratch/live6/form-rockglaciers-$1.jpg
