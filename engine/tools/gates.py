#!/usr/bin/env python3
"""Hard rules of AGENTS.md that a machine can check in seconds, on what HEAD adds to BASE.

  tools/gates.py [BASE] [HEAD]     (default: origin/main HEAD; needs git and python3 only)

Prints one line per violation (check, file:line, what) and exits 1 if there is one.
Only added files and added lines count, so old cases on main never fail a new branch.

  asset      rule 1  image, model, sound or HDR file outside gallery, bench references, golden
  size       rule 2  a blob over 1 MB (gallery/README.md) in any commit, even if deleted later
  binary     rule 2  any other binary file outside those folders (compiled probe shaders in
                     shaders/gen/ are an existing practice and pass)
  photo      rule 1  engine code that opens an image or names a photo or reference folder
  random     rule 3  random numbers without a seed; the clock inside a layer's library code
  interface  rule 6  a shader file or Rust item that another layer uses now, that no other
                     layer used on BASE, and that the owner's README does not name
                     (naming it there publishes it)
  adr        rule 8  number used twice, no status, a new or changed one not Proposed, or an
                     added line in engine/layers or engine/apps citing one that has no file
  em-dash    style   the character in an added line

Text search, not a compiler: an image path built at run time or iteration over a HashMap
gets past it. Tests, examples and src/bin tools may read bench references.
"""
import collections, re, subprocess, sys

args = sys.argv[1:] + ["origin/main", "HEAD"][len(sys.argv) - 1:]
BASE, HEAD = args[0], args[1]
LIMIT = 1_000_000
ALLOWED = re.compile(r"^(engine/)?(gallery/|bench/refs/|bench/references/)|/golden[^/]*/")
ASSET = re.compile(r"\.(jpe?g|png|webp|gif|bmp|tga|tiff?|ppm|pgm|pfm|exr|hdr|hdri|svg|ico|ktx2?|dds|avif|heic|psd"
                   r"|gltf|glb|obj|fbx|stl|ply|dae|abc|usd[acz]?|blend|spp|sbsar|wav|mp3|ogg|flac|aiff?|m4a|mp4|webm|mov)$", re.I)
TOOLCODE = re.compile(r"/(tests|examples|benches|tools)/|/src/bin/")
PHOTO = [re.compile(r"""bench/(refs|references)|stw/refs|["'/]refs/"""),
         re.compile(r"""(open|read|load|include_bytes|include_str|decode)\w*!?\s*\(.*\.(jpe?g|png|webp|exr|hdr|tiff?)\b""", re.I),
         re.compile(r"image::(open|load|ImageReader|io)|ImageReader::|png::Decoder|jpeg_decoder|zune_\w+::"),
         re.compile(r"^\s*(image|png|jpeg-decoder|zune-[a-z]+|exr|tiff|gltf|tobj|rodio|hound)\s*=")]
RAND = {".rs": re.compile(r"thread_rng|rand::(random|rng)\b|from_entropy|from_os_rng|OsRng|getrandom|fastrand::|RandomState|DefaultHasher"),
        ".py": re.compile(r"default_rng\(\s*\)|RandomState\(\s*\)|random\.Random\(\s*\)"
                          r"|(?<![\w.])(np\.random|numpy\.random|random)\.(random|rand|randn|randint|normal|uniform|choice|choices|shuffle|sample|gauss|permutation)\("),
        ".sh": re.compile(r"\$RANDOM|\$\{RANDOM|\bshuf\b(?!.*--random-source)")}
CLOCK = re.compile(r"SystemTime::now|Utc::now|Local::now")

bad = collections.defaultdict(list)


def git(*a, stdin=None):
    r = subprocess.run(["git", "-c", "core.quotepath=off", *a], input=stdin, capture_output=True)
    if r.returncode:
        sys.exit(f"gates: git {' '.join(a)[:120]}: {r.stderr.decode(errors='replace').strip()}")
    return r.stdout


def text(*a):
    return git(*a).decode("utf8", "replace")


