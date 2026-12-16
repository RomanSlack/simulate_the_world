"""Write references-manifest.json (committed: licences, annotations, curation, split) from
the fetch manifest in $STW_DATA. Photos themselves never enter git.

Curation was decided by viewing the segmentation masks (score.py refs): a photo is excluded
when its background merges with the crown, because the silhouette statistics would then
measure the background, not the tree.
"""

import json
import os
from pathlib import Path

REFDIR = Path(os.environ.get("STW_DATA", "/data/stw")) / "bench" / "refs" / "heldout" / "trees-conifer"
EXCLUDE = {
    "abla-02.jpg": "lower crown merges with background forest (clean against sky only in the top 35 to 45%)",
    "abla-04.jpg": "subsp. arizonica (corkbark fir), and the pale crown is lost against a bright background",
    "abla-05.jpg": "background forest merges with the left of the crown",
    "abla-06.jpg": "mountains and neighbours merge with the crown; outline unreliable",
    "abla-07.jpg": "yellow aspens behind the right side merge with the crown",
    "pien-02.jpg": "lower crown merges with background forest; identification doubtful (may be subalpine fir)",
    "pien-03.jpg": "lower crown merges with ground and forest",
    "pien-04.jpg": "lower crown merges with ground; low resolution",
}
HOLDOUT = {"abla-03.jpg", "abla-09.jpg"}
KEYS = ["file", "species", "commons_title", "source_url", "download_url", "author", "licence", "licence_url",
        "width", "height", "top_xy", "base_xy", "base_visible", "left_x", "right_x", "background", "open_grown", "notes"]

src = json.loads((REFDIR / "manifest.json").read_text())
photos = []
for a in src:
    e = {k: a[k] for k in KEYS if k in a}
    if a["file"] in EXCLUDE:
        e["exclude"] = EXCLUDE[a["file"]]
    else:
        e["split"] = "holdout" if a["file"] in HOLDOUT else "tune"
    photos.append(e)
doc = {
    "about": "Evaluation-only reference photos for spike S5b (trees-conifer). Files live under "
    "$STW_DATA/bench/refs/heldout/trees-conifer/ and are never committed, never used as textures, never put in the "
    "gallery. Fetched from Wikimedia Commons on 2026-12-10 as 1920 px thumbnails; licences as stated by Commons at "
    "download time. Annotations are pixels in the downloaded file, read by eye (about +-20 to 40 px). Curation and "
    "the tune/holdout split by claude-agent-trees after viewing the segmentation masks.",
    "photos": photos,
}
out = Path(__file__).parent / "references-manifest.json"
out.write_text(json.dumps(doc, indent=1, ensure_ascii=False) + "\n")
print(sum("exclude" not in e for e in photos), "used of", len(photos), "->", out)
