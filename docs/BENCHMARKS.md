# Reproduction and evidence

## Windows lab, STK 1.5

Read [the measurements and failures](BLACK_FOREST.md) first. Use a trusted private directory outside this repository, with several GiB free. Verify SHA-256 using `Get-FileHash` against the official release records before extraction or execution.

| Artifact | SHA-256 |
|---|---|
| [SuperTuxKart-1.5-win.zip](https://github.com/supertuxkart/stk-code/releases/tag/1.5) | `9df7e2d67e8562127a3bb633030f1bd4ee77fa9e7f0ae110897473025af8acdc` |
| [PresentMon-2.6.1-x64.exe](https://github.com/GameTechDev/PresentMon/releases/tag/v2.6.1) | `809c339627136cb618b1c702a330045614d90bed42a9a4c74f0d817d8142845a` |

Keep the extraction pristine. Duplicate its SuperTuxKart-1.5-win folder as control. Use the release build and Windows PowerShell. Example with a private parent that already exists on a local NTFS volume:

```powershell
$lab = 'C:\EmberLab'
$game = "$lab\control\stk-code\build-x86_64\bin\supertuxkart.exe"
$argsForRun = @{Game=$game; Out="$lab\low-warm"; Profile='Low'; IntelVulkan=$true; PowerSaving=$true; Memory=$true}
.\tools\benchmark.ps1 @argsForRun
.\tools\benchmark.ps1 @argsForRun -Run
```

The first call prints the plan. Only the second starts the game. Every run requires a new output directory. Verify the executable, replay and grass hashes, then check the actual renderer, saved graphics values and report. The runner requires an Intel renderer with either preference switch. IntelVulkan selects the Intel Vulkan driver for this child using `VK_LOADER_DRIVERS_SELECT=igvk64.json`. PowerSaving sets the per-executable Windows preference only when no prior value exists. It journals absence and the intended string, then restores absence only on a match. Ctrl+C or timeout can terminate the owned disposable game. After a host crash inspect gpu-before.json and the per-app Windows graphics settings. Remove only the unchanged temporary preference for that exact copy. Preserve any newer value. Never import a recovery record from someone else.

The runner creates a disposable save root, stores an exact copy of the intended XML outside it, stages by rename and retains the game's final config separately. The original player config is never opened or replaced. Exiting drops the child-only environment overrides. No in-place player config editor. Keep logs, screenshots, generated XML, plans, process counters and traces private.

Warm Stock and Low independently. Repeat stock and A/A, then warm each candidate. Use six alternating AB/BA pairs per candidate. A is Low, B is ReducedAF (2× on Intel Vulkan) or Asset. Use a fresh path and inspect failure logs on every attempt. Repeat the same flags and instrumentation for both sides. Never combine the visual or diagnostic sessions with timed samples. The optional `-PresentMon ABSOLUTE_EXE` requests a unique PID-filtered whole-process recording without elevation. Inspect diagnostics, select one swap chain and align a gameplay window before importing separately. The launch check alone cannot establish coverage.

For Asset, build [Forge](../tools/forge/README.md) outside the trial. Use a second clean copy, never the original or the control. In its `stk-code/data/tracks/black_forest` directory the only permitted difference is `grass_and_flowers_1.spm`. Generate it outside the tree with `target/forge.exe thin SOURCE.spm NEW_DIR --keep-every 3`. Record the before and intended hashes from the runner source, preserve the exact original and verify both files. Stage via a same-volume temporary file and atomic replacement in the disposable copy. Check `target/forge.exe diff CONTROL_TRACK VARIANT_TRACK` for exactly one change. Run Asset with the variant executable. Restore from backup only if the current file still has the intended hash and verify zero differences. Retain a conflict for review. No redistribution of packs or captures.

## Manual Black Forest session

1. Use a trusted isolated SuperTuxKart install and disposable settings. Record build, adapter version, driver, GPU in use, backend, power, cap, VSync, output mode, internal and output sizes. Use the [built-in benchmark](https://www.supertuxkart.net/Performance_testing) from Graphics, Performance test of the current settings. Confirm Black Forest and lock the camera. Record route, replay identity and window in anonymous labels. Never replace a replay. [Development flags](https://github.com/supertuxkart/stk-code/blob/master/src/main.cpp) require confirmation with the installed build and effective settings.
2. Warm each profile. Time a full slot including setup. Use the same gameplay boundaries, exclude menus consistently and keep stalls. Capture the player's stock configuration and native lowest preset separately. Add a resolution-matched control if needed.
3. For a trusted [PresentMon console](https://github.com/GameTechDev/PresentMon/blob/main/README-ConsoleApplication.md) that advertises these switches, an example for an already running game is below. Replace the PID and duration, start at the chosen boundary and use a new private filename. Do not elevate or stop another session. If unavailable, import an existing compatible trace. Reject partial captures and record failures.

```powershell
PresentMon.exe --process_id 1234 --v1_metrics --timed 90 --terminate_after_timed --session_name EmberTrial01 --output_file trial01.csv
```

4. Adapt the fixture JSON structure with accurate values for every field. For real data use measured evidence, unique run IDs, a random local machine_id of 8-64 ASCII letters, digits or hyphens, effective settings, collector version, PID and hexadecimal swap chain. Avoid identifiers and paths. List changed keys on the candidate only, including internal_px or output_px. Import each CSV separately using the README syntax. Keep raw inputs and failures locally.

The importer reads ProcessID, SwapChainAddress, MsBetweenPresents and optional Dropped (0 or 1). A leading zero counts as an exclusion. Dropped rows stay in the series. Presentation cadence differs from display and simulation rates. CSV limit 256 MiB, ten million rows, 64 KiB per line, 256 KiB per record. Manifest limit 64 KiB. Saved run limit 128 MiB.

## Paired trials

```sh
ember schedule --pairs 5 --seconds 90 --budget-min 60
ember series runs/trial --pairs 5 --json
```

Use the printed filenames in order. A/A repeats native low. In A/B change one verified option from native low, reversing order every other pair. Manually stop at the deadline, restore disposable settings and keep completed imports. Resume only under matched conditions. A missing file blocks analysis. Compare stock separately. The schedule estimates time and cannot enforce a deadline on a game.

Read per-pair changes, wins, median and range. The screening threshold is the larger of 5% and twice median absolute A/A variation for each metric. Require at least five pairs, 80% wins, 1000 intervals per run, acceptable P99 and long frames, functional checks and human visual review. Retest in a second scene and after 15 minutes of sustained play. See section 6 of the specification. No automatic verdict.

## Offline studies

Run from a private scratch directory with authorized copies only. Never point outputs into an installation. Outputs are new JSON files. To undo preparation discard only the generated file. No mount or installation is performed.

- `ember texture scenery.ppm pack.json --opaque-srgb-scenery` accepts only an explicitly classified opaque sRGB color texture. Exclude UI, signs, cutouts, normal maps, characters, faces and gameplay cues. Use binary P6 with LF lines containing P6, width and height separated by a space, then 255, then packed RGB8. Power-of-two dimensions up to 2048. The output array contains metadata and levels of [width, height, bytes] starting at half size through 1x1. Filtering averages linear light. JSON size does not predict GPU memory.
- `ember geometry grid.json lod.json` accepts schema_version 1, role isolated-static-decoration, unsigned material ID in material, cells (power of two from 4 to 256) and heights (row-major integer Z for every vertex, including edges). For example use 4 cells and 25 zeros. XY spacing is one unit. UVs span the unit square with one constant face normal. Only affine heights are accepted. Never use shared borders or gameplay geometry. Output contains metadata then near, medium and far meshes. Distance selection belongs to a future renderer.
- `ember visual base.ppm test.ppm --pose corner1 --test-pose corner1` checks matching declared poses and dimensions up to 4096 per axis. The RGB bounds are zero-based and inclusive. Compare two controls first, then inspect changed areas at speed and in slow motion. A pixel difference cannot diagnose a missing cue or certify quality.
- `ember motion base test --frames 3 --pose clip1 --test-pose clip1` reads matched P6 sequences from two directories, numbered 0000.ppm onward. Use 2-120 frames with identical timestamps and camera paths. For every transition it reports the mean and peak absolute change in candidate-minus-baseline RGB errors. A constant offset cancels. Misalignment can mimic flicker. Check static differences separately and review the footage.
