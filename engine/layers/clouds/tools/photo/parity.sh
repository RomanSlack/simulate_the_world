cargo test --release --no-run -p stw-clouds --test gpu_density 2>&1 | tail -1
T=$(ls -t /workspace/target/clouds/release/deps/gpu_density-* | grep -v "\.d$" | head -1); cd layers/clouds; export CARGO_MANIFEST_DIR=$PWD STW_PARITY_N=${N:-20000} STW_GPU_SLOTS=12; ../../tools/gpu-lock --shared timeout 100 $T --nocapture 2>&1 | grep -E "points within|over|error as|^test|panicked" | cut -c1-330
