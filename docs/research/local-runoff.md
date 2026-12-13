# From wet ground to a channel

The [USGS runoff overview](https://www.usgs.gov/water-science-school/science/surface-runoff-and-water-cycle)
distinguishes infiltration from surface flow. Input intensity alone cannot
predict ponding. Compare infiltration above and below a common rain rate
and test a trapped depression before judging specular highlights.

The [HEC-HMS kinematic wave model](https://www.hec.usace.army.mil/confluence/hmsdocs/hmstrm/transform/kinematic-wave-transform-model)
connects excess precipitation, sheet flow and channels. For a wide sheet,
Manning speed scales as depth to the two-thirds power times the square root
of slope divided by roughness. Use the local water-surface gradient for
backwater in depressions, limit total outflow to available volume and
stop links reversing a head difference in one step. This is a shallow
surface approximation. It does not resolve spray or falling sheets.

[Jensen et al., Rendering of Wet Materials](https://graphics.cs.yale.edu/publications/rendering-wet-materials)
distinguish water in a porous substrate from an interface above it. A
drained track can remain darker after losing its bright surface reflection.
Use separate retention and mobile film fields. Keep the surface rough and
break the film up below a continuous sheet thickness. See also
[the creek optics notes](creek-surface-optics.md).

The rain rate, spring discharge, infiltration capacity and roughness in
these experiments are controlled inputs or estimates. Terrain elevations
come from the normal world data. This is not local gauge calibration.
