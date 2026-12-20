# Evidence log

- 2026-12-20 - [Ten-run output sweep](OPTIMIZATION_RESULTS.md) on Intel UHD. All five window sizes verified. A resolution-sensitive cost is visible. Historical slow runs show both sustained slowdowns and isolated stalls. Added inclusive CPU marker summaries and an A/A screen.

- 2026-12-20 — [Black Forest](BLACK_FOREST.md) on Intel UHD Vulkan. Four A/A pairs and five complete pairs per candidate. Reduced filtering and grass thinning both failed screening. Engine traces only. PresentMon denied, no uplift verified.

- Resumed clean main at b8f0cf6. Reproduced all 42 original library tests and library Clippy with Rust 1.100.0 on Windows x64 MSVC.
- dc0050d enabled the CLI and two CI jobs. A clean index export built in release mode, imported both synthetic traces and rejected the reversed comparison. One Windows fixture comparison sampled about 4.1 MiB peak working set for Ember alone. This excludes build tools and diagnostics helpers and does not characterize large traces.
- de272cb added paired scheduling, analysis and end-to-end tests. Windows and Ubuntu CI passed both increments.
- Integrated bounded probes, dry-run planning and offline texture, planar mesh and image studies. Local Windows diagnostics found an i7-13620H, Intel UHD, RTX 4050 Laptop and about 15.63 GiB visible RAM. No reference laptop, game run, asset mounting or repeated improvement verified.
- 0e61120 passed CI on Windows and Ubuntu. Subsequent local verification passed 54 library and 12 CLI tests on Windows, including a seeded one-frame flash, incomplete sequence rejection and a synthetic HUD-region change.
