#!/bin/bash
# bash test_gpu_lock.sh GPU_LOCK_SCRIPT : a copy of the script on its own lock files (never the real ones).
set -uo pipefail
T=$(mktemp -d); sed "s|/tmp/stw-gpu|$T/gpu|g" "$1" > "$T/gl"; chmod +x "$T/gl"; export STW_GPU_SLOTS=3; unset STW_GPU_LOCK_HELD
mkdir "$T/bin"; printf '#!/bin/bash\necho "P0"\n' > "$T/bin/nvidia-smi"; printf '#!/bin/bash\nexec /usr/bin/sleep "$@"\n' > "$T/bin/sleep"; chmod +x "$T/bin/"*; export PATH=$T/bin:$PATH
check() { if eval "$2"; then echo "ok   $1"; else echo "FAIL $1"; fi; }
# job KIND NAME SECONDS: logs begin and end, marks overlap
cat > "$T/job" <<X
#!/bin/bash
echo "\$(date +%s.%N) + \$1 \$2" >> $T/log; /usr/bin/sleep \$3; echo "\$(date +%s.%N) - \$1 \$2" >> $T/log
X
chmod +x "$T/job"
for i in $(seq 12); do "$T/gl" --shared "$T/job" s $i 0.4 & sleep 0.03; [ $i = 5 ] && { "$T/gl" "$T/job" x A 0.4 2>/dev/null & }; [ $i = 9 ] && { "$T/gl" "$T/job" x B 0.4 2>/dev/null & }; done; wait
sort -n "$T/log" | awk '{ if ($2=="+") n[$3]++; else n[$3]--; if (n["x"]>1 || (n["x"]>0 && n["s"]>0)) bad++; if (n["s"]>m) m=n["s"] } END { print bad+0, m+0 }' > "$T/r"; read -r bad m < "$T/r"
check "exclusive never overlaps anything ($bad), at most 3 shared at once ($m)" "[ $bad = 0 ] && [ $m = 3 ]"
"$T/gl" --shared bash -c 'exit 5'; check "exit code of the command comes back" "[ $? = 5 ]"
# a holder killed hard: its command lives on and keeps the lock, then frees it
"$T/gl" --shared /usr/bin/sleep 2 & P=$!; /usr/bin/sleep 0.5; kill -9 $P; wait $P 2>/dev/null
flock -n -x "$T/gpu.lock" true; a=$?; /usr/bin/sleep 2; flock -n -x "$T/gpu.lock" true; b=$?
check "a killed holder: locked while its command runs, free after" "[ $a = 1 ] && [ $b = 0 ]"
"$T/gl" --shared 2>/dev/null; check "no command is an error" "[ $? != 0 ]"
# order and cost of waiting: 24 waiters, 3 slots
: > "$T/log"; f0=$(awk '/^processes/{print $2}' /proc/stat); t0=$(date +%s.%N)
for i in $(seq -w 24); do "$T/gl" --shared "$T/job" s $i 0.6 & /usr/bin/sleep 0.05; done; wait
echo "24 waiters: order $(grep + "$T/log" | sort -n | awk '{printf "%s ",$4}')"
grep + "$T/log" | sort -n | awk '{d=$4-NR; if(d<0)d=-d; if(d>m)m=d} END{print "largest place change:", m}'
echo "seconds: $(echo "$(date +%s.%N) - $t0" | bc 2>/dev/null)"
strace -V >/dev/null 2>&1 || true
