"""Ingest stage: resumable downloads into the immutable raw store ($STW_DATA/raw)."""
import shutil

from .. import STW

MIN_FREE_GB = 20.0


def check_free(path=STW, min_gb=MIN_FREE_GB):
    """Abort (raise) when the data disk has less than min_gb free (pipeline/README.md, Ingest)."""
    free = shutil.disk_usage(path).free / 1e9
    if free < min_gb:
        raise RuntimeError(f"only {free:.1f} GB free on {path}; ingest stops below {min_gb} GB")
    return free
