# Tree shadow depth pilot

Status Proposed, 2026-12-12

The app submits zero casters to the generic sun cascades. Its short contact
rays cannot shadow the ground from crowns several metres above it.

Under STW_TREE_SUN, trees-broadleaf exports a reversed depth map rendered
with the same tree instances, geometry and alpha tests. The app reads this
before composing lake radiance. It multiplies only direct visibility.
This is a test for missing shadow cues. It duplicates draw work. Check
GPU cost, offscreen casters, double shading and temporal stability before
considering integration into lighting-gi. No budget change requested.
