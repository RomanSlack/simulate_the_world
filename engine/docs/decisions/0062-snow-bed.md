# 0062. Shared local snow displacement
Status: Proposed

Snow-ice computes a near surface from storm history, grass.emergent
and grounded walker contacts. Terrain supplies a shared 512 square
RGBA16F texture terrain.snow_bed. Red is signed vertical relief in metres,
green compression, blue redistribution and alpha tuft interception.
The first two rows of the mapping transform camera-relative ECEF to UV.
The snow pass writes before terrain drawing, and reads it for optics
after depth. Fade at the window edge. Retain the existing distant
surface and particle representations. No change to budget or measured DEM.

Grass draw and snow transport also sample the texture. The alpha channel
holds twice the one-based contact slot plus a shelter value in [0,1].
Use an unfiltered lookup for that channel. Grass placement precedes the bed
pass, then the grass draw follows displaced terrain. No feedback cycle.

For temporary vegetation contact the app also supplies GrassFrame.foot,
the grounded walker in ECEF metres or None when airborne. Grass keeps
its own short path history. This allows stems to recover between prints
and on bare ground without using snow as a proxy for the walker's legs.
