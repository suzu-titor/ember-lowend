# Development handoff

Read [renderer analysis](RENDERER_ANALYSIS.md) and [the new sweep](OPTIMIZATION_RESULTS.md) before selecting further experiments. Window size and internal world scale are separate treatments.

Start with README.md and docs/BENCHMARKS.md. The original specification remains in Ember Engineering. The historical drafts are superseded by src/main.rs and .github/workflows/check.yml. Check git status and fetch main before editing. Use the four checks in CONTRIBUTING.md.

M1 is fixture tested. Read-only system-location discovery, SuperTuxKart help parsing, explicit trusted probes, conservative dry-run planning, manual trial scheduling and series reports are implemented. The offline labs include matched stills and temporal RGB residuals. They are deliberately narrow. See ROADMAP.md and docs/KNOWN_ISSUES.md for unmet gates.

Read [the real Intel Vulkan trial](BLACK_FOREST.md) before running anything. The portable STK 1.5 build and PresentMon 2.6.1 console were verified. ETW access was denied. Native CPU-0 data, stock and Level 1 controls, A/A and two single-variable experiments are complete. Both treatments failed screening. The experimental copy was restored. Preserve all failures locally.

Next, stabilize A/A on AC with thermal and focus observations and a monitoring-off control. Recheck ETW with authorized permissions. Measure a repeatable bottleneck before changing more scenery. Keep the same camera and resolution. Require manual driving, motion review, sustained play and a second scene for any finalist. Never generalize to HD 520 from this laptop. Keep all local inputs private. No redistribution license has been chosen.
