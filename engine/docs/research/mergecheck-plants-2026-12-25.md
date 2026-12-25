# Merge check, plant layers (2026-12-25)

Question: did a merge lose or change approved text without anyone seeing it? All worktrees share one git rerere cache, so an old conflict resolution can be replayed silently.
Scope: `trees-conifer` (with `stand`), `trees-broadleaf`, `shrubs`, `grass`, `flowers`, `wind`, `plant-motion`, `ground-litter`, and the plant hunks of `apps/stw`. Lane: mergecheck-plants.

## Result

- **Landed merges: no lost plant text found.** 180 merges, `13189f18..6d547165`.
- **Waiting foliage train F9: one loss.** Three files of audit-continuity (67a85173) are gone in `d9c05282a`, `872f65832` and `02f81ca40`:

| File | Lines | Deleted in |
|---|---|---|
| `engine/layers/trees-conifer/stand/tests/handover.rs` | 36 | 1c2bbf135 (plant-shadows, 23:05) |
| `engine/tools/handover-audit.py` | 345 | 1c2bbf135 |
| `engine/layers/shrubs/tests/handover.rs` | 56 | 3b49e1038 (plant-shadows' merge, 23:25) |

They were deleted together with the broadleaf fade that audit-continuity itself had withdrawn (117557660). The withdrawal kept the tests and the tool. No conflict showed in the train (012992436, 8d0c06348), and merging the swarm branch again does not bring the files back. Repair, as a commit in the train:

    git checkout 6d5471657 -- engine/layers/trees-conifer/stand/tests/handover.rs engine/layers/shrubs/tests/handover.rs engine/tools/handover-audit.py

The same files are missing in plant-shadows, plant-shadows-b2, mh-2-plant-shadows, mh-2-autumn and water-snow. bundle-green-2, bundle-plants and reviewer-5-bundles have them.
Rerere is not shown to be the cause: 1c2bbf135 is an ordinary commit.

## Method and limits

1. `git show --remerge-diff M -- engine/layers engine/apps` (without `*.md`, `*.jsonl`) redoes each merge without rerere and shows every place where the result differs from the automatic merge. All resolutions in plant files were read, both sides against the result.
2. Suspicions were checked against the tip, and against the lane's later commits.
3. For the waiting train: files and tests deleted since its merge base with the swarm branch.

Not covered: automatic merges whose two sides fit textually but not in meaning (the method does not show them, a build or picture does); logs, READMEs and `experiments.jsonl`; numbers inside binary or data files. Nothing was rendered.
The two restored tests were not compiled on the train: `cargo check` got no build slot on pod 6 in 590 s (load 143). By reading, every function and constant they call has the same signature in 6d5471657 and d9c05282a, and `serde_json` is still a dependency of both crates.

## Landed merges with a resolution in plant files or `apps/stw`, all read, all right

3985988ec, 96d31b456, 5f884f68c, a8bf91e42, fad7381ae, 344eba75c, daffa0e73, 324209388, 5f851b3d3, 2dbabc2ea, f73db6f62, 9ca842156, 2903aef67, 0b4e29da5, 2ba10f0b6, 1e231f45d, b5bbe9ec2, dc0e1a046, 9a4456e6d, 994586d01, d7e6f1e69, f6018722e, 7d75f153a, 1addb8e49, f1e2a774b, 507a80213, 6f2dc71b1, a41baa1f0, 7a72892b6, 744959438, 04265f2cc, 6911cd3a4, 8d2910044, f468bd66c, e12df9dc8, 9751e8500, 4eb152f4d, d4c9e2bdd, 128271af8, 0db7b56ad, 20e468fda, b6204f680, 82aa0cabe, ff8079840, 2c7cf75e2, ac3a8cfa5, b7fb3b74d, 4c6b78515, c1c1d2f2f, 4707726c2, 9629f4a33, 423741e54.

These looked wrong and are not:

| Merge or text | Why it is right |
|---|---|
| 9ca842156 takes needle blue 0.12 | set back to 0.27 by name in d546af57a |
| f468bd66c takes foliage light out of `leaves.slang` | said in its title |
| e08097b99 takes flowers 43c07f4f out | deliberate (black patch in olympus-air) |
| the stand fades in at 2,800 to 3,000 m, not 2,350 to 2,550 | audit-continuity withdrew it, 117557660 |
| `apps/stw/src/wind.rs` is gone | moved into `layers/wind` |

## Landed merges without a resolution in plant files

Resolution only in other layers (ground and sky lanes): cfa464f06, 197681061, 629f50719, 21583bcd9, e85a33b60, 47dee3b95, 8cf52c20d, 86e0e7a49, 0dfa6322e, 7e8cab67a. I also read e85a33b60 and 86e0e7a49.

Automatic, nothing decided by hand or by rerere (118):

6d5471657, 2cb285416, cf82d9fca, d3962da89, 8d128b10d, a818f2264, 1e2b7bcb8, d6e7bc833, a020695c5, 29041e098, 7f36c81b3, e72d15709, c99526b03, 4af3eb0bf, a73399313, 0d65903b8, 26dab8cc8, 154629368, 43c07f4fc, 40c8a450f, 3e10239ec, 769515314, a94b7f27b, ade7cad80, 4c93ef904, 01bec6732, 1d7bb8261, e043e15a9, b80473e3c, eb8afcc15, 8f21784ed, 281906ff0, cab665485, 799071d19, c9e36403a, ced9dd6b1, 96c2d4102, 752df8b75, 54e4cd239, 89bcd4cba, af40886e5, 3fda5201e, b873cc370, 8dfe2d8aa, b60463410, ff1fb50f5, be0e55f2d, 1b007720e, 928185a0a, 4ff67e093, 560fa5f7a, 77b34c007, 3fe6ad47e, 1112321f7, d47d5d685, 399e54982, 6f793f3a7, 1124e3a4b, d0b38b8b9, 1643311e3, 1fe55742c, b21da497c, 85f191e0d, 87476220c, 90b891842, 85e77a201, 51ec4f1a9, 1fb5a3fb7, 8b53a91f3, 4dcfde84e, 39a3556c5, 688e36a18, 850caa4dc, c139efea4, e25d480a6, 6352e36ee, 2e6c4f04b, d3d13ae82, 6ddbee1d8, 8fd2caac7, 8c0f604f5, 2dfc6989c, c1b0590e7, 3ead8eb09, 16adc5ec7, 043b8befd, f3890e3a9, cfd61f34b, 32ab46422, 7db02bce0, 9629eb109, ef764ceed, 7c15b00a3, 843b372bd, 55569190e, f042fdee0, 2f53abe0b, 6d6563b88, b731311ae, 76c0667e2, f7b3c05c5, 3156b6c7d, d88f33c41, aaa5ef546, 20bb48d1e, 5dcc990c8, 5b11f0ba5, b063a44dc, ce2a13bcf, 0ad3a250c, 88a9b39c8, 79f9192dc, c75eb1a0a, be8b9de5e, 4b1ec3022, eedbc5e04, 9e1fda8f9, 761017b91.

Newer on the swarm branch (terrain train T8, tip 521029e00), all automatic: 521029e00, eafc90ce8, d637e8457, c7e80a177, 50e6aa2eb, fd71b706d, 721e330ee, d15c7305b, 12d00a26a.

## Waiting merges read

- Foliage train F9: 012992436, cf8f723c7, 917b5240f (took the grass files whole; 872f65832 puts autumn's lines back, none missing), d6f63bf90, 01e352a0c, b08207203, 17c36d422, d9c05282a (keeps `resolved_sun`, `tuft_h`, `tuft_near` and the light gain on both parts). Automatic: 45501e65f, 8d0c06348, ab230091b, 3d1500766, ee16fc747, 45d095976, 62e4a6b70, b870d3c3e. Right, except the three files above.
- Inside the lanes: plant-shadows 7e14536d9, de3ad3870, fed44060f, a97b8d21c, 3b49e1038 (the loss), 0c9b04fdb, 3913a276e, 718ea963f, 373129004; autumn 5f6802ce5, 9561b13a0, 0e00dc748, 5353ac374, 31a776ac6; aspen a7aa6195f, 9d9d53ac0. a97b8d21c drops audit-continuity's `canopy_plants` from `app.slang`; the train has it again, at both uses.
- Lead 4's bundles (bundle-plants, bundle-green, bundle-green-2): a021c38b4, 874fc1082, a9af3d1bc, 2560e98e5 right. Automatic: 91fd7df1d, 3f8c16988, 0b12f7c36, 314cc718b, a55718235, be0a1a196, 339e4d261, 92a5787c8, c17c07c3b, e9d87719b, 788068eb8, 0e24b5903, eec20a080, f3015e926, aa692049e.

## Still ahead

- Bundles without gi's `tuft_h` and `tuft_near` in `grass.slang` (bundle-green-2, bundle-plants) need them in `blade_fs()` when they meet the swarm branch, as d9c05282a has them. No conflict will show this.
- F9 does not have T8 yet: barren-rock crowns (test `forms_and_reference_shares_go_together`) are on the swarm branch only, and the tree island species in `alpine.rs` are fixed on both sides in different text (one of the two, not both). Check them after that merge.
