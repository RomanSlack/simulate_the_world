#!/usr/bin/env python3
"""Render docs/needs-you.json to $STW_DATA/inbox/index.html (owner's to-do page).

Run every minute from cron. Stdlib only. The page refreshes itself every 30 s.
"""
import html, json, os, subprocess, time
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
INBOX = Path(os.environ.get("STW_DATA", "/data/stw")) / "inbox"
IMG = {".jpg", ".jpeg", ".png", ".heic", ".webp", ".tif", ".tiff"}


def persistence_on():
    try:
        out = subprocess.run(["nvidia-smi", "--query-gpu=persistence_mode", "--format=csv,noheader"],
                             capture_output=True, text=True, timeout=10).stdout
        return "Enabled" in out
    except Exception:
        return False


def answers():
    p = INBOX / "answers.txt"
    return p.read_text(errors="replace") if p.exists() else ""


def item_html(it, ans):
    e = html.escape
    done, extra = False, ""
    if "drop" in it:
        d = INBOX / it["drop"]
        d.mkdir(parents=True, exist_ok=True)
        files = sorted(f for f in d.iterdir() if f.is_file() and not f.name.startswith("."))
        need = it.get("need_files", 1)
        done = len(files) >= need
        thumbs = "".join(
            f'<a href="{e(it["drop"])}/{e(f.name)}"><img src="{e(it["drop"])}/{e(f.name)}" title="{e(f.name)}"></a>'
            if f.suffix.lower() in IMG else f"<span class=f>{e(f.name)}</span>" for f in files)
        extra = (f'<p class=drop>Drop folder: <a href="{e(it["drop"])}/"><code>{e(str(d))}</code></a> '
                 f'&middot; <b>{len(files)} of {need}</b> files</p><div class=thumbs>{thumbs}</div>')
    if it.get("check") == "persistence":
        done = persistence_on()
        extra = f"<p class=drop>Detected: persistence mode {'on' if done else 'off'}</p>"
    if "answer_key" in it:
        line = next((l for l in ans.splitlines() if l.lower().startswith(it["answer_key"] + ":")), "")
        done = bool(line)
        if line:
            extra = f"<p class=drop>Your answer: <b>{e(line)}</b></p>"
    state = "done" if done else "open"
    return (f'<section class={state}><h2><span class=badge>{state.upper()}</span> {e(it["title"])}</h2>'
            f'<p><b>Why:</b> {e(it["why"])}</p><p><b>Do:</b> {e(it["do"])}</p>{extra}</section>')


def main():
    data = json.loads((REPO / "docs/needs-you.json").read_text())
    ans = answers()
    items = data["items"]
    secs = [item_html(it, ans) for it in items]
    secs.sort(key=lambda s: "class=done" in s)  # open items first
    n_open = sum("class=open" in s for s in secs)
    page = f"""<!doctype html><html><head><meta charset=utf-8><meta http-equiv=refresh content=30><meta name=viewport content="width=device-width,initial-scale=1">
<title>({n_open}) Needs you: Simulate the World</title><style>
body{{font:16px/1.5 system-ui,sans-serif;max-width:860px;margin:2em auto;padding:0 1em;background:#111;color:#ddd}}
h1{{font-size:1.5em}} h2{{font-size:1.15em;margin:.2em 0}} code{{background:#222;padding:0 .3em;overflow-wrap:anywhere}} *{{box-sizing:border-box}} p{{overflow-wrap:anywhere}}
section{{border:1px solid #333;border-left:6px solid #e0a030;padding:.6em 1em;margin:1em 0;background:#181818}}
section.done{{border-left-color:#3a3;opacity:.6}} .badge{{font-size:.7em;padding:.1em .5em;background:#e0a030;color:#000}}
.done .badge{{background:#3a3}} .thumbs img{{height:110px;margin:4px;border:1px solid #444}} .f{{margin-right:1em}}
a{{color:#8cf}} .meta{{color:#888;font-size:.85em}} pre{{background:#1c1c1c;padding:.6em;white-space:pre-wrap}}
</style></head><body><h1>Needs you: {n_open} open</h1>
<p class=meta>Updated {time.strftime('%Y-%m-%d %H:%M')} &middot; refreshes every 30 s &middot;
general drop folder <a href="other/"><code>{INBOX}/other</code></a> &middot; answers go in
<a href="answers.txt"><code>{INBOX}/answers.txt</code></a> (one line per answer) or just tell Claude in chat.
Nothing in this folder goes into git.</p>
{''.join(secs)}
<h2>answers.txt</h2><pre>{html.escape(ans) or '(empty)'}</pre></body></html>"""
    tmp = INBOX / ".index.tmp"
    tmp.write_text(page)
    tmp.replace(INBOX / "index.html")


if __name__ == "__main__":
    main()
