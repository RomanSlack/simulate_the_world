#!/usr/bin/env python3
"""Live project dashboard: what is being worked on, what is waiting, what we are climbing toward.

    python3 tools/dashboard.py [--port 8787]

Read-only. Renders from the repo on every request (tasks, worktrees, LAYERS.md, gallery,
needs-you, git log), so it is always current. Stdlib only. Serves gallery files only.
"""
import argparse, html, json, os, re, subprocess, time
from datetime import datetime
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
WT = REPO.parent / ".claude" / "worktrees"
E = html.escape
_pod_cache = {"t": 0, "v": "unknown"}


def sh(*cmd, cwd=REPO, timeout=5):
    try:
        return subprocess.run(cmd, cwd=cwd, capture_output=True, text=True, timeout=timeout).stdout
    except Exception:
        return ""


def frontmatter(p):
    try:
        t = p.read_text(errors="replace")
    except Exception:
        return None
    m = re.match(r"---\n(.*?)\n---", t, re.S)
    if not m:
        return None
    d = {}
    for line in m.group(1).splitlines():
        if ":" in line:
            k, v = line.split(":", 1)
            d[k.strip()] = v.split("#")[0].strip().strip('"')
    return d if "id" in d else None


def ago(ts):
    s = time.time() - ts
    if s < 90:
        return "just now"
    if s < 5400:
        return f"{int(s / 60)} min ago"
    if s < 172800:
        return f"{s / 3600:.0f} h ago"
    return f"{s / 86400:.0f} d ago"


def tasks():
    """Main's task files, overridden by any worktree's newer copy (agents update status there)."""
    out = {}
    for p in (REPO / "tasks").glob("*/*.md"):
        d = frontmatter(p)
        if d:
            d["_where"] = "main"
            out[d["id"]] = d
    if WT.is_dir():
        for w in WT.iterdir():
            # last activity: newest of the last commit and any modified tracked file
            last = float(sh("git", "log", "-1", "--format=%ct", cwd=w).strip() or 0)
            for line in sh("git", "status", "--porcelain", "-uno", cwd=w).splitlines():
                f = w / line[3:].strip().strip('"')
                if f.is_file():
                    last = max(last, f.stat().st_mtime)
            workspace = w / "engine" if (w / "engine").is_dir() else w
            for p in (workspace / "tasks").glob("*/*.md"):
                d = frontmatter(p)
                if not d or d.get("status") not in ("claimed", "review"):
                    continue
                base = out.get(d["id"])
                if base is not None and base.get("status") == "done":
                    continue
                rank = {"open": 0, "claimed": 1, "review": 2}
                if base is None or rank[d["status"]] > rank.get(base.get("status"), 0) or (
                        rank[d["status"]] == rank.get(base.get("status"), 0) and last > base.get("_active", 0)):
                    d["_where"] = w.name
                    d["_active"] = last
                    out[d["id"]] = d
    return out


def needs():
    try:
        return json.loads((REPO / "docs/needs-you.json").read_text()).get("items", [])
    except Exception:
        return []


def layers():
    rows = []
    for line in (REPO / "LAYERS.md").read_text().splitlines():
        m = re.match(r"\|\s*\[(.)\]\s*\|\s*`([^`]+)`\s*\|\s*([^|]+)\|\s*([^|]*)\|\s*([^|]*)\|\s*(M\d)", line)
        if m:
            rows.append({"id": m.group(2), "name": m.group(3).strip(), "dive": m.group(5).strip() == "yes", "level": m.group(6)})
    return rows


def gallery(n=8):
    days = sorted((d for d in (REPO / "gallery").iterdir() if d.is_dir() and re.match(r"\d{4}-\d\d-\d\d", d.name)), reverse=True)
    items = []
    for d in days:
        caps = {}
        idx = d / "index.md"
        if idx.exists():
            for line in idx.read_text(errors="replace").splitlines():
                m = re.search(r"([\w.\-]+\.(?:jpg|jpeg|png|webp|gif|pdf|mp4))", line, re.I)
                if m:
                    caps[m.group(1)] = re.sub(r"[!\[\]()`*]|\S+\.(jpg|jpeg|png|webp|gif|pdf|mp4)", "", line).strip(" -:|")[:160]
        for f in d.iterdir():
            if f.suffix.lower() in (".jpg", ".jpeg", ".png", ".webp", ".gif", ".pdf", ".mp4"):
                items.append((f.stat().st_mtime, d.name, f.name, caps.get(f.name, "")))
        if len(items) > 60:
            break
    return sorted(items, reverse=True)[:n]


