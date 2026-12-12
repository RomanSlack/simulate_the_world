#!/usr/bin/env bash
# Visual critic: every INTERVAL seconds, hands the newest gallery images (plus reference
# photos) to the Codex CLI (gpt-6.3-astra, no sandbox, owner request 2026-12-12) and writes
# its critique to $STW_DATA/critic/. The lead reads the critiques and routes advice to agents.
# Usage: tools/critic-codex.sh [INTERVAL_S]      (stop with: kill "$(cat $STW_DATA/critic/pid)")
set -uo pipefail
cd "$(dirname "$0")/.."
REPO=$(pwd)
OUT="${STW_DATA:-/data/stw}/critic"
mkdir -p "$OUT"
echo $$ > "$OUT/pid"
INTERVAL=${1:-1200}
STAMP="$OUT/last-run"
[ -f "$STAMP" ] || touch -d '3 hours ago' "$STAMP"
REFS=(/data/stw/refs/valley-view/photos/vv001.jpg /data/stw/refs/valley-view/photos/vv009.jpg)

while true; do
  day=$(date +%F)
  mapfile -t imgs < <(find gallery/"$day" -maxdepth 1 \( -name '*.jpg' -o -name '*.png' \) -newer "$STAMP" -printf '%T@ %p\n' 2>/dev/null | sort -rn | head -6 | cut -d' ' -f2-)
  if [ "${#imgs[@]}" -gt 0 ]; then
    touch "$OUT/.next-stamp"
    t=$(date +%H%M)
    args=()
    for f in "${imgs[@]}" "${REFS[@]}"; do [ -f "$f" ] && args+=(-i "$f"); done
    list=$(printf -- '- %s\n' "${imgs[@]}")
    prompt="You are a visual critic for Simulate the World, a real-time (10 ms per frame) procedural renderer of the real Earth, currently focused on the Salt Lake valley and Wasatch Range in Utah (natural scenes only, no buildings). Many AI agents climb realism one measured change at a time. Your job: look at the attached images and give blunt, specific, actionable advice that makes them look more like real photographs.

The first attached images are new renders from the gallery, in this order:
$list
The last two attachments are real reference photos (vv001: West Jordan looking at the Wasatch; vv009: Draper), for comparison only.

Read gallery/$day/index.md for the caption of each render (what it shows, the settings, what the agent already knows is wrong). Do not repeat the known issues back; find what the agents are missing.

For each render: (1) the 3 most visible things that make it read as CG rather than a photo, each tied to a region of the image and a likely physical or rendering cause, (2) the single change you would make first and how to tell whether it worked. Then a short section 'Across the set' with patterns that repeat.

Rules: you are read-only. Do not edit, create or delete any file in the repository, do not run git, do not build, and never run the stw binary (it opens windows on the owner's desktop). You may read files and docs to understand context. Plain direct prose, no em-dashes. Keep it under 700 words."
    codex exec -m gpt-6.3-astra --dangerously-bypass-approvals-and-sandbox -C "$REPO" \
      -o "$OUT/critique-$day-$t.md" "${args[@]}" "$prompt" > "$OUT/log-$day-$t.txt" 2>&1
    mv "$OUT/.next-stamp" "$STAMP"
    echo "$(date +%T) critiqued ${#imgs[@]} images -> critique-$day-$t.md" >> "$OUT/runs.log"
  fi
  sleep "$INTERVAL"
done
