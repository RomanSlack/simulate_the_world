---
id: data-pipeline-0002
layer: data-pipeline
title: Source catalog with datum records, license classes and build profiles
status: review
owner: claude-agent-pipe
branch: data-pipeline/0002-0005-chain
claimed_at: 2026-12-10
depends: [data-pipeline-0001]
metric: pipeline/catalog_complete
---

## Goal

`pipeline/catalog/`: one STAC item per source (JSON in git, data in `$STW_DATA/raw`) carrying the fields in [pipeline/README.md](../../pipeline/README.md) "Catalog", plus the `open` / `research` profile gate and a generated `ATTRIBUTION`.

## Context

Spec: pipeline/README.md, sections Catalog and Build profiles. Seed it with every file S4 and the 2026-12-10 studies downloaded (`$STW_DATA/raw/s4_manifest.json`, `$STW_DATA/raw/studies_manifest.json`). S4 showed GeoTIFF headers do not carry the geoid or the NAD83 realization; those come from project reports, which must be cited per item.

## Acceptance criteria

- `pipeline/catalog_complete` = 1.0: every item has url, sha256, bytes, license class (`pd`, `cc0`, `cc-by`, `nc`, `sa`, `unverified`), attribution string, collection dates, and a datum record (horizontal frame + epoch, vertical datum + geoid model, pixel-is-point/area, with the document it was read from).
- A build with profile `open` fails with a clear error if any input item is `nc`, `sa` or `unverified` (unit test with a fake FABDEM item and the UGRC 0.5 m windows, whose license is still unverified).
- `ATTRIBUTION` generated from the catalog for a build; Copernicus wording checked against the license PDF.
- No data in git. No em-dashes.
