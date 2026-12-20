# Forge lab tool (SuperTuxKart 1.5)

`forge.rs` is a standard-library-only lab tool tested separately in CI. It reads trusted STK 1.5 track files and stages new outputs under an existing private parent. It never launches the game, mounts assets or edits settings.

Build it when no benchmark is running:

```powershell
rustc --edition 2024 -O tools/forge/forge.rs -o target/forge.exe
rustc --edition 2024 --test tools/forge/forge.rs -o target/forge-test.exe; target/forge-test.exe
```

| Command | Purpose |
|---|---|
| `forge inventory TRACK_DIR OUT.json` | Parses `track.xml`, the scene file and every referenced `.spm`. Reports LOD groups, placements, triangles, textures and ranked far-level candidates. |
| `forge simplify SOURCE.spm NEW_DIR [--grid N]` | Makes a vertex-clustered copy of one static (SPMN) mesh plus `forge-manifest.json`. Refuses skinned meshes, existing output directories and any result whose bounding box, material table or group layout changed. |
| `forge thin SOURCE.spm NEW_DIR [--keep-every N]` | Foliage variant. Keeps every Nth connected card plus every card touching the mesh box, with the same refusals and manifest. |
| `forge lod LAST.spm LEVELS [SX SY SZ [MULT]]` | Models `LODNode::autoComputeLevel`/`getLevel` for geometry levels 0-5. Prints hide distance, level bounds and levels that can never be drawn. |
| `forge diff ORIGINAL_DIR DEV_DIR` | Lists missing, changed and added files (size + FNV-1a). Confirms that a development copy differs only by the intended file. |

## Why the far LOD level

The tag-1.5 source shows the following:

- `LODNode::autoComputeLevel` overwrites `lod_distance`. Thresholds come from the bounding box of the **last** level and the player's geometry level. Keeping the box identical means the switch distances stay the same.
- SP rendering already instances repeated mesh buffers. Merging placements therefore saves few draw calls, and one large merged mesh would defeat per-node culling. Batching is not the first experiment.
- Adding or removing a LOD level changes every threshold in the group. Converting a plain object into a LOD group adds distance culling. Both are visible changes, not a single controlled one.

A controlled change replaces exactly one `.spm` in a development copy with a same-name, same-box, same-material copy. Confirm exactly one difference with `forge diff`. The [Black Forest trial](../../docs/BLACK_FOREST.md) thinned `grass_and_flowers_1.spm` with `--keep-every 3` from 23,056 to 7,696 triangles. This affects every distance in that copy. The candidate failed screening.

## Black Forest 1.5 findings (verified release zip, read-only)

- The scene has 192 placements, 88 LOD groups and 158 `.spm` files. The main track mesh is 48,581 triangles. The roughly 3,600 objects mentioned in the plan do not appear as separate placements in 1.5.
- 83 groups are `_single_lod_*` with a single level. Only 5 groups have several levels, and their far levels have 8 to 294 triangles. The cost of those levels remains unknown.
- The heaviest props are alpha-tested foliage cards: `grass_and_flowers_1.spm` has 23,056 triangles and `bush_brown_leaf_a.spm` has 19,224. Vertex clustering is wrong for cards, so use `thin`.
- The `geometry-level="1|2"` scene attributes are not read anywhere in the 1.5 source.
- The lowest preset uses geometry level 0. At that level, `m_min_switch_distance` already makes level 0 of every 2-level group unreachable. The stock game draws only the low model.

## Existing Ember processors

`tools/texture.ps1 -Source FILE -Out NEW_DIR -OpaqueSrgbScenery` uses Windows PowerShell and System.Drawing to bridge reviewed PNG/JPEG albedos to `ember texture`. It checks opacity and dimensions, writes P6, invokes the linear-light filter and encodes the half-size level. JPEG re-encoding adds loss. Check material semantics first. Exclude normals, masks, signs, gameplay cues and unknown color spaces. No automatic mounting. The existing `ember geometry` contract requires planar integer grids. Textured SPM cards require their own topology-aware operation.

## Limits

- Vertex clustering is crude. Normals are copied, not recomputed. Silhouettes, alpha-cutout foliage and UV seams can degrade. Use it only for far levels and inspect the result.
- The inventory counts static asset facts. It does not report visible triangles, draw calls or GPU time.
- Fewer triangles are not a performance result. Use the measurement protocol in `Ember Engineering/EMBER_ENGINEERING.md` §6.
- Library objects, `.b3d` files and skinned meshes are listed as skipped.
- `diff` reads every file into memory once. Point it at a track directory, not at a whole installation.
