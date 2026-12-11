"""Write references-manifest.json for S5c (committed: licences, annotations, clean range,
curation, split) from the S5b manifest and the S5c fetch manifest in $STW_DATA. Photos
never enter git or the gallery.

S5c changes to the reference set:
- `clean_rel` [lo, hi]: relative crown height (0 base, 1 top) seen against clean sky. Height
  bins outside it are not scored; whole-tree metrics use only photos clean over [0, 1].
  This re-admits S5b photos excluded because only the upper crown was clean.
- 4 new photos from a screen of 744 Commons candidates (categories Abies lasiocarpa,
  Picea engelmannii, plus full-text search), 19 downloaded, 4 usable.
- Split rule, fixed before any scoring: S5b splits kept; photos added in S5c, sorted by
  file name, alternate holdout, tune, holdout, ...
"""

import json
import os
import re
from pathlib import Path

HERE = Path(__file__).parent
REFDIR = Path(os.environ.get("STW_DATA", "/data/stw")) / "bench" / "refs" / "heldout" / "trees-conifer"

# Annotations of S5c photos (pixels of the downloaded file, read by eye from a 10% grid,
# about +-30 px; pien-12 extents from its Otsu mask) and clean ranges.
NEW = {
    "abla-14.jpg": dict(top_xy=[1010, 219], base_xy=[1000, 2400], left_x=700, right_x=1360, clean_rel=[0.50, 1.0],
                        base_visible=False, background="sky above 0.5 of height, forest and dead snags below", open_grown=False,
                        notes="Windswept fir, Copper Mountain NV. Base hidden behind snags (estimated). Dead silver snags right of the crown below 0.5."),
    "abla-17.jpg": dict(top_xy=[591, 91], base_xy=[594, 707], left_x=478, right_x=798, clean_rel=[0.45, 1.0],
                        base_visible=True, background="sky and cumulus above 0.45, meadow and dead neighbours below", open_grown=True,
                        notes="Logan Pass, Glacier NP. A second, shorter leader on the right shares the crown. Dead firs at both sides touch the lower crown."),
    "abla-20.jpg": dict(top_xy=[1336, 231], base_xy=[1336, 1090], left_x=1230, right_x=1420, clean_rel=[0.30, 1.0],
                        base_visible=False, background="sky above 0.3, rock ridge and shrubs below", open_grown=True,
                        notes="Lone spire, Mount Rainier (Paradise). Lower crown merges with shrubs; base estimated at the ground line."),
    "pien-12.jpg": dict(top_xy=[947, 225], base_xy=[1010, 1147], left_x=618, right_x=1360, clean_rel=[0.0, 1.0],
                        base_visible=True, background="cloudy sky (black and white print), grass", open_grown=True,
                        notes="USFS print 492130, Hopewell Lake, Carson NF, 1959. Lone open-grown Engelmann spruce, whole crown against sky; horizon trees beyond the right edge are clipped."),
}
NEW_REJECT = {
    "abla-11.jpg": "only the top 0.3 of the crown is against sky (snowfield and forest behind)",
    "abla-12.jpg": "twin firs merge into one crown; lower crown against forest",
    "abla-13.jpg": "same scene as abla-12",
    "abla-15.jpg": "two firs overlap; left side merges with neighbours",
    "abla-16.jpg": "crowns against a grey mountain face; base not visible",
    "abla-18.jpg": "base not visible; lower crown merges with neighbours",
    "abla-19.jpg": "three tops merge; forest behind",
    "abla-21.jpg": "twin leaders; base hidden behind Veratrum",
    "pien-05.jpg": "only the top 0.28 against sky; aspens behind",
    "pien-06.jpg": "grove of overlapping spruces",
    "pien-07.jpg": "same grove as pien-06",
    "pien-08.jpg": "crown cut by the left image edge",
    "pien-09.jpg": "crown cut by the bottom edge; base not visible",
    "pien-10.jpg": "tops of a stand; base not visible",
    "pien-11.jpg": "only the top 0.3 against sky; forest behind",
}
# S5b exclusions re-admitted with a clean range (read from the 10% grid).
READMIT = {
    "abla-02.jpg": [0.58, 1.0],
    "pien-02.jpg": [0.45, 1.0],
    "pien-03.jpg": [0.58, 1.0],
    "pien-04.jpg": [0.42, 1.0],
}

s5b = json.loads((HERE.parent / "s5b-conifer-realism" / "references-manifest.json").read_text())["photos"]
fetch = json.loads((REFDIR / "manifest-s5c-fetch.json").read_text())
photos = []
for e in s5b:
    e = dict(e)
    if e["file"] in READMIT:
        e["s5b_exclude"] = e.pop("exclude")
        e["clean_rel"] = READMIT[e["file"]]
    elif "split" in e:
        e["clean_rel"] = [0.0, 1.0]
    photos.append(e)
for f in fetch:
    e = {k: f[k] for k in ("file", "species", "commons_title", "source_url", "author", "licence", "licence_url")}
    e["download_url"] = re.sub(r"\?.*$", "", f["download_url"])
    if f["file"] in NEW:
        e.update(NEW[f["file"]])
    else:
        e["exclude"] = NEW_REJECT[f["file"]]
    photos.append(e)
added = sorted([e["file"] for e in photos if e["file"] in NEW or e["file"] in READMIT])
for i, fn in enumerate(added):
    for e in photos:
        if e["file"] == fn:
            e["split"] = "holdout" if i % 2 == 0 else "tune"
doc = {
    "about": "Evaluation-only reference photos for spikes S5b and S5c (trees-conifer). Files live under "
    "$STW_DATA/bench/refs/heldout/trees-conifer/ and are never committed, never used as textures, never put in the "
    "gallery. From Wikimedia Commons (S5b on 2026-12-10, S5c on 2026-12-10/11) as 1920 px thumbnails or originals; "
    "licences as stated by Commons at download time. Annotations are pixels in the downloaded file. clean_rel is the "
    "relative crown height range seen against clean sky (S5c).",
    "photos": photos,
}
(HERE / "references-manifest.json").write_text(json.dumps(doc, indent=1, ensure_ascii=False) + "\n")
use = [e for e in photos if "exclude" not in e]
print(len(use), "used of", len(photos), "| tune", sum(e["split"] == "tune" for e in use), "holdout", sum(e["split"] == "holdout" for e in use))
for e in use:
    print(f"  {e['file']:12s} {e['split']:8s} clean {e['clean_rel']}")
