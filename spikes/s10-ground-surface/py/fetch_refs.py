"""S10: collect evaluation-only ground reference photos from Wikimedia Commons.

The images are used only by the offline realism scorer. They are never read by
the engine, never committed (bench/references/heldout/ is gitignored) and never
copied to the gallery. Only the manifest (licence, author, source) is committed.

Three steps, because every candidate is looked at by a person or agent before it
is accepted:

  search <class> <query...>   query Commons, keep licence-OK JPEGs, append them
                              to /tmp/stw-s10-cand/<class>/candidates.jsonl
  preview <class> <n...>      fetch 330 px previews of chosen candidates and
                              tile them into numbered contact sheets
  accept <class> <n> <short_name> <view> <fov_m> [notes]
                              download the 1024 px thumbnail of candidate n into
                              bench/references/heldout/ground/<class>/ and
                              rewrite the manifest

Downloads are skipped when the file already exists. Run with python3 -I.
"""

import json
import os
import re
import sys
import time
import urllib.error
import urllib.parse
import urllib.request

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", "..", ".."))
IMG_DIR = os.path.join(ROOT, "bench", "references", "heldout", "ground")
MANIFEST = os.path.join(ROOT, "bench", "references", "ground-manifest.json")
CAND = "/tmp/stw-s10-cand"
API = "https://commons.wikimedia.org/w/api.php"
UA = "stw-s10-refs/0.1 (research)"
CLASSES = ("talus", "oak_litter", "gravel_fan")
OK_LICENCE = re.compile(r"^(cc0|public domain|pd\b|cc by(-sa)? \d)", re.I)


def get(url, path=None):
    req = urllib.request.Request(url, headers={"User-Agent": UA})
    for attempt in range(6):
        try:
            with urllib.request.urlopen(req, timeout=60) as r:
                data = r.read()
            break
        except urllib.error.HTTPError as e:
            if e.code != 429 or attempt == 5:
                raise
            print("429, waiting", e.headers.get("retry-after"), file=sys.stderr)
            time.sleep(int(e.headers.get("retry-after", "30")) + 2)
    time.sleep(2)  # stay well under the Wikimedia rate limits
    if path:
        tmp = path + ".part"
        with open(tmp, "wb") as f:
            f.write(data)
        os.replace(tmp, path)
    return data


def strip_html(s):
    return re.sub(r"\s+", " ", re.sub(r"<[^>]+>", "", s or "")).strip()


def query(params, thumb=False):
    params = dict(params, action="query", format="json", prop="imageinfo",
                  iiprop="url|extmetadata|size|mime")
    if thumb:  # thumbnail URLs cost more API quota, so only ask when needed
        params.update(iiurlwidth=1024, iiurlheight=1024)
    return json.loads(get(API + "?" + urllib.parse.urlencode(params)))


def info_of(page):
    ii = (page.get("imageinfo") or [{}])[0]
    md = ii.get("extmetadata", {})
    val = lambda k: strip_html(md.get(k, {}).get("value", ""))
    return {
        "title": page["title"],
        "source_page": ii.get("descriptionurl", ""),
        "download_url": (ii.get("thumburl") or ii.get("url", "")).split("?")[0],
        "author": val("Artist"),
        "licence": val("LicenseShortName"),
        "licence_url": val("LicenseUrl"),
        "original_size": [ii.get("width", 0), ii.get("height", 0)],
        "mime": ii.get("mime", ""),
        "desc": val("ImageDescription")[:200],
    }


def cand_path(cls):
    return os.path.join(CAND, cls, "candidates.jsonl")


def load_cands(cls):
    p = cand_path(cls)
    if not os.path.exists(p):
        return []
    with open(p) as f:
        return [json.loads(line) for line in f if line.strip()]


def search(cls, q):
    os.makedirs(os.path.join(CAND, cls), exist_ok=True)
    cands = load_cands(cls)
    seen = {c["title"] for c in cands}
    res = query({"generator": "search", "gsrsearch": q + " filetype:bitmap",
                 "gsrnamespace": 6, "gsrlimit": 50})
    pages = sorted(res.get("query", {}).get("pages", {}).values(),
                   key=lambda p: p.get("index", 0))
    for p in pages:
        c = info_of(p)
        if c["title"] in seen or c["mime"] != "image/jpeg":
            continue
        if not OK_LICENCE.match(c["licence"]) or min(c["original_size"]) < 800:
            continue
        c["n"] = len(cands)
        cands.append(c)
        with open(cand_path(cls), "a") as f:  # saved as found
            f.write(json.dumps(c) + "\n")
    for c in cands[len(seen):]:
        print(c["n"], c["licence"], c["original_size"], c["title"][5:90])


