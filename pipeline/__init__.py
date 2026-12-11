"""Simulate the World offline data pipeline (spec: pipeline/README.md).

Stages live in subpackages: catalog, ingest, normalize, tile. Data lives under $STW_DATA
(default /data/stw), never in git. Python API for bench and tools: read_page, height_at
(pipeline.tile.reader).
"""
import os
from pathlib import Path

STW = Path(os.environ.get("STW_DATA", "/data/stw"))
RAW = STW / "raw"
BUILDS = STW / "builds"
PROJ_DIR = STW / "proj"
REPO = Path(__file__).resolve().parents[1]


def read_page(build, layer, key):
    from .tile.reader import read_page as _rp
    return _rp(build, layer, key)


def height_at(build, lat, lon, level):
    from .tile.reader import height_at as _h
    return _h(build, lat, lon, level)
