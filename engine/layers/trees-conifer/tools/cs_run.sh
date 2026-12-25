set -u
mkdir -p out
S="/root/l2/l2slot env CARGO_BUILD_JOBS=3"
touch layers/trees-conifer/stand/src/*.rs layers/trees-conifer/stand/shaders/*.slang
$S env STW_SKIP_GPU=1 cargo test --release -p stw-trees-conifer-stand > out/cs_test.txt 2>&1 || { echo TEST FAILED; grep -E "^error|-->|panicked|FAILED" out/cs_test.txt | head -20; exit 1; }
grep "test result" out/cs_test.txt
$S cargo build --release -p stw-app > out/cs_build.txt 2>&1 || { echo BUILD FAILED; grep -E "^error|-->" out/cs_build.txt | head; exit 1; }
date; tail -1 out/cs_build.txt
VIEWS="stand slope seam" layers/trees-conifer/tools/shoots_ab.sh out/ab1 old=STW_SHOOTS_FAST=0 old2=STW_SHOOTS_FAST=0 new=STW_SHOOTS_FAST=1
date
