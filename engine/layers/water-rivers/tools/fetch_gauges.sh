#!/bin/bash
# water-rivers-0001: USGS gauge data for the Salt Lake region (public domain).
#  - daily mean discharge (parameter 00060) per site from NWIS water services
#  - every channel measurement (width, area, velocity, discharge) in the region from the
#    Water Data OGC API (collection channel-measurements)
# Each file is written as it arrives; existing non-empty files are skipped on a rerun.
set -u
D=${STW_DATA:-/data/stw}/raw/water-rivers/nwis
mkdir -p "$D"
SITES="10168500 10170000 10167500 10171000 10167000 10172200 10172500 10168000 10169500 10170250 10172600 10168200 10169800 10171500 10172000 10164500 10167450 10168499 10169999"
for s in $SITES; do
  f=$D/dv_$s.rdb
  [ -s "$f" ] && grep -q "^USGS" "$f" && continue
  curl -s -m 120 "https://waterservices.usgs.gov/nwis/dv/?format=rdb&sites=$s&parameterCd=00060&startDT=1900-01-01&statCd=00003" > "$f.tmp" && mv "$f.tmp" "$f"
  echo "$s $(grep -c '^USGS' "$f")"
done
f=$D/channel_meas_aoi.csv
[ -s "$f" ] || curl -s -m 300 "https://api.waterdata.usgs.gov/ogcapi/v1/collections/channel-measurements/items?f=csv&bbox=-112.10,40.40,-111.50,40.90&limit=50000" > "$f"
f=$D/sites.rdb
[ -s "$f" ] || curl -s -m 60 "https://waterservices.usgs.gov/nwis/site/?format=rdb&sites=$(echo $SITES | tr ' ' ,)&siteOutput=expanded" > "$f"
(cd "$D" && sha256sum dv_*.rdb channel_meas_aoi.csv sites.rdb > SHA256SUMS)