def _pod_loop():
    cfg = Path(os.environ.get("STW_DATA", "/data/stw")) / "runpod/ssh_config"
    while True:
        v = "not configured"
        if cfg.exists():
            out = sh("ssh", "-F", str(cfg), "-o", "ConnectTimeout=20", "-o", "BatchMode=yes", "stw-pod",
                     "nvidia-smi --query-gpu=name,utilization.gpu --format=csv,noheader", timeout=40).strip()
            v = f"{out} busy" if out else "not answering (stopped?)"
        _pod_cache.update(t=time.time(), v=v)
        time.sleep(60)


def pod():
    v = _pod_cache["v"]
    return v if v == "unknown" else f"{v} ({ago(_pod_cache['t'])})"


def page():
    T = tasks()
    by = {}
    for d in T.values():
        by.setdefault(d.get("status", "?"), []).append(d)
    today = datetime.now().strftime("%Y-%m-%d")
    done_today = [l for l in sh("git", "log", "--since=midnight", "--name-only", "--pretty=format:", "--", "tasks").splitlines() if l.strip()]
    done_ids = set()
    for f in set(done_today):
        d = frontmatter(REPO / f)
        if d and d.get("status") == "done":
            done_ids.add(d["id"])
    commits = sh("git", "log", "-12", "--pretty=format:%ar|%s").splitlines()
    L = layers()
    dive = [l for l in L if l["dive"]]
    lvl_count = {}
    for l in dive:
        lvl_count[l["level"]] = lvl_count.get(l["level"], 0) + 1

    def row(d, show_active=True):
        act = f'<span class=dim>{ago(d["_active"])}</span>' if show_active and d.get("_active") else ""
        return (f'<tr><td><b>{E(d.get("title", d["id"]))}</b><div class=dim>{E(d["id"])} &middot; {E(d.get("owner", ""))}'
                f'</div></td><td class=dim>{E(d.get("metric", ""))}</td><td>{act}</td></tr>')

    def table(lst, empty):
        if not lst:
            return f"<p class=dim>{empty}</p>"
        return "<table>" + "".join(row(d) for d in sorted(lst, key=lambda d: -d.get("_active", 0))) + "</table>"

    nd = needs()
    needs_html = "".join(f'<li><b>{E(i["title"])}</b><div class=dim>{E(i["do"])}</div></li>' for i in nd) or "<li class=dim>Nothing.</li>"
    gal = "".join(
        f'<figure><a href="/gallery/{E(day)}/{E(name)}">'
        + (f'<div class=pdf>PDF<br>{E(name)}</div>' if name.endswith(".pdf")
           else f'<video controls muted playsinline preload=none src="/gallery/{E(day)}/{E(name)}"></video>' if name.endswith(".mp4")
           else f'<img loading=lazy src="/gallery/{E(day)}/{E(name)}">')
        + f'</a><figcaption>{E(cap or name)}</figcaption></figure>'
        for _, day, name, cap in gallery())
    lay = "".join(f'<span class="chip {l["level"]}" title="{E(l["name"])}">{E(l["id"])} <b>{l["level"]}</b></span>' for l in dive)
    lvl_txt = ", ".join(f"{n} at {k}" for k, n in sorted(lvl_count.items()))
    com = "".join(f"<li><span class=dim>{E(c.split('|', 1)[0])}</span> {E(c.split('|', 1)[1] if '|' in c else c)}</li>" for c in commits)

    return f"""<!doctype html><html><head><meta charset=utf-8><meta name=viewport content="width=device-width,initial-scale=1">
<meta http-equiv=refresh content=30><title>Simulate the World: live</title><style>
*{{box-sizing:border-box}} body{{font:15px/1.45 system-ui,sans-serif;margin:0;background:#0f1115;color:#dde}}
main{{max-width:1150px;margin:auto;padding:1.2em}} h1{{font-size:1.4em;margin:.2em 0}} h2{{font-size:1.05em;margin:1.4em 0 .4em;color:#9ab}}
.dim{{color:#8890a0;font-size:.85em}} .goal{{background:#161a22;border-left:4px solid #5b9;padding:.7em 1em}}
.stats{{display:flex;flex-wrap:wrap;gap:.6em;margin:.8em 0}} .stat{{background:#161a22;padding:.5em .9em;border-radius:6px}} .stat b{{font-size:1.3em;display:block}}
table{{width:100%;border-collapse:collapse}} td{{padding:.45em .4em;border-bottom:1px solid #222733;vertical-align:top;overflow-wrap:anywhere}}
td:nth-child(2){{width:28%}} td:nth-child(3){{width:9em;text-align:right}}
.grid{{display:grid;grid-template-columns:repeat(auto-fill,minmax(210px,1fr));gap:.7em}} figure{{margin:0;background:#161a22;border-radius:6px;overflow:hidden}}
figure img,figure video{{width:100%;height:130px;object-fit:cover;display:block}} figcaption{{font-size:.78em;padding:.4em .5em;color:#aab}}
.pdf{{height:130px;display:flex;align-items:center;justify-content:center;text-align:center;background:#232838;color:#cde;font-size:.8em}}
.chip{{display:inline-block;margin:.15em;padding:.15em .5em;border-radius:4px;background:#222733;font-size:.82em}} .chip.M2{{background:#2b4a3a}} .chip.M3,.chip.M4{{background:#2f6b4a}}
ul{{padding-left:1.1em}} li{{margin:.3em 0}} a{{color:#8cf}} .cols{{display:grid;grid-template-columns:1fr 1fr;gap:1.5em}}
@media (max-width:760px){{.cols{{grid-template-columns:1fr}} td:nth-child(2){{display:none}}}}
</style></head><body><main>
<h1>Simulate the World: live</h1>
<div class=dim>Updated {datetime.now().strftime('%H:%M:%S')} &middot; refreshes every 30 s &middot; cloud GPU: {E(pod())}</div>
<div class="goal" style="margin-top:.8em"><b>Aiming for:</b> The Dive, one continuous flight from orbit into the Salt Lake Valley down to a grass blade and its cells, photoreal, at 10 ms per frame (100 FPS) on the reference PC.
<div class=dim>Strategy: every layer the Dive needs reaches M2 (runs in the engine, crude but complete), then all climb in parallel. Dive layers today: {lvl_txt}.</div></div>
<div class=stats>
<div class=stat><b>{len(by.get('claimed', []))}</b>in progress</div>
<div class=stat><b>{len(by.get('review', []))}</b>waiting for merge</div>
<div class=stat><b>{len(done_ids)}</b>done today</div>
<div class=stat><b>{len(by.get('open', []))}</b>open tasks</div>
<div class=stat><b>{len(nd)}</b>need you</div></div>
<h2>In progress</h2>{table(by.get('claimed', []), 'Nothing claimed right now.')}
<h2>Finished, waiting for the lead to merge</h2>{table(by.get('review', []), 'Nothing waiting.')}
<h2>Latest pictures</h2><div class=grid>{gal}</div>
<div class=cols><div><h2>Needs you</h2><ul>{needs_html}</ul>
<h2>Dive layers by maturity</h2><div>{lay}</div>
<div class=dim>M1 specced, M2 runs in the engine, M3 measured, M4 convincing, M5 indistinguishable.</div></div>
<div><h2>Recent changes on main</h2><ul>{com}</ul>
<h2>Done today</h2><div class=dim>{E(', '.join(sorted(done_ids))) or 'none yet'}</div></div></div>
</main></body></html>"""