def preview(cls, ns):
    cands = {c["n"]: c for c in load_cands(cls)}
    new = []
    for n in ns:
        c = cands[n]
        prev = os.path.join(CAND, cls, "%03d.jpg" % n)
        if not os.path.exists(prev):
            u = c["download_url"].replace("/commons/", "/commons/thumb/", 1)
            get(u + "/330px-" + u.rsplit("/", 1)[1], prev)
        new.append(c)
    sheets(cls, new)


def sheets(cls, cands):
    from PIL import Image, ImageDraw
    for i in range(0, len(cands), 6):
        group = cands[i:i + 6]
        sheet = Image.new("RGB", (3 * 340, 2 * 340), "white")
        draw = ImageDraw.Draw(sheet)
        for j, c in enumerate(group):
            im = Image.open(os.path.join(CAND, cls, "%03d.jpg" % c["n"]))
            im.thumbnail((330, 320))
            x, y = (j % 3) * 340, (j // 3) * 340
            sheet.paste(im, (x + 5, y + 18))
            draw.rectangle((x, y, x + 40, y + 16), fill="black")
            draw.text((x + 4, y + 3), str(c["n"]), fill="yellow")
        sheet.save(os.path.join(CAND, cls, "sheet_%03d.png" % group[0]["n"]))


def fit_1024(src, dst):
    """Commons serves fixed thumbnail buckets (1280 px), so shrink to 1024."""
    from PIL import Image
    im = Image.open(src).convert("RGB")
    k = 1024 / max(im.size)
    if k < 1:
        im = im.resize((round(im.width * k), round(im.height * k)), Image.LANCZOS)
    im.save(dst, "JPEG", quality=90)


def accept(cls, n, short, view, fov, notes):
    c = next(c for c in load_cands(cls) if c["n"] == n)
    os.makedirs(os.path.join(IMG_DIR, cls), exist_ok=True)
    path = os.path.join(IMG_DIR, cls, short + ".jpg")
    pages = query({"titles": c["title"]}, thumb=True)["query"]["pages"]
    c["download_url"] = info_of(next(iter(pages.values())))["download_url"]
    if not os.path.exists(path):
        get(c["download_url"], path + ".dl")
        fit_1024(path + ".dl", path)
        os.remove(path + ".dl")
    man = {"images": []}
    if os.path.exists(MANIFEST):
        with open(MANIFEST) as f:
            man = json.load(f)
    imgs = man["images"]
    name = cls + "/" + short + ".jpg"
    old = [j for j, i in enumerate(imgs) if i["file"] == name]
    k = sum(1 for i in imgs[:old[0] if old else None] if i["class"] == cls)
    entry = {
        "file": name, "class": cls,
        "source_page": c["source_page"], "download_url": c["download_url"],
        "author": c["author"], "licence": c["licence"],
        "licence_url": c["licence_url"], "original_size": c["original_size"],
        "view": view, "fov_m": fov,
        "split": "heldout" if k % 3 == 2 else "dev", "notes": notes,
    }
    if old:  # re-accepting keeps the position, so the split does not move
        imgs[old[0]] = entry
    else:
        imgs.append(entry)
    out = {
        "schema": "stw.refmanifest/1",
        "purpose": "evaluation-only references for ground/realism_score "
                   "(spike S10); never read by the engine; images live in "
                   "bench/references/heldout/ground/ (gitignored)",
        "created": "2026-12-10",
        "images": imgs,
    }
    tmp = MANIFEST + ".part"
    with open(tmp, "w") as f:
        json.dump(out, f, indent=1, ensure_ascii=False)
        f.write("\n")
    os.replace(tmp, MANIFEST)
    print("ok", path, os.path.getsize(path), entry["split"])


def main():
    a = sys.argv[1:]
    if len(a) >= 3 and a[0] == "search" and a[1] in CLASSES:
        search(a[1], " ".join(a[2:]))
    elif len(a) >= 3 and a[0] == "preview" and a[1] in CLASSES:
        preview(a[1], [int(x) for x in a[2:]])
    elif len(a) >= 6 and a[0] == "accept" and a[1] in CLASSES:
        accept(a[1], int(a[2]), a[3], a[4], float(a[5]), " ".join(a[6:]))
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main()
