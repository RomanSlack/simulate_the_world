# bench/judges: realism scoring (evaluation only)

Scores renders against real photos. Research, measurements and the recommended gate composition: [docs/research/06-realism-judges.md](../../docs/research/06-realism-judges.md). The engine never reads anything here; reference photos live under `$STW_DATA` (default `/data/stw/`), never in git.

## Setup

Python in the shared venv `/data/stw/.venv` (torch 2.15 cu132, open_clip, timm, piq, lpips, pyiqa, flip-evaluator). Model weights cache under `/data/stw/.cache` (the tool sets `HF_HOME`, `TORCH_HOME`, `XDG_CACHE_HOME`). Every GPU run goes through `tools/gpu-lock --shared` (these are not frame timings).

## Score a render set (the reusable part)

```sh
tools/gpu-lock --shared /data/stw/.venv/bin/python bench/judges/judge.py score \
  --ref  /data/stw/bench/judges/calib/real \
  --test out/<run_id>/frames/ \
  --out  out/<run_id>/realism.jsonl
```

- Images are resized to 768x512. At least 8 per side; set metrics need about 30 or more to resolve a q3-to-q4-sized step (research 06, section 5).
- Output: one `stw.realism/0` JSON line with set metrics (`cmmd_clip`, `kid_dino`, `kid_siglip`, `kid_inception`, `fd_*`, `fid_inception`, `stats_z_mean`) and per-image values (`stats_z`, `knn_<backbone>`). Lower is more real for every field.
- `--nr musiq,topiq_nr,...` adds no-reference IQA. They measure technical quality (blur, noise, compression), not realism; see research 06 before using them.
- `judge.py pair --ref ref.png --test render.png` gives aligned full-reference metrics (1-SSIM, 1-MS-SSIM, LPIPS alex and vgg, DISTS, FLIP). Use only when the reference is the **same view** (offline path-traced reference, golden image, orthophoto at matched geometry). Against an unaligned photo these numbers mean nothing.
- `fd_*` and `fid_inception` with fewer images than feature dimensions (1024 to 2048) are biased and unstable: recorded for continuity, never gated.

## Rebuild the calibration set and the measurements

```sh
J=bench/judges; D=/data/stw/bench/judges/calib; PY=/data/stw/.venv/bin/python
python3 -I $J/fetch_refs.py --out $D/real_candidates --category Wasatch_Range \
  --category Little_Cottonwood_Canyon --category Big_Cottonwood_Canyon \
  --category Mount_Timpanogos --category "Mount_Nebo_(Utah)" --limit 500
# select.txt: the 62 photos used (CLIP zero-shot prefilter, then picked by eye; see manifest)
$PY -I $J/build_calib.py --root $D --select $D/select.txt --renders 32
$PY -I $J/calibrate.py features-cpu --root $D   # image statistics, FLIP: CPU only, no GPU lock
$J/run_chunked.sh features $D                    # embeddings, NR-IQA, GPU full-reference metrics
$J/run_chunked.sh game-make $D                   # gamed renders (PGD peaks at about 8 GB VRAM)
$PY -I $J/calibrate.py game-cpu --root $D
$J/run_chunked.sh game $D
$PY -I $J/calibrate.py analyze --root $D && $PY -I $J/chart.py --root $D --out gallery/...
$PY -I $J/calibrate.py pairs --root $D      # blinded 2AFC trials for a VLM or human panel
$PY -I $J/calibrate.py vlm --root $D --answers answers.jsonl
```

**GPU etiquette.** Results are saved per 64-image batch under `results/parts*/` and skipped on rerun. `run_chunked.sh` runs a GPU stage with `--max-seconds 240` under its own `tools/gpu-lock --shared` call, repeats while the stage exits 3 (more work), and pauses between chunks so queued timing runs get the GPU. Never run a long metric job inside one lock hold: the first version of this tool held the shared lock for about 60 minutes and blocked a timing run and other agents. `judge.py score` loads up to four backbones (about 3 GB VRAM); keep its sets to a few hundred images per call.

- `calib_manifest.jsonl` (committed) lists every photo used: Commons page, licence, author, original SHA-1. All are CC0, public domain, CC BY or CC BY-SA. Evaluation only; the photos are never redistributed by this repo.
- The calibration set is **public**: anything tuned against it is not evidence of realism. Gate references must be a separate held-out set whose file list is not in git (research 06, section 7).
