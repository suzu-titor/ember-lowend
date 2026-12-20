# Delivery roadmap

The [engineering specification](Ember%20Engineering/EMBER_ENGINEERING.md) defines the acceptance tests.

| Phase | Evidence and next gate |
| --- | --- |
| M1 measurement | Offline CLI and synthetic tests pass. Preserve the clean-build checks. |
| M2 SuperTuxKart | [1.5 Intel Vulkan native capture verified](docs/BLACK_FOREST.md). PresentMon requires ETW access. |
| M3 experiments | Isolated timed trials, two controls, A/A and alternating pairs exercised. Need lower variance, crash recovery tests and held-out confirmation. |
| M4 textures | Windows image bridge tested on a real wall. Need load, residency, quality and timing checks below the native ceiling. |
| M5 geometry | SPM card thinning tested on grass and rejected. Need distance-specific replacements and live collision checks. |
| M6 visuals | Matched game frames inspected. Need motion, gameplay defects and human review. |
| M7-M8 | Profile a cooperating renderer before optimizing a pass. Trial optional runtime changes only after measuring contention and recovery. |
| M9-M12 | Offline commercial discovery, local validated profiles, second-engine contract tests and authorized shader experiments remain planned. |