def contents(rev, files):
    """{file: text} with one git process."""
    raw, out, i = git("cat-file", "--batch", stdin="".join(f"{rev}:{f}\n" for f in files).encode()), {}, 0
    for f in files:
        end = raw.index(b"\n", i)
        size = int(raw[i:end].split()[-1])
        out[f], i = raw[end + 1:end + 1 + size].decode("utf8", "replace"), end + 2 + size
    return out


def tree(rev, *paths):
    return text("ls-tree", "-r", "--name-only", rev, "--", *paths).splitlines()


def without_tests(src):
    return re.split(r"#\[cfg\(test\)\]\s*(?:pub\s+)?mod\b", src)[0]


MB = text("merge-base", BASE, HEAD).strip()
DIFF = ["--no-ext-diff", "--no-textconv", "--no-renames", "--diff-filter=d", MB, HEAD]

# Files: assets, binaries, sizes (every blob of every commit: git keeps them all).
added = set(text("diff", "--name-only", "--diff-filter=A", "--no-renames", MB, HEAD).splitlines())
binary = {l.split("\t")[2] for l in text("diff", "--numstat", *DIFF).splitlines() if l.startswith("-\t-\t")}
for f in sorted(added | binary):
    if ALLOWED.search(f):
        continue
    if ASSET.search(f):
        bad["asset"].append((f, "image, model, sound or HDR outside gallery, references and golden"))
    elif f in binary and not re.search(r"/shaders/gen/[^/]+\.spv$", f):
        bad["binary"].append((f, "binary file in git"))
blobs = [l.split(" ", 1) for l in text("rev-list", "--objects", f"{BASE}..{HEAD}").splitlines() if " " in l]
sizes = git("cat-file", "--batch-check=%(objecttype) %(objectsize)", stdin="".join(b[0] + "\n" for b in blobs).encode()).decode().splitlines()
now = {l.split()[2] for l in text("ls-tree", "-r", HEAD).splitlines()}
for (sha, f), s in zip(blobs, sizes):
    kind, n = s.split()
    if kind == "blob" and int(n) > LIMIT:
        bad["size"].append((f, f"{int(n) / 1e6:.2f} MB, blob {sha[:9]}" + ("" if sha in now else ", replaced or deleted later but still in the history")))

# Added lines.
lines, f, n = [], None, 0
for l in text("diff", "-U0", *DIFF).split("\n"):
    if l.startswith("+++ "):
        f = l[6:].rstrip("\t")
    elif l.startswith("@@ "):
        n = int(re.search(r"\+(\d+)", l)[1])
    elif l.startswith("+") and f:
        lines.append((f, n, l[1:]))
        n += 1
code = {f for f, _, _ in lines if re.search(r"\.(rs|py|slang)$", f)}
src = contents(HEAD, sorted(code))
lib_end = {f: without_tests(t).count("\n") + 1 for f, t in src.items()}
for f, n, l in lines:
    ext = f[f.rfind("."):]
    at = f"{f}:{n}"
    if "\u2014" in l:
        bad["em-dash"].append((at, l.strip()[:100]))
    bare = re.sub(r"(^|\s)(//|#(?!\[|include)).*", "", l)
    engine = re.match(r"engine/(layers|apps)/", f) and not TOOLCODE.search(f)
    if engine and (ext in (".rs", ".slang") and n <= lib_end[f] or f.endswith("Cargo.toml")) and any(p.search(bare) for p in PHOTO):
        bad["photo"].append((at, l.strip()[:120]))
    seeded = ext == ".py" and re.search(r"random\.seed\(\s*[^)\s]", src[f])
    if ext in RAND and not seeded and RAND[ext].search(bare):
        bad["random"].append((at, l.strip()[:120]))
    if engine and f.startswith("engine/layers/") and ext == ".rs" and n <= lib_end[f] and CLOCK.search(bare):
        bad["random"].append((at, "clock in layer code: " + l.strip()[:100]))


# Rule 6: what each layer takes from another layer, and whether the owner's README names it.
def layer(f):
    return f.split("/")[2] if f.startswith("engine/layers/") else "apps/stw"


