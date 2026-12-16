# Reference Hardware

The **reference machine** is the box every performance number is measured on until the community has a hardware matrix. "100 FPS" means 100 FPS **here**, at the resolution and settings recorded in the scorecard.

Profiled 2026-12-10.

| Component | Spec | What it means for us |
|---|---|---|
| GPU | NVIDIA GeForce RTX 4070 SUPER, 12 GB GDDR6X, 220 W, PCIe 4.0 | Ada Lovelace: hardware ray tracing (3rd gen RT cores), mesh shaders, DLSS 3 frame gen / Ray Reconstruction, Shader Execution Reordering. **12 GB VRAM is the hard ceiling** for resident geometry, textures, and caches; streaming design must assume it. |
| Driver / API | NVIDIA 580.178.04, Vulkan 1.4.312 | Modern Vulkan feature set available natively. |
| Fallback GPUs | Intel RKL GT1 (Mesa), llvmpipe (CPU Vulkan) | llvmpipe lets the bench run **correctness** and image tests with no GPU (CI). Never use it for perf numbers. |
| CPU | Intel Core i7-11700, 8 cores / 16 threads, up to 4.9 GHz | Enough for streaming, data decode, and simulation jobs; keep the render thread lean. |
| RAM | 62 GB (about 20 GB actually free during normal use; swap is full) | Do not assume the whole 62 GB. Target under 16 GB of process RAM. |
| Storage | Samsung 990 EVO Plus 2 TB NVMe. `/` has **46 GB free (96% full)**. `/data` has **180 GB free** | **Earth data goes on `/data`**, never inside the repo. High-res lidar for one county can be hundreds of GB, so ingest must be tiled, cropped, and compressed. |
| Displays | 4 x 1920x1080 @ 60 Hz (X11) | The panels cannot show 100 Hz. **The 100 FPS target is a frame-time budget (10.0 ms), measured uncapped with vsync off** by the bench, not by eye. Default bench resolution: 1920x1080. |
| OS / toolchain | Ubuntu 24.04.3 LTS, X11, Rust 1.92.0 | |

## Budgets derived from this machine

- **Frame time:** 10.0 ms p99 at 1920x1080 on the reference camera paths (hard gate). Stretch: 4K with upscaling.
- **VRAM:** 10 GB working budget (leave about 2 GB for driver and desktop).
- **Disk for world data:** 150 GB on `/data` for Phase 1 (whole-planet coarse plus Salt Lake Valley fine).
- **Process RAM:** 16 GB.

## Paths

- World data cache: `/data/stw/` (raw downloads in `/data/stw/raw`, engine tiles in `/data/stw/tiles`). Override with the `STW_DATA` environment variable.
- The repo holds **code and small manifests only**: no datasets, no generated tiles, no renders except tiny golden images.
