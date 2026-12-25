# Flight check

Five short headless clips of any commit, compared with the commit before: `flight.sh COMMIT [PREVIOUS]` (desktop side, builds
and plays on the pod in `pod-of/flight`), `watch.sh LAST` (waits for the next push, then does the same). Clips at 1280x720, 100 path frames a
second, every third drawn (33 fps): `walk` home field at 1.4 m/s, `tele` slow pan of the owner telephoto, `olympus` 100 m/s along the west
face, `dive` the last 2 km of the Dive (every sixth frame, twice its speed), `drop` the same descent onto the home field, because the
Dive's own target has no grass blades. 120 warm frames before each clip.

The Dive clip has its own process. After another clip it would start on the tree map of another place (the map is built on the spot only on
the first frame), and missing conifers and an olive rock wall then look like faults of the merge. The price: this clip cannot show a map that
arrives late in a real Dive. For that, play it without a break: `CLIPS="dive1=dive-orbit-to-valley-wgs84,1900,3101,1" pod.sh NAME`
then `blocks.py DIR dive1 1900`
(e72d1570: all conifers appear in one frame at path frame 3022; cured in 9a952943).

PREVIOUS is the folder name on the pod: the first 8 characters of the commit.

`patch.py` adds the playback hook to a copy of the commit; the engine itself is not changed. `measure.py` explains its numbers in its header:
frames are registered with the known camera and depth, then compared with the mean of their neighbours (after `bench/motion/measure.py`).
Wind sway has no motion vector and counts as flicker. `strip.py` cuts one box over several frames and builds. The pods are shared: no timings.
