#!/bin/bash
# bash test_remote.sh REMOTE_SCRIPT : tools/remote against a folder standing in for the pod (stand-in ssh).
set -uo pipefail
T=$(mktemp -d); mkdir -p "$T/bin" "$T/wt/engine/src" "$T/data/runpod" "$T/pod"; S=$(realpath "$1")
cat > "$T/bin/ssh" <<'X'
#!/bin/bash
while :; do case $1 in -F|-o) shift 2;; -t) shift;; *) break;; esac; done
shift; exec bash -c "$*"
X
chmod +x "$T/bin/ssh"; export PATH=$T/bin:$PATH STW_DATA=$T/data STW_REMOTE_WT=$T/pod STW_POD=fake
cd "$T/wt"; git init -q .; git config user.email a@b; git config user.name a; echo out/ > .gitignore
cd engine; echo v1 > src/a.rs; echo L0 > log.jsonl; git add -A ..; git commit -qm x
check() { if eval "$2"; then echo "ok   $1"; else echo "FAIL $1"; fi; }
"$S" bash -c 'exit 7' 2>/dev/null; check "exit code of the command comes back (7)" "[ $? = 7 ]"
# 1: two runs of one worktree
"$S" bash -c 'mkdir -p out/one; echo pic > out/one/a.jpg; sleep 6; ls out/one/a.jpg' > "$T/1.txt" 2>&1 & P=$!
sleep 3; "$S" true > /dev/null 2>&1; wait $P; rc=$?
check "a second call does not delete the first one's pictures" "[ $rc = 0 ] && [ -s out/one/a.jpg ]"
# 2: a source swapped for an older one, built in between
"$S" bash -c 'touch built' >/dev/null 2>&1; sleep 1.1
echo v0 > src/a.rs; touch -d '2 days ago' src/a.rs
"$S" bash -c '[ src/a.rs -nt built ]' >/dev/null 2>&1; check "cargo sees a swapped older source as new" "[ $? = 0 ]"
"$S" bash -c 'touch built; cat src/a.rs' > "$T/2.txt" 2>&1; "$S" bash -c '[ src/a.rs -nt built ]' >/dev/null 2>&1
check "and does not rebuild it again on the next call" "[ $? = 1 ] && grep -q v0 '$T/2.txt'"
# 3: changed on both sides during the run
"$S" bash -c 'sleep 4; echo pod >> log.jsonl' > "$T/3.txt" 2>&1 & P=$!
sleep 2.2; echo mine >> log.jsonl; wait $P
check "an edit made here during the run survives the pull" "grep -q mine log.jsonl"