def foreign(rev):
    """{(user, owner, thing): first file}, for things the owner's README does not name."""
    fs = [f for f in tree(rev, "engine/layers", "engine/apps") if re.search(r"\.(rs|slang)$|^engine/layers/[^/]+/README\.md$", f)]
    t = contents(rev, fs)
    readme = {layer(f): s for f, s in t.items() if f.endswith("README.md")}
    where, out = collections.defaultdict(list), {}
    for f in fs:
        where[f.split("/")[-1]].append(f)
    for f, s in t.items():
        me = layer(f)
        if f.endswith(".slang"):
            for name in re.findall(r'^\s*#include\s+"([^"]+)"', s, re.M):
                cand = where[name.split("/")[-1]]
                if cand and (".." in name or not any(layer(c) == me for c in cand)):
                    owner, stem = layer(cand[0]), name.split("/")[-1]
                    if owner != me and stem not in readme.get(owner, "") and stem[:-6] not in readme.get(owner, ""):
                        out.setdefault((me, owner, "shader " + stem), f)
        elif f.endswith(".rs") and me != "apps/stw" and not TOOLCODE.search(f):
            for owner, path, items in re.findall(r"\bstw_([a-z_]+)::((?:\w+::)*)(\{[^}]*\}|\w+)", without_tests(s)):
                owner = owner.replace("_", "-")
                for item in re.findall(r"\w+", items):
                    if owner != me and owner in readme and not re.search(rf"\b{item}\b", readme[owner]):
                        out.setdefault((me, owner, path + item), f)
    return out


old = {(owner, thing) for _, owner, thing in foreign(MB)}
users = collections.defaultdict(dict)
for (me, owner, thing), f in sorted(foreign(HEAD).items()):
    if (owner, thing) not in old:
        users[owner, thing][me] = f
for (owner, thing), u in users.items():
    bad["interface"].append((min(u.values()), f"{owner}/README.md does not name {thing}, used by {', '.join(u)}"))

# ADRs.
ADR = "engine/docs/decisions/"
adrs = [f for f in tree(HEAD, ADR) if re.match(ADR + r"\d{4}-", f)]
by_number = collections.defaultdict(list)
status = lambda s: (re.search(r"^\W*status\W+(\w+)", s, re.I | re.M) or [None, None])[1]
base_files = set(tree(MB, ADR))
head_adr, base_adr = contents(HEAD, adrs), contents(MB, [f for f in adrs if f in base_files])
for f in adrs:
    by_number[f[len(ADR):][:4]].append(f)
    s, before = status(head_adr[f]), status(base_adr[f]) if f in base_adr else None
    if s is None:
        bad["adr"].append((f, "no status line"))
    elif s != before and s.lower() != "proposed":
        bad["adr"].append((f, f"status {s} (was {before}): only a human accepts or closes an ADR"))
for num, fs in by_number.items():
    if len(fs) > 1:
        bad["adr"].append((fs[0], f"number {num} also used by " + ", ".join(x[len(ADR):] for x in fs[1:])))

cited = {}
for f, n, l in lines:
    if re.match(r"engine/(layers|apps)/", f):
        for num in re.findall(r"\bADR (\d{4})\b", l):
            if num not in by_number:
                cited.setdefault(num, []).append(f"{f}:{n}")
for num, at in sorted(cited.items()):
    bad["adr"].append((at[0], f"cites ADR {num}, which has no file ({len(at)} places)"))

for check in ("asset", "size", "binary", "photo", "random", "interface", "adr", "em-dash"):
    for where, what in bad[check]:
        print(f"{check:10} {where}  {what}")
print("gates:", ", ".join(f"{c} {len(bad[c])}" for c in ("asset", "size", "binary", "photo", "random", "interface", "adr", "em-dash")),
      f"({len(added)} files and {len(lines)} lines added, {text('rev-parse', '--short', MB).strip()}..{text('rev-parse', '--short', HEAD).strip()})")
sys.exit(any(bad.values()))
