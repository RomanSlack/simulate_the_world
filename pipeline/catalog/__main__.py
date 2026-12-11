"""python -I pipeline/run.py catalog [--files]: print pipeline/catalog_complete."""
import sys

from . import completeness, load

frac, probs = completeness(check_files="--files" in sys.argv)
for k, v in probs.items():
    print(k, v)
print(f"pipeline/catalog_complete = {frac:.3f} over {len(load())} items")
sys.exit(0 if frac == 1.0 else 1)
