# Freshwater ice on Lake Blanche

## Reference checks

- [Minnesota Sea Grant](https://seagrant.umn.edu/news-info/featured-stories/lake-river-ice-formation-classification) distinguishes transparent first ice in still water from loose frazil in turbulence. A wind-mixed basin can have more ice in the lee than in the middle. Frost at the margin should keep the moving reflection in the open centre.
- [Mendota field observations](https://doi.org/10.1002/2014JC009894) show separate zones of broken and frazil ice. One case had a 12 m band of brash followed by 18 m of frazil. These widths are examples, not calibration for the Wasatch. A model for later testing should attenuate waves by how much ice the wind crosses before a gap.
- [C. Arp, University of Alaska Fairbanks, slide 25](https://uaf-accap.org/wp-content/uploads/2022/10/ACCAP_webinar_Arp_20221011.pdf#page=25) shows angular storm-broken panes, translucent dark congelation ice and pale snow ice coexisting at Teshekpuk Lake in April 2016. Compare silhouettes and the local contrast of adjacent surfaces. This is a refrozen state.
- [Lake Blanche photograph by KUER](https://www.kuer.org/energy-environment/2016-05-30/study-snowpack-shifts-as-wasatch-warms) and [onX trail reference](https://www.onxmaps.com/hiking/n2qv93xodz95/lake-blanche-trail) show a partial surface with darker open water. Neither establishes the direction of seasonal change by itself. [Winter view toward Sundial](https://www.theoutbound.com/utah/camping/winter-backpacking-to-lake-blanche-and-sundial-peak) shows a broad quiet snow surface. Ignore human objects. Local evaluation only under `$STW_DATA/refs/blanche-winter`, with provenance in sources.txt, and `$STW_DATA/refs/lake-ice`.
- [Lei et al., 2011](https://doi.org/10.3176/earth.2011.1.05) measured seven Finnish and Estonian lakes. Bare ice reflectance was 0.1 to 0.4 with bulk attenuation 1 to 5 per metre. Winter snow reflectance was 0.74 to 0.92 with dry-snow attenuation 14 to 25 per metre. These are broadband constraints, not pixel colours. The shader uses an angle-dependent two-leg extinction estimate through ice and effective two-way extinction of 42 per metre for snow. Ice inclusions replace some lost bottom light with diffuse scatter. The air interface uses an approximate visible index of 1.31 from the [UW optical constants](https://atmos.washington.edu/ice_optical_constants/).
- [UAV snow surveys over freshwater ice](https://www.frontiersin.org/journals/remote-sensing/articles/10.3389/frsen.2021.675846/full) support patch scales of tens of metres. [Arctic drift mapping](https://doi.org/10.1029/2020WR027823) documents nearly bare swept ice. Treat the long axes and scoured gaps as hypotheses for the mountain lake.

## Scope

Compare prescribed states under fixed lighting. Stage is a morphology
control. The shader lacks air and water heat fluxes, inflow, snow loading,
wind histories and mechanical interactions. The frozen extent and plate
trajectories cannot infer actual conditions or load-bearing capacity.
Land snow in these comparisons comes from the 2013-02-01 15:00 UTC field,
sampled at 17:40 UTC. The lake raster is the June hydro-flattened
comparison surface, with synthesized depths. Never infer a measured
freeze date from the gallery filename.
