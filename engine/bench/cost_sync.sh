#!/bin/bash
# desktop: send the merged worktree to my pod and touch what the merge changed, so cargo builds it
cd "$(dirname "$0")/.."; S="ssh -F /data/stw/runpod/ssh_config"
rsync -az --exclude=/target --exclude=.git --exclude=/.claude --exclude=/gallery --exclude=/out -e "$S" ./ stw-pod6:/root/wt/cost-lighting/
git diff --name-only 40c8a450f HEAD | sed -n 's|^engine/||p' | grep -v ^gallery | $S stw-pod6 'cd /root/wt/cost-lighting; while read -r f; do [ -e "$f" ] && touch "$f"; done; date -u; pgrep -fa "cost_chain|wt/cost-lighting" | cut -c1-120 | head -5'