class H(BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path.startswith("/gallery/"):
            p = (REPO / self.path.lstrip("/").split("?")[0]).resolve()
            if str(p).startswith(str((REPO / "gallery").resolve())) and p.is_file():
                ct = {".jpg": "image/jpeg", ".jpeg": "image/jpeg", ".png": "image/png", ".webp": "image/webp",
                      ".gif": "image/gif", ".pdf": "application/pdf", ".mp4": "video/mp4"}.get(p.suffix.lower(), "application/octet-stream")
                data = p.read_bytes()
                self.send_response(200); self.send_header("Content-Type", ct); self.send_header("Content-Length", str(len(data)))
                self.send_header("Cache-Control", "max-age=300"); self.end_headers(); self.wfile.write(data)
                return
            self.send_error(404); return
        if self.path not in ("/", "/index.html"):
            self.send_error(404); return
        body = page().encode()
        self.send_response(200); self.send_header("Content-Type", "text/html; charset=utf-8")
        self.send_header("Content-Length", str(len(body))); self.end_headers(); self.wfile.write(body)

    def log_message(self, *a):
        pass


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("--port", type=int, default=8787)
    ap.add_argument("--host", default="0.0.0.0")
    a = ap.parse_args()
    import threading
    threading.Thread(target=_pod_loop, daemon=True).start()
    ThreadingHTTPServer((a.host, a.port), H).serve_forever()
