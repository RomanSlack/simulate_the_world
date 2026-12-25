# tools/pod: keep a rented pod busy

Used on the night of 2026-12-25 with about 300 agents on 6 to 8 pods. Run `bash setup.sh 8` on a new pod inside this folder.

| File | What it does | Measured that night |
|---|---|---|
| `gpuq.c` | Fair queue behind `tools/gpu-lock --shared` (used when `STW_GPUQ=gpuq`): oldest job first, at most 3 slots per lane, no grant while main memory (4.5 GB) or card memory (3 GB) is short. One sleeping process per waiting job, not 18 new ones per poll. | Pod 3, 23:57 to 00:11, together with `pin.py`: 86 waiting jobs, oldest 40 min, became 10, oldest 1 min |
| `pin.py` | Gives compiles and other unlocked work a limited set of processors, and moves that limit by feedback. A pod's processor limit is a time quota over 112 to 256 host processors: when compiles use it up, the renders stop too, and `nice` does not help. | Pod 3: card use 30 to 57 % became 97 to 99 % |
| `slangc-cache.py` | Stands in front of `slangc.real`. Returns the stored SPIR-V if arguments, source and all included files (from slangc's `-depfile`) are the same, in any worktree. `STW_SLANG_NOCACHE=1` skips it. | Over 85 % hits after 20 minutes; four outputs compared byte for byte |
| `buildslot` | Build slots, oldest first, with a list of lanes that need not wait. | Replaces the two scripts of leads 2 and 5; this merged version has only had a test with 4 jobs |
| `cargo-gate` | Stands in place of the `cargo` link. Short disk: no new build folder, then only merge work. From a fixed time (written in the file as epoch, change it) only lanes in `/root/merge.only` build. Kept exactly as it ran on pods 2 to 8. | Tested on all seven with one refused and one admitted lane |
| `measure.py`, `show.py` | One reading of a pod from `/proc`, and one line per pod. | |

Live settings on the pod: `/tmp/stw-gpuq/slots`, `lanecap`, `minfree` (MB), `first` (lanes that go first), `/root/pin.free` (lanes without a processor limit), `/root/pin.k` (second number: smallest share of the quota for compiles), `/root/build.first`, `/root/buildslots`. Card use per minute: `/root/card.log`. Grants with waiting times: `/tmp/stw-gpuq/log`.

Not solved: a full app build takes 1 to 2 GB per lane, so about 100 lanes fill a 250 GB pod in a night. Limit the lanes per pod by disk, not only by processors.

## Learned later that night

- **Never move build folders to `/dev/shm`.** It is mounted `noexec`: build scripts and programs do not start, and lane scripts that ignored the failed build rendered with an old program. I moved 29 folders on pod 3 and those of 7 lanes on pod 1 (00:45 to 01:06) before it was noticed; how many pictures came from an old program was not counted.
- **`/dev/shm` is lost at a restart.** Pod 6 was restarted by mistake at 01:18 (a lane killed process 1). Its terrain pages were in `/dev/shm`, so no render worked there afterwards. Keep one copy on disk, and never kill a parent process without reading its command line.
- **Share the shader cache between pods from the start.** On pod 6 nine compiles of `march.slang` crawled for up to 39 minutes while the result lay on three other pods. The cache is content addressed: copy new files only, `.spv` before `.json`.
- **Limit compiles, but let the long ones end.** With the limiter at its smallest share many shader compiles got about 2 s of processor time a minute each. Fewer builds at once is better than a smaller share for all.
- **A priority list with 130 names is no order.** Keep it to about 20, or it is the normal queue again.
- **`first` with `lanecap` 0** reserves the card for the lanes in `first` (2 slots each). Every other lane then waits: 24 renders waited up to 18 minutes on pod 4. Send them to another pod at the same moment.
- **rsync `--copy-links`** on a page set also copies the 8 GB of terrain pages behind the links.
- **Log served jobs from the first minute.** There is no figure from before the queue, so its gain in jobs per hour cannot be stated.
