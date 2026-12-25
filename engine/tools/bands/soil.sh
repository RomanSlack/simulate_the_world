#!/bin/bash
# Do the soil tile's levels agree in light, mean height and roughness? Runs swarm/soil's soil_gen.slang
# on the CPU, on a pod: INC=<absolute folder with soil_gen.slang> tools/remote tools/bands/soil.sh
set -euo pipefail
cd "$(dirname "$0")"; S=${SLANGC:-${STW_DATA:-/data/stw}/tools/slang/2026.23.1/bin/slangc}; O=$(mktemp -d /tmp/band-soil.XXXX)
"$S" soil_probe.slang -I "${INC:?folder with soil_gen.slang}" -target cpp -entry main -stage compute -o "$O/soil_gen.cpp"
g++ -std=c++17 -O2 -w -pthread -I "$O" -I "$(dirname "$S")/../include" soil.cpp -o "$O/soil"
"$O/soil" "$O"; OMP_NUM_THREADS=4 "${PYTHON:-/root/l6/venv/bin/python}" soil.py "$O"
