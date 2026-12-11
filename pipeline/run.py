"""Entry point that works under `python -I` (isolated mode drops the script directory and
PYTHONPATH from sys.path, which we want when reading downloaded files).

    /data/stw/.venv/bin/python -I pipeline/run.py <module> [args...]

e.g. `pipeline/run.py ingest.glo90 download`. <module> is relative to the pipeline package.
"""
import runpy
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

if __name__ == "__main__":
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    mod = "pipeline." + sys.argv[1]
    sys.argv = [mod] + sys.argv[2:]
    runpy.run_module(mod, run_name="__main__", alter_sys=True)
