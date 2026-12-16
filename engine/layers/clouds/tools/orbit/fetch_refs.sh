#!/bin/bash
# Evaluation-only satellite references for the orbit-cloud scorecard (clouds-0021). The engine
# never reads them. NASA GIBS WMS (EPSG:4326, anonymous), written to
# $STW_DATA/refs/clouds/orbit/<spot>_<date>_<layer>.png; existing files are skipped.
#   fetch_refs.sh SPOT LAT LON HALF_DEG DATE [PX]
# DATE YYYY-MM-DD fetches MODIS Terra daily layers; YYYY-MM-DDTHH:MM fetches GOES-West ABI at
# that instant (GIBS keeps a rolling archive of a few months; files are named ...THHMM...).
# The box is LAT +- HALF_DEG, LON +- HALF_DEG / cos(LAT) (square on the ground), PX x PX pixels.
set -euo pipefail
SPOT=$1 LAT=$2 LON=$3 HALF=$4 DATE=$5 PX=${6:-1200}
OUT=${STW_DATA:-/data/stw}/refs/clouds/orbit
mkdir -p "$OUT"
read S N W E < <(python3 -c "import math;la,lo,h=$LAT,$LON,$HALF;d=h/math.cos(math.radians(la));print(la-h,la+h,lo-d,lo+d)")
LAYERS="MODIS_Terra_CorrectedReflectance_TrueColor MODIS_Terra_CorrectedReflectance_Bands721 MODIS_Terra_Cloud_Optical_Thickness MODIS_Terra_Cloud_Top_Pressure_Day"
TAG=$DATE
if [[ $DATE == *T* ]]; then
  LAYERS="GOES-West_ABI_GeoColor GOES-West_ABI_Band2_Red_Visible_1km"
  TAG=${DATE//:/}; DATE=$DATE:00Z
fi
for L in $LAYERS; do
  F=$OUT/${SPOT}_${TAG}_${L}.png
  [ -s "$F" ] && continue
  curl -sf -m 120 -o "$F" "https://gibs.earthdata.nasa.gov/wms/epsg4326/best/wms.cgi?SERVICE=WMS&REQUEST=GetMap&VERSION=1.3.0&LAYERS=$L&STYLES=&CRS=EPSG:4326&BBOX=$S,$W,$N,$E&WIDTH=$PX&HEIGHT=$PX&FORMAT=image/png&TIME=$DATE" || { echo "fail $L"; rm -f "$F"; }
done
echo "$SPOT $TAG box lat $S..$N lon $W..$E" >> "$OUT/boxes.txt"
