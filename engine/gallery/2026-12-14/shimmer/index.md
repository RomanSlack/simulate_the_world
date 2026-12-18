# Millcreek and the Wasatch at 1080p

Start with the May walk. Watch the foreground between 3 and 6 seconds and the snow line near the end. Each walk follows the same 450 camera poses. Videos are local to the gallery. Git stores the stills.

## Nine-second walks

- [shimmer-film-spring0.mp4](shimmer-film-spring0.mp4) | Live apps/stw, 1080p50. Four-sample filter and May leaf color experiment. Snowy Wasatch and ERA5 clouds. L40S.
- [shimmer-film-resolve0.mp4](shimmer-film-resolve0.mp4) | Live apps/stw, 1080p50. 4K rendered into 1080p with the new four-sample filter, 1080p grass counts. Same walk as film-before0. L40S.
- [shimmer-film-before0.mp4](shimmer-film-before0.mp4) | Live apps/stw, native 1080p50. Millcreek on May 10, opaque grass control, natural terrain v4n, L40S.

## Full-resolution frames

- [shimmer-film-before0.jpg](shimmer-film-before0.jpg) | Millcreek control at 1.42 s, native 1080p. First pause before the turn.
- [shimmer-film-resolve0.jpg](shimmer-film-resolve0.jpg) | Millcreek at 1.42 s, linear four-sample resolve into a 1920x1080 window.
- [shimmer-film-spring0.jpg](shimmer-film-spring0.jpg) | May leaf experiment at 8.42 s with the four-sample filter. Spring color is provisional.

## Filter tests

- [shimmer-base0.mp4](shimmer-base0.mp4) | L40S, 1920x1080, 50 fps, 1.5 s motion study, May 10. Control, opaque native grass with temporal AA.
- [shimmer-projected2.mp4](shimmer-projected2.mp4) | L40S, 1920x1080, 50 fps, 1.5 s motion study, May 10. Projected blade edges with the original grass count.
- [shimmer-ref.mp4](shimmer-ref.mp4) | L40S, 1920x1080, 50 fps, 1.5 s motion study, May 10. Evaluation only, 16 samples per frame. Each simulation instant is held fixed.
- [shimmer-calm0.mp4](shimmer-calm0.mp4) | L40S, 1920x1080, 50 fps, 1.5 s motion study, May 10. Opaque blades, longer history, 1.6 sigma clip.
- [shimmer-light0.mp4](shimmer-light0.mp4) | L40S, 1920x1080, 50 fps, 1.5 s motion study, May 10. Opaque blades, intermediate history, 1.2 sigma clip.
- [shimmer-thin1.mp4](shimmer-thin1.mp4) | L40S, 1920x1080, 50 fps, 1.5 s motion study, May 10. Earlier thinning and coverage filter, comparison only.
- [shimmer-tuned2.mp4](shimmer-tuned2.mp4) | L40S, 1920x1080, 50 fps, 1.5 s motion study, May 10. Projected edges with increased history weight, comparison only.
- [shimmer-narrow35x2.mp4](shimmer-narrow35x2.mp4) | L40S, 1920x1080, 50 fps, 1.5 s motion study, May 10. Projected edges, 0.35 pixel filter study.
- [shimmer-narrow15x2.mp4](shimmer-narrow15x2.mp4) | L40S, 1920x1080, 50 fps, 1.5 s motion study, May 10. Projected edges, 0.15 pixel filter study.
- [shimmer-fast0.mp4](shimmer-fast0.mp4) | L40S, 1920x1080, 50 fps, 1.5 s motion study, May 10. Opaque, more current-frame weight during turns.
- [shimmer-soft0.mp4](shimmer-soft0.mp4) | L40S, 1920x1080, 50 fps, 1.5 s motion study, May 10. Opaque, relaxed history clipping and faster response.
- [shimmer-fine0.mp4](shimmer-fine0.mp4) | L40S, 1920x1080, 50 fps, 1.5 s motion study, May 10. Evaluation only, 3840x2160 with 1080p blade counts downsampled to 1080p.
- [shimmer-point0.mp4](shimmer-point0.mp4) | L40S, 1920x1080, 50 fps, 1.5 s motion study, May 10. Old point sampling from 4K in a 1080p window, comparison only.
- [shimmer-resolve0.mp4](shimmer-resolve0.mp4) | L40S, 1920x1080, 50 fps, 1.5 s motion study, May 10. Live 2x2 linear-light average from 4K in the same 1080p window.
- [shimmer-shade0.mp4](shimmer-shade0.mp4) | L40S, 1920x1080, 50 fps, 1.5 s motion study, May 10. Four-sample resolve with longer temporal history, 4K into a 1080p window.

## Window checks

- [shimmer-window-360.jpg](shimmer-window-360.jpg) | Output check from apps/stw at 360 pixels wide. Exact 2:1 presentation from double that width, L40S.
- [shimmer-window-390.jpg](shimmer-window-390.jpg) | Output check from apps/stw at 390 pixels wide. Exact 2:1 presentation from double that width, L40S.
- [shimmer-window-430.jpg](shimmer-window-430.jpg) | Output check from apps/stw at 430 pixels wide. Exact 2:1 presentation from double that width, L40S.
- [shimmer-window-768.jpg](shimmer-window-768.jpg) | Output check from apps/stw at 768 pixels wide. Exact 2:1 presentation from double that width, L40S.
- [shimmer-window-1024.jpg](shimmer-window-1024.jpg) | Output check from apps/stw at 1024 pixels wide. Exact 2:1 presentation from double that width, L40S.
- [shimmer-window-1280.jpg](shimmer-window-1280.jpg) | Output check from apps/stw at 1280 pixels wide. Exact 2:1 presentation from double that width, L40S.
