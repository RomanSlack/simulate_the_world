#!/usr/bin/env bash
# Fetch the EGM2008 2.5' geoid grid (GeographicLib packaging) and the
# Copernicus GLO-30 tile list into $STW_DATA (default /data/stw), verifying
# checksums. Provenance: layers/planet-shape/catalog/egm2008-2_5.stac.json.
# Skips files already present.
set -euo pipefail
DATA="${STW_DATA:-/data/stw}"
mkdir -p "$DATA/raw/egm2008" "$DATA/raw/copernicus_glo30/meta"
cd "$DATA/raw/egm2008"
if [ ! -f geoids/egm2008-2_5.pgm ]; then
  curl -sSL -o egm2008-2_5.tar.bz2 \
    "https://sourceforge.net/projects/geographiclib/files/geoids-distrib/egm2008-2_5.tar.bz2/download"
  echo "d602e13446a4a4a23f39aecfe6a2a0760a1bc6c1b497482c2ebc9f7d513be699  egm2008-2_5.tar.bz2" | sha256sum -c
  tar xjf egm2008-2_5.tar.bz2
fi
echo "fab040a55dfabe782be89a89b2ba7e4a73183513a9813e24a3f80e7b6ed61dbf  geoids/egm2008-2_5.pgm" | sha256sum -c
cd "$DATA/raw/copernicus_glo30/meta"
if [ ! -f tileList.txt ]; then
  curl -sS -o tileList.txt https://copernicus-dem-30m.s3.amazonaws.com/tileList.txt
fi
wc -l tileList.txt
