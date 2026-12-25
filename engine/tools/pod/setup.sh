#!/bin/bash
# Run on a new pod inside the synced tools/pod folder, once, after env.sh, the Rust toolchain and $STW_DATA are there:
#   bash setup.sh [render slots, default 8]
set -euo pipefail
cd "$(dirname "$0")"; . /workspace/env.sh
B=/workspace/cargo/bin
gcc -O2 -static -o $B/gpuq gpuq.c
install -m 755 buildslot $B/buildslot
mkdir -p /tmp/stw-gpuq /root/slangcache
echo "${1:-8}" > /tmp/stw-gpuq/slots; echo 3 > /tmp/stw-gpuq/lanecap
grep -q STW_GPUQ /workspace/env.sh || cat >> /workspace/env.sh <<'X'
export STW_GPUQ=gpuq
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0
export __GL_SHADER_DISK_CACHE_SKIP_CLEANUP=1
export SCCACHE_CACHE_SIZE=24G SCCACHE_IDLE_TIMEOUT=0
X
S=$(ls -d "$STW_DATA"/tools/slang/*/bin | tail -1)
[ -e "$S/slangc.real" ] || cp -p "$S/slangc" "$S/slangc.real"
install -m 755 slangc-cache.py "$S/slangc.new"; mv "$S/slangc.new" "$S/slangc"
grep -q '^MaxStartups' /etc/ssh/sshd_config || { printf 'MaxStartups 200:30:400\nMaxSessions 100\n' >> /etc/ssh/sshd_config; sshd -t && kill -HUP "$(pgrep -o -x sshd)"; }
cp pin.py /root/pin.py; setsid nohup python3 /root/pin.py </dev/null >/root/pin.log 2>&1 &
sleep 12; cat /tmp/pin.state /root/pin.log
