#!/bin/bash
# Variant stills for atmosphere-0013 (pod): multi.sh TAG:ARGS [TAG:ARGS ...], ARGS comma-separated.
set -e
for x in "$@"; do layers/atmosphere/tools/valley/shots.sh ${x%%:*} $(echo ${x#*:} | tr , ' '); done
