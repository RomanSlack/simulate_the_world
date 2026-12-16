"""Normalize: injection suite (quick) and fail-closed behaviour (data-pipeline-0003)."""
import numpy as np
import pytest

from pipeline import catalog
from pipeline.normalize import DatumError, injection, to_world


def test_injection_suite_quick():
    res = injection.run(quick=True)
    assert res["pipeline/datum_injection_err_m"] <= 0.01, [c for c in res["cases"] if c["err_m"] > 0.01]
    assert all(v.startswith("raised") for v in res["fail_closed"].values()), res["fail_closed"]
    assert res["seconds"] < 60


def test_control_marks_chain():
    c = injection.control_marks()
    assert c["n"] >= 5
    assert c["max_abs_chain_geoid_err_m"] <= 0.005
    assert c["max_abs_world_horiz_resid_m"] <= 0.001


def test_unknown_record_fails_closed():
    rec = catalog.load("usgs-3dep-1m-ut-2023-saltlakeco").datum
    with pytest.raises(DatumError):
        to_world(dict(rec, vertical_datum="NGVD29"), np.array([430000.0]), np.array([4495000.0]), np.array([0.0]))
