---
id: trees-conifer-0036
layer: trees-conifer
title: vv009 black slivers on the valley floor (stand normal on sub-resolution steps)
status: review
owner: claude-agent-forest1
branch: trees-conifer/0036-stand-slivers
claimed_at: 2026-12-12
depends: []
metric: bench/mountains/holes.sh vv009 4 (renders with near-black lines)
---

## Goal

Remove the run-to-run near-black lines about 55 to 60 m from the camera at vv009 (rock1: the stand, not
terrain; 2 of 4 renders with the shipped flags, 0 of 4 with --no-forest).

## Finding

A stand debug of its inputs (terrain shade, n.up, den floor; 4 runs) showed the lines only in n.up:
the stand's 2 px depth-derivative normal is near vertical (n.up about 0.03) on a bank or cut two to four
pixels tall, which terrain lights brightly with its own normal. The stand's model at that normal came out
up to 16x dark. A first guess (one-pixel depth fins, central difference) left 2 of 4.

## Fix

Where the 2 px normal is steep (n.up under 0.5) but the normal over 4x the span is not, the stand uses
the wide one. Real steep faces stay steep at both spans.

## Result

holes.sh vv009 4: 0 of 4 (before: 2 of 4 here, 4 of 6 on earlier renders). vv009 levels within 0.02.
