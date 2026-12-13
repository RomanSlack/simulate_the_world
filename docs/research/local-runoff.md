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

## Rain and lake exchange

[Impact photography and radar measurements](https://doi.org/10.1002/2015JC010975)
show a brief crown and stalk and a longer outward ring packet. Model
the ring only. The .12 m jittered lattice samples an optically important
subset of hits, not the complete drop count. The .24 m/s propagation
speed, 3 cm wavelength and .4 s lifetime are approximations. Transfer
lost detail into lake slope variance with increasing footprint. The same
event clock drives the film and lake. Rain in the air is outside this pass.

[NASA's Sentinel-2 view of the Bois Brule](https://science.nasa.gov/earth/earth-observatory/superior-sediment-92319/)
shows sediment remaining visible past the end of the channel. At the
Jordan, the river bake ends about 3.52 km inside the m06 shoreline
distance field. Mask river fragments with the actual seasonal lake
surface. Search along connected segments for entry below the local
level and use that point for optical mixing. The model interpolates
between optical endmembers, bends toward the local wind and dilutes
with distance in channel widths. It does not conserve transported
sediment or solve salinity stratification. DEM islands can create
false re-entries. Compare runoff 07, 08, 12 and 16 in the gallery.
