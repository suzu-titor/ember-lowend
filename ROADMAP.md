# Delivery roadmap

The [engineering specification](Ember%20Engineering/EMBER_ENGINEERING.md) defines the acceptance tests.

| Phase | Evidence and next gate |
| --- | --- |
| M1 measurement | Offline CLI and synthetic tests pass. Preserve the clean-build checks. |
| M2 SuperTuxKart | Probe and planner implemented. Verify a trusted isolated build, replay, camera, controls and a real capture. |
| M3 experiments | Manual schedule and paired analysis available. Need real baselines, automation with cancellation and conflict-safe restoration, and held-out trials. |
| M4 textures | Opaque RGB experiment only. Verify supported asset pipeline, material semantics, residency and performance. |
| M5 geometry | Exact planar grid study only. Need a supported static object, distance thresholds, gameplay checks and repeated measurements. |
| M6 visuals | Matched RGB and temporal differences tested on synthetic changes. Need a gameplay defect gallery and human review. |
| M7-M8 | Profile a cooperating renderer before optimizing a pass. Trial optional runtime changes only after measuring contention and recovery. |
| M9-M12 | Offline commercial discovery, local validated profiles, second-engine contract tests and authorized shader experiments remain planned. |
