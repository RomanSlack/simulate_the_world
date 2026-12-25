# tools/pod: keep a rented pod busy

Used on the night of 2026-12-25 with about 300 agents on 6 to 8 pods. Run `bash setup.sh 8` on a new pod inside this folder.

| File | What it does | Measured that night |
|---|---|---|
| `gpuq.c` | Fair queue behind `tools/gpu-lock --shared` (used when `STW_GPUQ=gpuq`): oldest job first, at most 3 slots per lane, no grant while main memory (4.5 GB) or card memory (3 GB) is short. One sleeping process per waiting job, not 18 new ones per poll. | Pod 3, 23:57 to 00:11, together with `pin.py`: 86 waiting jobs, oldest 40 min, became 10, oldest 1 min |
| `pin.py` | Gives compiles and other unlocked work a limited set of processors, and moves that limit by feedback. A pod's processor limit is a time quota over 112 to 256 host processors: when compiles use it up, the renders stop too, and `nice` does not help. | Pod 3: card use 30 to 57 % became 97 to 99 % |
| `slangc-cache.py` | Stands in front of `slangc.real`. Returns the stored SPIR-V if arguments, source and all included files (from slangc's `-depfile`) are the same, in any worktree. `STW_SLANG_NOCACHE=1` skips it. | Over 85 % hits after 20 minutes; four outputs compared byte for byte |
| `buildslot` | Build slots, oldest first, with a list of lanes that need not wait. | Replaces the two scripts of leads 2 and 5; this merged version has only had a test with 4 jobs |
| `measure.py`, `show.py` | One reading of a pod from `/proc`, and one line per pod. | |

Live settings on the pod: `/tmp/stw-gpuq/slots`, `lanecap`, `minfree` (MB), `first` (lanes that go first), `/root/pin.free` (lanes without a processor limit), `/root/pin.k` (second number: smallest share of the quota for compiles), `/root/build.first`, `/root/buildslots`. Card use per minute: `/root/card.log`. Grants with waiting times: `/tmp/stw-gpuq/log`.

Not solved: a full app build takes 1 to 2 GB per lane, so about 100 lanes fill a 250 GB pod in a night. Limit the lanes per pod by disk, not only by processors.
