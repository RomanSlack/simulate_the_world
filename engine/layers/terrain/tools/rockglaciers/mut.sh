cd /root/l6/form-rockglaciers/out; export RUSTUP_TOOLCHAIN=1.92.0 PATH=$PATH:/workspace/cargo/bin
m() { n=$1; shift; mkdir -p mut_$n; cp site.rs mut_$n/; sed "$@" rockglaciers.rs > mut_$n/rockglaciers.rs; cmp -s rockglaciers.rs mut_$n/rockglaciers.rs && echo "$n: NOT CHANGED"; (cd mut_$n && nice -n 15 rustc --edition 2024 -O --test rockglaciers.rs -o t 2>/dev/null; echo "== $n"; nice -n 15 ./t tests:: 2>/dev/null | grep "FAILED$"); }
m mean 's/let dh = zero_mean(s, |p| raw(p, seed));/let dh = raw(s, seed);/'
m share 's/SHARE: f32 = 0.04/SHARE: f32 = 0.35/'
m seed 's/^pub fn raw(s: \&Site, seed: \[u32; 4\]) -> f32 {/&\n    let seed = [seed[0]; 4];/'
m ridge 's/RIDGE: f32 = 1.9/RIDGE: f32 = 2.9/'
m steer 's/1.0 - (1.0 - convex) \* STEER \* c \* c/STEER * c * c/'
m cliff 's/ \* ramp(60.0, 140.0, s.cliff_above)//'
W=/root/wt/form-rockglaciers; mkdir -p dense
sed 's/SHARE: f32 = 0.04/SHARE: f32 = 1.0/' rockglaciers.rs > dense/rg_dense.rs
sed 's/SHARE: f32 = 0.04/SHARE: f32 = 1.0/; s/d50: 0.5 \* .*}/d50: 0.5 }/' rockglaciers.rs > dense/rg_dense_flat.rs
sh $W/tools/landform-contract/run.sh $PWD/dense/rg_dense.rs $PWD/dense/rg_dense_flat.rs $PWD/rockglaciers.rs 2>&1 | cut -c1-330
