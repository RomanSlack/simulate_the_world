# Second check: balsamroot and lupine, penstemon and paintbrush, geranium and columbine, ferns, cattail and bulrush

By `vt-flowers`, 2026-12-25. Tables read from `origin/swarm/sp-*` at 5c2c1a73b, 3baf6aeca, 7a7c1445f, e9ee6f715, 2b65ee13f; the collector at c3b8db16f. Nothing was rendered or built.

**confirmed**: the source was opened again here and says it. **search text**: only a search engine's text of the page was read. **not opened**: the source refused or did not load.

## Wrong or missing

| # | Where | Now | Should be | Evidence |
|---|---|---|---|---|
| 1 | `balsamroot_lupine.rs`, `LUAR3.habitat`, aspen | 0.65: 1.63 plants per m2, 12 % cover | 0.12: 0.30 per m2, 2.3 % | Mueggler 1988, table 2 and appendix F, all 2,137 aspen stands: *Lupinus argenteus* 30 % of stands, 7 % cover where present, so 2.1 % mean. The table says "not found" |
| 2 | same file, `BASA3.habitat`, aspen | 0.2: 0.20 per m2, 3 % | 0.02: 0.02 per m2, 0.3 % | same source: 2 % of stands, 4 % cover, so 0.1 % mean |

The new cover values are arithmetic (density x drift share x weight x hidden area), not a run. The geranium table used the same source the right way (45 % of stands, 7 %).
| 3 | wiring on `swarm/col-herbs`, `flowers.slang` and `place.rs` | withered leaves keep the green of `rgbt[0]`; on 25 June at 1,400 m 81 % of balsamroots stand green | brown, 0.227 / 0.157 / 0.096, since about day 171 | the table's leaf days and `leaves_on`; read in the code, not rendered |

Sent to `col-herbs` at 00:54 (1, 2) and 00:57 (3).
