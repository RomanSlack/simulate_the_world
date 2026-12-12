#!/bin/bash
# Render several bench/alpine views in one pod session: bench/alpine/batch.sh NAME VIEW... [-- extra stw flags]
# Outputs out/alpine/NAME/VIEW/shot-00000.ppm (tools/remote pulls them back). One build, one ssh session.
set -euo pipefail
NAME=$1; shift; VIEWS=(); while [ $# -gt 0 ] && [ "$1" != "--" ]; do VIEWS+=("$1"); shift; done; [ "${1:-}" = "--" ] && shift
for v in "${VIEWS[@]}"; do bench/alpine/render.sh "$v" "out/alpine/$NAME/$v" "$@" || echo "$v failed"; done
