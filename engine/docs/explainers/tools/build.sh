#!/usr/bin/env bash
# Build docs/explainers/massive-vegetation.pdf from the Markdown source.
# Needs pandoc and google-chrome. CPU only. Run from anywhere.
set -euo pipefail
cd "$(dirname "$0")/.."
nice -n 19 python3 tools/make_figures.py
nice -n 19 pandoc massive-vegetation.md -s --css tools/print.css \
  --metadata pagetitle="Millions of trees, billions of blades" \
  -o massive-vegetation.html
nice -n 19 google-chrome --headless=new --disable-gpu --no-pdf-header-footer \
  --print-to-pdf="$PWD/massive-vegetation.pdf" "file://$PWD/massive-vegetation.html" 2>/dev/null
rm -f massive-vegetation.html
pdfinfo massive-vegetation.pdf | grep -E "Pages|File size"
