# Spike S14: sagebrush steppe and Gambel oak scrub from 10 km to one leaf

Task: [tasks/spikes/s14-shrubland-all-scales.md](../../tasks/spikes/s14-shrubland-all-scales.md). Contract: [ADR 0010](../../docs/decisions/0010-appearance-prefiltering-contract.md) (Proposed), method: [research 07](../../docs/research/07-appearance-prefiltering.md) section 9.3. Sibling spikes: S12 (conifer forest), S13 (meadow); the structure here mirrors S12 (explicit levels, stochastic simplification, an aggregate crown, a stand material, brute-force references, exclusive-lock timing).

RESULTS_PLACEHOLDER

## Plant data (sources)

Gathered for this spike; VERIFIED means the number was read in the source text, UNVERIFIED means from a summary or my estimate.

| Quantity | Value used | Source |
|---|---|---|
| Big sagebrush height | 0.6 to 1.2 m (mountain big sagebrush, about 0.9 m average; Wyoming usually under 1 m) | Tilley, Ogle, St. John, Benson 2008, NRCS Plant Guide "Big sagebrush"; FEIS ARTTRIV, ARTTRIW (VERIFIED) |
| Crown diameter | 1.1 to 1.7 x height (0.7 to 2.0 m); measured 1.06 to 1.89 m | Ñaupari 2010, PhD dissertation, Univ. Idaho, p. 61 (VERIFIED) |
| Architecture | short trunk (mountain: thick) dividing near the ground into 4 to 7 ascending stems, crown even or flat-topped; persistent leaves in dense rosette-like clusters on short shoots, 2/5 spiral | Tilley et al. 2008 appendix 1; Welch 2005, RMRS-GTR-144, pp. 17-18 (VERIFIED) |
| Leaf | wedge-shaped, three tip lobes; mountain 1 to 2.5 cm long, about 3x longer than wide | Tilley et al. 2008; FEIS ARTTRIW (VERIFIED) |
| Hair layer | T-shaped hairs, a mat about 200 um thick over the whole leaf (the silvery look) | Welch 2005 p. 17 quoting Diettert 1938 (VERIFIED) |
| Canopy cover | mountain big sagebrush 15 to 40% (target 25%); Wyoming 6 to 20% at 90% of 107 intact sites, mean 12.3% | FEIS ARTTRIV; Davies, Bates, Miller 2006, Rangeland Ecol. Manage. 59:567 (VERIFIED) |
| Crown leaf area index | 2.5 (leaf area / crown projected area) | none found (UNVERIFIED estimate; Clark and Seyfried 2001 is the paper to check) |
| Gambel oak clump | diameter 7.2 to 18 m, 1.6 to 5.5 stems/m2 (mean 3.0), clumps 28 to 107 m apart, 9 of 10 clumps one genet | Chalmers, Mock, Kohl, Madsen, Nadkarni 2015, Forest Science 61 (VERIFIED) |
| Oak stem height | mean 2.3 to 4.0 m in stands; dense patches 0.9 to 6.1 m | Clary and Tiedemann 1986 and Harper et al. 1985, via FEIS QUEGAM (VERIFIED, secondary) |
| Oak leaf | about 13 cm (7 to 13), 3 to 4 deep rounded lobes per side, glossy above, paler below | USU Extension, Range Plants of Utah (VERIFIED) |
| Oak autumn | yellow to reddish brown; leaf fall in N Utah 2013: 97% left Sep 18, 57% Oct 18, 1% Oct 29 | USU Extension; Chalmers et al. 2015 table 2 (VERIFIED) |
| Oak stand LAI | 3.5 | none found (UNVERIFIED estimate) |
| Dome-shaped clone profile | not used | no source found |

## Optics (linear Rec.709, R G B)

| Element | Reflectance | Transmittance | Source |
|---|---|---|---|
| Sagebrush leaf | 0.243, 0.241, 0.173 | 0.06, 0.07, 0.03 | splib07a Sagebrush_IH91-1B band means (Kokaly et al. 2017, USGS DS 1035, VERIFIED); transmittance UNVERIFIED estimate |
| Gambel oak leaf, summer | 0.106, 0.158, 0.098 | 0.07, 0.12, 0.04 | splib07a Oak-Leaf-1 band means (VERIFIED); transmittance UNVERIFIED |
| Gambel oak leaf, autumn | 0.30, 0.17, 0.06 | 0.20, 0.10, 0.02 | UNVERIFIED estimate of "yellow to reddish brown" |
| Wood | 0.20, 0.17, 0.14 | | UNVERIFIED |
| Ground under sagebrush (soil, crust) | 0.24, 0.20, 0.16 | | UNVERIFIED |
| Ground under oak (litter) | 0.13, 0.10, 0.07 | | UNVERIFIED |

The sagebrush leaf is about twice as bright as the oak leaf in 400 to 700 nm and has red equal to green (the grey look); the oak leaf has green about 1.5x red. Ehleringer and Björkman 1978 (Encelia farinosa, UNVERIFIED) saw 400 to 700 nm absorptance fall from 81% to 29% as hairiness rose: pubescence is the dominant optical trait of sagebrush. It is modelled here only through the measured leaf reflectance (bi-Lambertian leaves); the hair layer's own angular scattering (sheen, extra backscatter) is not modelled (see Limits).
