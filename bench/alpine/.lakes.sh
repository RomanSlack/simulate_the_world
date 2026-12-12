set -e
cargo build --release -p stw-app 2>&1 | grep -E "^(error|warning)" -A8 || true
cargo test --release -p stw-water-lakes --no-run 2>&1 | grep -E "^(error|warning)" -A8 || true
tools/gpu-lock --shared timeout -k 10 600 cargo test --release -p stw-water-lakes 2>&1 | grep -E "test result|FAILED|panicked" || true
bench/alpine/batch.sh lakes ab015 ab043 ab055 ab060 aerial_s aerial_sw
bench/alpine/render.sh ab015 out/alpine/lakesgrass/ab015 --grass
