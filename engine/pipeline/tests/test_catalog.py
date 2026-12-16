"""Catalog completeness, the open/research profile gate and ATTRIBUTION (data-pipeline-0002)."""
import copy

import pytest

from pipeline import catalog
from pipeline.catalog import CatalogError, Item, ProfileError


def _fake_fabdem():
    base = copy.deepcopy(catalog.load("copernicus-glo30-utah").doc)
    base["id"] = "fabdem-v1-2-fake"
    p = base["properties"]
    p["title"] = "FABDEM V1-2 (fake item for the profile test)"
    p["stw:license_class"] = "nc"
    p["stw:license"] = "CC BY-NC-SA 4.0"
    p["stw:attribution"] = "Hawker et al. 2022, FABDEM"
    p["stw:product"] = "dtm"
    return Item(base)


def test_catalog_complete():
    frac, probs = catalog.completeness()
    assert frac == 1.0, probs


def test_every_elevation_item_has_documented_datum():
    for it in catalog.load().values():
        d = it.datum
        for k in ("horizontal_frame", "vertical_datum", "geoid_model", "pixel_registration"):
            assert d["sources"][k], (it.id, k)


def test_open_profile_rejects_nc_item():
    items = [catalog.load("copernicus-glo30-utah"), _fake_fabdem()]
    with pytest.raises(ProfileError, match="fabdem-v1-2-fake"):
        catalog.gate(items, "open")
    assert catalog.gate(items, "research")


def test_open_profile_rejects_unverified_ugrc():
    items = [catalog.load("usgs-3dep-1m-ut-2023-saltlakeco"), catalog.load("ugrc-wasatch-2013-0p5m")]
    with pytest.raises(ProfileError, match=r"ugrc-wasatch-2013-0p5m \(unverified\)"):
        catalog.gate(items, "open")
    catalog.gate(items, "research")


def test_open_profile_accepts_open_inputs():
    ids = ["copernicus-glo30-utah", "egm2008-2_5", "usgs-3dep-1m-ut-statewide-ncentral-2020",
           "usgs-3dep-1m-ut-2023-saltlakeco", "geoid12b-conus", "geoid18-conus"]
    catalog.gate([catalog.load(i) for i in ids], "open")


def test_incomplete_item_fails_build():
    it = _fake_fabdem()
    it.p["stw:license_class"] = "cc-by"
    del it.p["stw:datum"]["sources"]["geoid_model"]
    with pytest.raises(CatalogError, match="geoid_model"):
        catalog.gate([it], "open")


def test_attribution_has_copernicus_licence_wording():
    att = catalog.attribution([catalog.load("copernicus-glo30-utah"), catalog.load("copernicus-glo90")])
    # Art. 6(b) of the GLO-30-F and GLO-90-F licences (adapted data), and Art. 6(c) disclaimer
    assert ("produced using Copernicus WorldDEM-90 © DLR e.V. 2010-2014 and © Airbus Defence and "
            "Space GmbH 2014-2018 provided under COPERNICUS by the European Union and ESA; all rights reserved") in att
    assert "produced using Copernicus WorldDEM-30" in att
    assert "do not incur any liability for any use of the Copernicus WorldDEM-90" in att
