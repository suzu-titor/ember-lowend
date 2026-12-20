# Ember | Engineering plan for low-end gaming

**Design brief 0.1 · Windows x64 first · Research and implementation plan**

Ember helps people get more playable games out of the PC they already own. A used school laptop with integrated graphics, 4–8 GB of RAM and a replacement SSD is a primary design case. The first question is whether we can make an existing game smoother than its own lowest preset while keeping it readable and enjoyable.

**Evidence status** — No Ember benchmarks exist yet. This document separates upstream capabilities, proposed experiments and acceptance criteria. There is no measured FPS uplift, verified compatibility list or promise that a particular game will launch.

| Decision | Starting point |
|---|---|
| First machine | ThinkPad T460 with Intel HD 520 as the reference configuration. Confirm the actual CPU, GPU and memory installation on the test machine. |
| First game | SuperTuxKart, using its repeatable Black Forest replay and a fixed camera |
| First deliverable | A small Rust command-line tool that validates frame timings, compares runs and generates a bounded experiment plan |
| First performance proof | A held-out improvement over the game's lowest native graphics preset on real low-end hardware, with image quality and frame pacing checked |
| First commercial candidate | GTA V Legacy in offline story mode, limited to features confirmed on that installation |
| Long-term challenge | Detroit: Become Human. Establish whether it launches and where time is spent before designing a profile. |
| Distribution | Free local operation, no account or mandatory upload. Public development with a project license decision left to the owner. |

**Reading guide** · [User experience](#1-user-experience) · [Performance diagnosis](#2-performance-diagnosis) · [Architecture](#3-architecture) · [First game](#4-first-game) · [Experiments](#5-optimization-experiments) · [Measurements](#6-measurement-protocol) · [Build contract](#7-first-build-contract) · [Roadmap](#8-delivery-roadmap) · [Community](#9-community-and-publication) · [Sources](#10-research-notes-and-sources)

## 1. User experience

A player selects an installed game, chooses a desired experience and sets a time and disk budget. Ember measures a baseline, tries a small number of reversible changes, then shows two choices side by side. The player can inspect representative frames, compare stutter counts and choose either profile. One action returns to the original configuration.

### What the user controls

- **Target** — 30 real frames per second by default, with 24, 40, 60 or a custom target available. Separate the display refresh rate, frame cap and actual rendering rate.
- **Visual priorities** — Keep text, controls, important characters, aiming cues, road signs and silhouettes readable. Let the player protect a particular effect or set a minimum resolution.
- **Allowed changes** — Choose settings only, or also permit a locally generated asset pack for games that support it. Explain disk use and likely visual differences before building.
- **Preparation budget** — Quick, standard, deep and overnight mean ceilings of 10 minutes, 1 hour, 4 hours and 8 hours. Stop early when evidence stops improving. Give the player a time estimate from a measured run, a cancel button and a resumable checkpoint.
- **Session preferences** — Keep Steam, audio, controller support, Discord and a selected browser available. By default, leave other applications alone.

| Profile | What Ember may trade away |
|---|---|
| Original | No intentional visual changes. Measure pacing, cache behavior and resource contention. |
| Balanced | Reduce expensive background effects before reducing overall resolution. |
| Low | Allow lower render scale, simpler shadows, lower distant detail and compatible texture reductions. |
| Potato | Allow aggressive asset and effect changes while protecting controls and visibility. |
| Survival | Find the highest sustainable frame rate the player will accept. Show exactly what degrades. Never sacrifice game correctness. |

If a game cannot run, report the observed reason, such as a missing graphics feature, launch error or insufficient memory. If the target is missed, show the best measured result and the remaining gap. Returning the stock profile is a valid outcome.

### Hardware test matrix

| Class | Example | What to test |
|---|---|---|
| Minimum experiment | HD 4000, 4 GB, HDD | Driver/API compatibility, paging, available disk and whether Ember itself fits |
| Reference laptop | HD 520, 8–16 GB, SSD | Pixel cost, shared memory bandwidth, heat after a prolonged run |
| Retired office PC | Older desktop i5 with integrated graphics | CPU submission overhead, memory channels, storage stalls |
| Common budget laptop | UHD 620 or Vega 8, 8 GB | Differences between memory configurations, power limits and driver versions |
| Control | Entry-level discrete GPU | Whether Ember introduces overhead on a machine that already meets the target |

The matrix defines intended test coverage. Compatibility remains unverified. Record unknown memory channel or sensor data as unknown. An SSD can reduce waiting on storage. It cannot supply missing graphics features or pay the GPU's rendering cost.

## 2. Performance diagnosis

The basic unit of work is a millisecond per frame. At 30 FPS the budget is 33.33 ms. Starting at 20 FPS means 50 ms per frame. Reaching 30 requires removing about 16.67 ms from the limiting path, a third of the original time. At 15 FPS the required cut is half. CPU, GPU and storage can overlap, so adding their reported times can overstate the saving.

**Begin with a controlled resolution sweep.** Keep the same game build, scene, camera, aspect ratio, preset, power state and capture method. Where supported, try 1280 × 720, 960 × 540 and 640 × 360 internal resolution with a fixed output. Record any forced output-size change as a separate test class. Remove caps only with supported options for this diagnosis, then repeat the chosen profile under the player's actual cap.

| Observation | Hypothesis | Next experiment |
|---|---|---|
| Frame times fall substantially with fewer pixels | Pixel shading or bandwidth matters | Test render scale, shadows, reflections and lower-resolution effects separately. |
| Frame times barely move | A cap, CPU work, geometry, submission or another fixed cost dominates | Check caps first. Test object count and draw distance. Inspect main-thread pressure if available. |
| Fast most of the time, long stalls near scene changes | I/O, compilation, memory pressure or asset creation | Compare first and repeated runs. Correlate stalls with disk reads and memory pressure before touching caches. |
| Performance falls as the laptop warms | Sustained thermal or shared power limit | Repeat under matched power conditions after warm-up. Try a sustainable cap. Never change thermal protections. |
| Fine at rest, poor when turning | Visibility changes, asset streaming or overdraw | Repeat a camera sweep and check the slow segments separately. |
| Reducing background load changes nothing | Little resource contention | Leave those applications running and spend the budget elsewhere. |

A resolution sweep is evidence for a hypothesis. A single CPU percentage, GPU utilization reading or benchmark does not establish causation. In particular, do not report a launcher process's graphics memory budget as the game's usage. DXGI's query describes the calling process [8].

## 3. Architecture

Implement the first version as modules in one Rust binary. Split out a worker only when a measured production need justifies it. The heavy work happens before launch. If a profile only needs configuration changes, Ember should be able to exit once the game starts.

| Component | Responsibility | Output |
|---|---|---|
| Core | Identify game build and available hardware, enforce budgets, coordinate sessions | Capability record and run manifest |
| Game adapter | Discover supported controls, plan exact actions, collect evidence, undo changes | Versioned plan and restoration instructions |
| Lab | Analyze timings, schedule candidates, reject regressions and explain results | Comparison, confidence notes and best eligible profile |
| Forge | Build cheaper assets locally for supported games | Versioned, disposable asset pack and manifest |
| Render | Apply supported graphics options or integrate with a cooperating renderer | Effective graphics settings and optional renderer variants |
| Runtime | Monitor a session only when needed, restore temporary changes on exit | Compact local session summary |
| EmberDB | Eventually distribute reviewed, declarative recipes and compatible evidence | Optional local catalog, usable offline |

### Data flow

1. **Discover.** Probe a user-selected installation, game version, graphics backend, hardware and free space. Refuse to guess missing capabilities. Do not scan unrelated user directories.
2. **Plan.** Expand a recipe into allowed typed operations. Show a dry run with expected files, time, memory, launch arguments and reversal steps.
3. **Prepare.** Stage outputs outside the game directory. Check source version, free space, format support and user limits. Reuse a valid previous build.
4. **Measure.** Collect a stock run and a lowest-preset run before trying candidates. Keep every raw result locally, including failures.
5. **Choose.** Eliminate invalid or visually broken candidates. Compare survivors on real frame times and fidelity. Retest the best ones on an unseen sequence.
6. **Play and restore.** Apply only the selected profile. On exit, crash or cancellation, reconcile the journal. Report conflicts without overwriting a player's newer edits.

### Adapter contract

Keep separate capability flags for discovery, settings readback, isolated launch, repeatable benchmark, timing import, asset overlay, renderer integration and rollback. Each has a source of evidence, version and state of `verified`, `unsupported` or `unknown`. Unknown allows an explanation or manual import only.

| Access available | Realistic scope | Boundary |
|---|---|---|
| Documented options | Per-game settings, supported launch flags, benchmark import | Settings alone do not unlock a different rendering engine. |
| Supported mod or content pipeline | Alternate textures, distance models, static scenery variants | Asset formats and mounting rules are game-specific. |
| Renderer source or developer integration | Separate UI and world resolution, custom passes, lighting, shader variants | Validate every backend and game version separately. |
| Observation only | Hardware checks, timing analysis and advice | Offer a useful report even when Ember cannot change anything. |

Do not infer an adapter's compatibility from an engine name. A packaged Unreal or Unity game may expose a different set of controls from another game on the same engine. The architecture has no dependency on process injection, protected file manipulation, kernel drivers, DRM changes or anti-cheat workarounds.

### Local state and recovery

Use small, versioned JSON records and ordinary files first. Consider SQLite only when catalog queries justify it. Index builds by game build, adapter version, recipe version, relevant file hashes, graphics backend, hardware class and driver. A mismatched profile needs revalidation.

Treat plans and results as different things. A successful launch does not establish that the game accepted a flag. Save effective settings or mark the change unverified. Prefer temporary launch arguments and disposable test profiles. Before any supported persistent write, save an exact backup, record the previous and intended states, write atomically and verify. Restore only if the current state is still Ember's state. Preserve a user's subsequent edits and offer a recovery path.

## 4. First game

**SuperTuxKart makes a practical laboratory.** Its documentation lists Intel HD Graphics 4000 among the minimum GPUs. The built-in benchmark replays a fixed race, and the developers specifically note that the camera affects results [1–3]. The Black Forest track has roughly 3,600 objects. Its optimization guide describes a tradeoff between the overhead of separate objects and loss of visibility culling from over-merging [4].

### Test A · Establish a repeatable launch

- Record the executable version and the output of its own help command. Development source documents `--benchmark`, `--screensize`, `--shadows` and switches such as `--disable-ssao` [5]. Treat them as candidates until the installed build confirms them. In particular, do not assume the release accepts `--benchmark-file`.
- If automated runs are supported and safely isolated, use the bundled benchmark. Otherwise guide the player through Graphics → Performance test of the current settings and import a trace. Record which route was used. Never replace the bundled replay in the installed game.
- Verify camera, replay, graphics backend, resolution and settings before accepting a run. A headless run may check parsing and integration. It cannot certify GPU performance.

### Test B · Establish the two baselines

A is the player's baseline and B is the lowest native preset at the same output and internal resolution. Document each effective option. Run one warm-up and repeated measured trials. If the lowest preset forces another resolution, record the difference and add a resolution-matched control where possible. Separate the question “did we beat stock Low?” from “did lowering resolution help?”

### Test C · Beat the native floor

Choose one heavy section using the replay. Inspect what the game already simplifies. In an isolated development copy, generate a cheaper distance model for one repeated, static decorative object using the supported level-of-detail workflow [6]. Keep nearby detail, material identity, collision and gameplay logic unchanged. First benchmark that single change against B. Then try a separately measured grouping or texture change. Compare the combination only after recording each individual effect.

Check another part of the track and a second track or replay. Compare near and far screenshots and watch transitions in motion. If GPU time, total frame times or stutter do not improve beyond noise, document a negative result. Fewer triangles alone do not pass this experiment.

### Test D · Check portability

Try a different Intel integrated GPU or an AMD APU before labeling a recipe portable. A promising result on a development GPU is enough to motivate testing. It provides no numerical estimate for the T460.

## 5. Optimization experiments

Each experiment needs a hypothesis, an allowed control, a baseline, an estimated cost, a failure check and a way back. The suggested order reflects engineering effort and how easy it is to verify a gain.

### 5.1 Settings and reconstruction

Start with the game's own render scale and effect controls. At 1366 × 768 output, 960 × 540 internal rendering has about 51% fewer pixels and 640 × 360 has about 78% fewer. Geometry, CPU work, upscaling and full-resolution effects still cost time. Measure the complete result.

- Compare native scaling against a lightweight spatial upscaler on hardware that supports it. Count the upscaler's own GPU cost. Prefer the simpler path when it is faster or cleaner.
- If the engine exposes separate passes, scale the world first and compose the interface at output resolution. An external scaler that only receives the finished frame will also scale the text.
- Test reduced-resolution reflections, fog and ambient occlusion one pass at a time. Inspect motion, hair, foliage, thin wires and UI. Temporal reconstruction requires suitable engine data and integration.
- For dynamic scaling, react to sustained frame-budget misses, change in small steps and use a cooldown to avoid oscillation. Defer it until a static profile is proven.
- Never count generated frames as extra simulation or real rendered frames. Frame generation is outside the initial scope.

### 5.2 Textures and memory

Start with scenery that rarely occupies many pixels. Use an asset manifest defining source, role, maximum dimensions, color space, alpha treatment, format, mipmap policy and rollback key. Skip unknown formats and protected content. Prefer engine-provided importers. Evaluate DirectXTex where the game's supported formats fit [9].

A 4096² RGBA8 base image occupies 64 MiB. A 1024² image occupies 4 MiB before mipmaps and compression. This arithmetic says nothing about actual game memory savings until the original format, streaming system and residency are measured. Verify that the game loads the replacement and is not holding both copies.

Protect text, faces, signs, cutout masks and interactive cues. Filter normal maps correctly, preserve intended sRGB versus linear data, regenerate mipmaps and check foliage alpha coverage. Measure peak working set, memory pressure, loading time and camera-turn stalls. Repacking already compressed archives may simply add CPU work.

### 5.3 Geometry and object submission

Use a compatible content pipeline and test meshoptimizer's attribute-aware simplification [7]. Prefer screen-space error thresholds over fixed triangle percentages. Preserve material boundaries, silhouettes, UV seams, normals and essential small features. Start with static scenery. Keep animated meshes, collision, hit detection, navigation, triggers and camera boundaries untouched.

Where supported, export near, medium and far variants. A distant billboard may work for some scenery. Inspect changes in both directions and at different camera speeds. Test batching static objects by material **and spatial region**. One giant mesh can defeat culling. Record visible triangles, draw calls and frame time if available. Reject slower or visibly broken variants.

### 5.4 Lighting, effects and shaders

| Candidate | Requires | Failure to look for |
|---|---|---|
| Lower shadow resolution, distance or update frequency | Exposed settings or renderer integration | Flicker, detached shadows, disappearing cues |
| Pre-bake lighting on static geometry | Source assets, lightmap support and a valid static-light scenario | Wrong time of day, destructible scenery, moving lights |
| Replace selected real-time reflections with probes | Material and renderer control | Incorrect reflections on moving surfaces |
| Simplify fog, particles, water or distant animation | Effect-specific integration | Invisible hazards, changed silhouettes or timing |
| Less costly material variants | Shader source or a supported compiler pipeline | Precision artifacts, lost transparency, invalid bindings |

Use SPIR-V Tools to validate and study eligible shader variants [10]. Test fewer texture samples, elimination of unused features and validated precision changes only where profiling identifies an expensive shader. Compare the compiled result on the target GPU. A shorter intermediate program may be slower on actual hardware.

Vulkan pipeline caches can be reused by a cooperating application under compatibility rules [11]. Pipeline stutters and the cost of drawing every frame are distinct. Respect device, driver and cache identifiers. Never overwrite a game's caches, download arbitrary driver binaries or promise universal offline shader compilation. Quantic Dream describes the deep renderer changes involved in optimizing its Vulkan pipeline handling [12].

### 5.5 Asset loading

Windows already caches ordinary file reads [13]. Look for a repeatable storage stall before building a predictor. Where supported, collect local, game-scoped observations of relative file IDs, byte ranges and timing. Learn which read sequences are likely to follow earlier ones. Begin with transition counts. Evaluate predictions on a different session and branch of gameplay.

Only with user opt-in and a verified access path, try bounded, low-priority read-ahead. Begin with the feature off on memory-constrained systems. Stop on low available memory, heavy competing I/O, a low hit rate or increased paging. Measure useful bytes, wasted bytes, memory displaced, load latency and stalls. A file read does not install an asset in GPU memory. The engine may still need decompression, parsing, uploads and synchronization.

### 5.6 Lightweight gaming sessions

Observe first. If measurements identify contention, offer reversible, approved changes to ordinary user applications. Preserve the game launcher, selected applications, networking, accessibility, audio, input, updates, security tools, cooling utilities and essential services. Respect unsaved work. Never force-kill processes or promise that relaunching an application restores its unsaved state.

Investigate ordinary Windows scheduling policies and EcoQoS for eligible optional tasks [14]. Do not use real-time priority, RAM purges, pagefile disabling, registry tweak collections, timer hacks, overclocking or thermal overrides. An optional fullscreen launcher or clean user session can come later. It must remain easy to exit.

**Proposed resident-runtime limits** — Under 25 MiB working set and 0.5% average total machine CPU during a steady ten-minute session, measured separately from the game, graphics effects and offline preparation. Measure external helper processes too. Publish their combined footprint alongside the core. Compare monitoring on and off. If monitoring distorts the result, use shorter samples or exit after launch. These are design targets.

## 6. Measurement protocol

### Capture one consistent signal

Prefer a validated game-native trace for engine timings, or a versioned PresentMon CSV for external measurement [15]. Keep these series separate. Present intervals, display intervals and internal frame times measure different events. Never infer raw intervals from a summary FPS value. Some Vulkan and OpenGL applications expose limited timing instrumentation [15].

For the initial importer, support an explicit `MsBetweenPresents` column for application presentation cadence. Identify a single PID and swap chain for each run. If multiple candidates exist, require selection. Record actual metric, collector version, exclusions, dropped-frame information when available and any limitations. A displayed-frame analysis should use its own trace rules and label. If the collector requires unavailable permissions, use a local import or manual workflow. Do not silently elevate.

### Keep runs comparable

1. Lock game build, replay, camera, graphics backend, power source, output mode, capture schema and measurement window. Record driver and effective settings. Permit only declared treatment differences.
2. Separate cold-start, warm gameplay, loading and sustained tests. Do not purge OS caches to manufacture a cold run. Record how the state was reached. Trim menus and startup by a defined rule applied equally to both sides. Retain stalls inside the gameplay window.
3. Use a warm-up for each profile. For screening, use short paired runs. For a performance claim, use at least five matched pairs, alternate or randomize A/B order, and record every usable run. Control temperature and battery state. Do not run background builds during tests.
4. Use A/A repeats to estimate noise before attributing a change. Compare run-level pairs rather than treating every frame as an independent trial. Show per-pair values, median change and range. Retain timeouts, crashes and failed candidates in the trial log.
5. Recheck finalists in a second scene and after at least 15 minutes of sustained play on the target laptop. A settings search can overfit a single replay.

### Metric definitions

For strictly positive finite frame intervals `t` in milliseconds, measured over one declared window of `N` intervals, sort a copy ascending for percentile calculations. Keep the original order for stutter analysis.

| Metric | Definition |
|---|---|
| Average FPS | `1000 × N / sum(t)`. Do not average instantaneous FPS. |
| P50, P95, P99 frame time | Nearest rank, one-based index `ceil(p × N)` for p = 0.50, 0.95, 0.99. Lower is better. |
| 1% low FPS | `1000 / mean(slowest ceil(0.01 × N) intervals)`. Label the convention. It differs from reciprocal P99. |
| Budget misses | Fraction of intervals strictly above `1000 / targetHz`. Include counts and excess time. |
| Long frames | Report counts above 50 ms and above 100 ms separately. Also show rates per minute for unequal durations. |
| Time over budget | `sum(max(0, t − budget)) / sum(t)`. This captures the severity of stalls. |
| FPS change | `100 × (candidate / baseline − 1)`. For time reduction use `100 × (1 − candidate / baseline)`. |

Reject invalid intervals with row diagnostics rather than coercing them to zero. Explicitly document a missing first interval if the collector has no predecessor. Flag short traces. As a project convention, require at least 1,000 valid intervals per run before using tail metrics to decide a winner. A total-only summary may still be shown as a summary.

**Synthetic test vector** — 99 intervals of 30 ms and one of 100 ms total 3,070 ms. Average FPS is 32.5733, nearest-rank P99 is 30 ms, 1% low is 10 FPS, one interval exceeds 50 ms and none exceeds 100 ms. At 30 FPS one frame misses the budget. This deliberately short fixture tests arithmetic and the warning for inadequate samples. It is not a game benchmark.

### Choosing a winner

First reject crashes, unsupported settings, broken visuals, gameplay changes and incomparable records. Prefer the highest-fidelity candidate that meets the frame target and pacing requirements. Otherwise show a tradeoff between quality and speed. Never label a miss as success.

A proposed first decision rule for a **provisional improvement** is a median paired FPS gain above the greater of 5% or twice the median absolute A/A percentage difference, a win in at least 80% of measured pairs, and no P99 frame-time regression above the greater of 5% or twice the corresponding A/A noise. Require a visual pass and inspect long frames. If data are missing, the result is inconclusive. This engineering screen does not provide a statistical guarantee. A pacing improvement with unchanged FPS deserves its own label and evidence.

A typical target check at 30 FPS would show the measured average, P95, miss rate, excess time and worst stalls. Keep “average at least 30” distinct from “sustained 30”. Do not call a run locked to 30 on average alone.

### Visual and functional checks

Capture matched camera poses or replay timestamps at the same output dimensions. Inspect faces, HUD, subtitles, fine edges, road markings and gameplay cues. Compare slow motion and full-speed footage for popping, flicker and ghosting. Exclude mismatched camera positions from automated comparison, disclose masking and preserve critical UI regions. Compare baseline-to-baseline variation first. SSIM or optionally LPIPS can rank suspicious frames offline. Neither certifies playability. A human review is required for a visual-quality claim.

Test collisions, controls, checkpoints, audio, saves, scene transitions, loading, graceful exit, cancellation and crash recovery. Keep a player's actual saves out of test data.

## 7. First build contract

**Scope for v0.1** — One useful, testable Rust CLI. A player with an existing capture can get a trustworthy comparison. A player with a supported SuperTuxKart installation can prepare the next experiment. The initial build does not need to transform assets, run a service or change the machine.

### Suggested layout

| Path | Ownership |
|---|---|
| `src/main.rs`, `src/lib.rs` | Command dispatch, shared types and structured errors |
| `src/doctor.rs` | Read-only system checks, supported metrics and explicit unknowns |
| `src/metrics.rs`, `src/trace.rs` | CSV parsing, selection, validation and deterministic arithmetic |
| `src/adapters/stk.rs` | Installed version and help parsing, capability checks and candidate plans |
| `src/compare.rs`, `src/report.rs` | Comparability rules and plain text / JSON output |
| `tests/` | Synthetic fixtures, integration paths and error cases |
| `docs/` | Method, engineering plan, status and reproduction steps |

Prefer stable Rust, Cargo, a small CSV parser, Serde and a narrowly scoped Windows binding when necessary. Use a single package and commit the application lockfile. Keep metrics and parsing platform-independent. Avoid bundling game files, drivers and collectors. Additional languages, FFI, SQLite, machine learning and a GUI can wait for measured needs.

### Proposed commands

These are expected interfaces for the first implementation. They are not evidence that an executable exists. The agent may refine flag names if it updates the tests and guide together.

```powershell
ember doctor --json
ember analyze stk --exe "C:\Games\SuperTuxKart\supertuxkart.exe"
ember plan stk --exe "C:\Games\SuperTuxKart\supertuxkart.exe" --target-fps 30 --budget-min 10 --dry-run
ember import --csv tests/fixtures/stock.csv --manifest tests/fixtures/stock.json --out runs/stock.json
ember import --csv tests/fixtures/candidate.csv --manifest tests/fixtures/candidate.json --out runs/candidate.json
ember compare runs/stock.json runs/candidate.json --json
```

- `doctor` reports supported machine facts, available capture paths and diagnostics. No machine names, account names, serials, absolute profile paths or complete process inventories in shareable output.
- `analyze` accepts an explicitly selected trusted executable. Probe help and version with a timeout and bounded output. Pass argument arrays directly. Never execute a path from a downloaded profile. If unavailable, accept recorded help text as a clearly marked offline input.
- `plan` lists the control and a small set of one-variable candidates. Show required verification steps, unsupported knobs and the time ceiling. No persistent writes to the game, registry or user configuration. When a full benchmark cannot fit, report insufficient budget.
- `import` reads an unambiguous, versioned CSV plus run metadata. Support one documented schema well. Return a precise diagnostic for unsupported headers. Save a run atomically, retaining provenance. Never silently replace an existing user file.
- `compare` prints both absolute values and signed differences. Identify uncontrolled changes and refuse an improvement verdict when evidence is ineligible. An individual pair supports descriptive results only. Real repeated-run verification comes after the importer.

### Example manifest for an arithmetic fixture

```json
{
  "schema_version": 1,
  "run_id": "fixture-stock",
  "evidence": "synthetic",
  "game": "stk",
  "game_build": "fixture-1",
  "adapter_version": "0.1",
  "machine_class": "test-only",
  "driver": "fixture",
  "backend": "fixture",
  "scene": "synthetic-loop",
  "camera": "fixed",
  "power": "ac",
  "output_px": [1280, 720],
  "internal_px": [1280, 720],
  "cap_fps": null,
  "vsync": false,
  "profile": "stock-low",
  "effective_settings": { "shadows": 0 },
  "treatment_keys": [],
  "capture": {
    "source": "presentmon-csv",
    "version": "fixture",
    "metric": "MsBetweenPresents",
    "pid": 42,
    "swap_chain": "0x1",
    "window": "fixture-full"
  },
  "target_fps": 30
}
```

PID and swap-chain address select frames within a capture. They can change across launches. Run IDs, timestamps and local paths may differ. Match the hardware and game context across runs using non-identifying information and a local opaque test-machine ID for actual comparisons. Record separate roles for user baseline, native low and candidate. Treat hardware unknowns as limits on claims. Require explicit declared treatment keys, show the corresponding before/after values and identify resolution-changing comparisons. Never treat a synthetic file as hardware evidence, even when its numeric results look plausible.

### Minimum test suite

1. Constant intervals, one long frame, unequal frame durations, nearest-rank boundaries at 100 and 101 samples, tied values, strict thresholds and durations with decimals.
2. Empty, malformed, missing-header, duplicated-header, NaN, infinite, zero and negative inputs. Handle quoted CSV, UTF-8 BOM, CRLF, extra columns and large traces without panics.
3. Multiple processes and swap chains, explicit selection, missing selection, an unsupported schema, inaccurate labels and a summary with no raw timings.
4. Same context with different PIDs accepted. Mismatched build, scene, camera, backend, collector, cap, power or undeclared settings change blocks a verdict. Show the deliberate resolution tradeoff clearly.
5. Missing executable, unsupported switch, timeout, nonzero exit, paths containing spaces, a dry run with no side effects and a fixture that cannot trigger any process launch.
6. End-to-end synthetic import → compare in a clean temporary directory. Re-running identical input yields stable metrics. Test failures return nonzero with actionable diagnostics.
7. Run formatting, lint and tests on Windows. Run the portable core on Linux in CI. Check a release build and measure CLI memory and elapsed time if possible. Record unexecuted tests explicitly.

**Acceptance** — A clean checkout can build, import both labeled fixtures, show the expected comparison and reject an invalid comparison. It can plan from known help text without starting a game. A real game run is a separate status. Do not block a valid measurement-tool release on access to a specific laptop, and do not promote the tool to a verified optimizer on fixture evidence.

## 8. Delivery roadmap

| Milestone | Output | Exit test |
|---|---|---|
| M1 · Measurement | CLI, manifests, CSV importer, reports, tests | Hand-calculated fixtures and invalid comparisons pass from a clean checkout. |
| M2 · Game adapter | SuperTuxKart capability probe and dry-run planner, followed by a verified capture path | Unknown builds fall back cleanly. A real run identifies its replay, settings and metric. |
| M3 · Bounded search | Isolated launches, repeatable captures, one-knob trials, checkpoint and rollback | A/A noise measured, two baselines logged, best candidate rechecked or no improvement reported. |
| M4 · Textures | Local conversion experiment on selected scenery | Correct materials and measured memory or pacing benefit. |
| M5 · Geometry | One static object family with distance variants | Beat the appropriate control without changing collision, visibility or gameplay. |
| M6 · Visual checks | Matched frames, motion review and failure gallery | Detect deliberately seeded UI, texture and transition defects. |
| M7 · Rendering | One optimized pass in a cooperating renderer | Repeated lower frame cost after reconstruction overhead and image checks. |
| M8 · Runtime | Opt-in, reversible user process and I/O experiments | Test cancellation, crash recovery and overhead. Keep the runtime optional. |
| M9 · Commercial adapter | GTA V Legacy offline story-mode discovery and import | Document the exact build, supported options and repeated results. |
| M10 · EmberDB | Local catalog, validated data-only profiles and opt-in sharing | Reject untrusted operations, incompatible versions and synthetic evidence. |
| M11 · Adapter toolkit | Stable contracts and compatibility tests | A second engine implements the contract without core-specific hacks. |
| M12 · Shader research | Offline compiler passes on authorized shaders | Valid output, matched images and a repeatable runtime win on a target GPU. |

The first coding session owns M1 and the discovery/planning portion of M2. A safe live benchmark is useful if equipment and time permit. It must not displace the working CLI. Later milestones depend on the previous evidence. Do not build a service around an unproven optimization.

### Bounded search after v0.1

Start from the native low preset. Apply one option per trial, verify it took effect and rank the benefit per unit of visual damage. Keep a small set of candidates that represent different speed/quality tradeoffs. Try promising pairs to detect interactions. Reserve enough time to retest finalists. Cache rejected candidates and repeated results. When results plateau, stop. Only consider Bayesian search after simple methods have enough real trials for comparison.

### Commercial compatibility

**GTA V Legacy.** Rockstar documents benchmark flags for scene selection, iterations and individual frame times, plus graphics controls [16]. Confirm them on the user's edition and launcher. Limit early work to offline story mode with supported options, protect saves and keep multiplayer untouched. A benchmark result does not certify every mission or game version.

**Detroit: Become Human.** Quantic Dream's published PC minimum lists GTX 780 or Radeon HD 7950 graphics with at least 3 GB video memory [17]. The PC version has graphics controls including resolution scale, reflections, shadows and volumetric lighting [18]. Begin with launch compatibility, an ordinary scene capture and a resolution sweep. On HD 520, a stable 30 FPS is unproven and unlikely. Do not promise automatic porting or infer a performance multiplier from the pixel count. If no renderer or content integration exists, keep the adapter settings-only or observation-only.

### Stop conditions

- The game needs an unavailable API or GPU feature. Report the gap and stop retries.
- The optimizer causes visual corruption, crashes, save risks or changes to gameplay. Revert and quarantine the recipe.
- A cheaper preset is equally good or a native setting already achieves the result. Recommend it and record the simpler approach.
- Measured savings disappear under warm conditions or the second scene. Narrow the claim or reject the candidate.
- A proposed runtime consumes more resources than it saves. Remove it from that profile.

## 9. Community and publication

### Evidence levels

| Label | Meaning |
|---|---|
| Planned | A possible capability, pending implementation |
| Fixture tested | Code and calculations verified with artificial data |
| Single machine | Real local capture with exact conditions, no generalization |
| Repeated | Multiple matched comparisons with a noise check and quality review |
| Replicated | Independently reproduced on another documented machine |
| Inconclusive or regressed | Evidence is insufficient or the change made the experience worse |

A public profile should state the exact edition, build, graphics API, CPU/GPU class, memory, driver, power state, test sequence, baseline options, output and internal resolutions, real rendering cadence, pacing metrics, visual tradeoffs and known failures. Report both stock and native-low comparisons, including results that did not improve.

### Safe sharing

Keep raw traces, full paths, device identifiers, game files and user content local. Default to no network calls. Preview a redacted export before a player chooses to share it. Publish transformation instructions and original test fixtures. Distribute no commercial assets, saves, dumps, precompiled game shaders or private captures. Keep third-party licensing and attribution records.

Accept only declarative recipes with a versioned schema, known keys, bounded values and adapter-defined operations. Disallow arbitrary scripts, executable names supplied by catalog data, unmanaged downloads and paths outside a validated staging root. Fail closed on symlink or reparse-point escapes. A remote popularity score is never proof of safety or performance.

Keep the core free to use and functional offline. Community profiles, optional donations or supporter features can be explored after a useful release. No performance paywall, mandatory sign-in, advertising process or subscription dependency belongs in the first build.

### Public repository checklist

- Use a distinct project directory and a fresh Git history. Suggested repository name is `ember-lowend`. Check ownership and name availability first.
- README includes current capabilities, exact build and reproduction commands, limitations, and an evidence table. Keep future goals distinct from implemented functionality.
- Commit source, tests, synthetic fixtures, lockfile, CI and the engineering plan. Ignore captures, generated packs, machine-specific state, logs, secrets, test installs and build products.
- Run CI with read-only repository permissions and no deployment secrets. Keep benchmarks on actual hardware separate from hosted CI.
- The owner chooses redistribution terms. GitHub explains that publishing a repository without a license does not grant general open-source permissions [19]. Leave the decision explicit and avoid an open-source claim until a license is selected.
- Confirm public visibility and the remote branch's commit after pushing. Report the URL and any unverified checks.

## 10. Research notes and sources

These sources describe the underlying games, tools and platform interfaces. None reports an Ember performance result. Development branches can change. Record the exact version tested in each experiment.

1. [SuperTuxKart FAQ](https://www.supertuxkart.net/FAQ) — hardware requirements and performance guidance.
2. [SuperTuxKart performance testing](https://www.supertuxkart.net/Performance_testing) — replay repeatability, camera effects, menu path and release differences.
3. [SuperTuxKart developers on average FPS and 1% lows](https://blog.supertuxkart.net/2024/07/why-average-fps-and-1-low-fps-are.html) — why frame durations and time lost matter.
4. [SuperTuxKart track optimization](https://www.supertuxkart.net/Making_Tracks:_Optimization) — object count, grouping and visibility culling.
5. [SuperTuxKart command-line source](https://github.com/supertuxkart/stk-code/blob/master/src/main.cpp) — development-version switches. Verify against the installed executable.
6. [SuperTuxKart level of detail](https://www.supertuxkart.net/Level_of_Detail) — distance-dependent models and groups.
7. [meshoptimizer](https://github.com/zeux/meshoptimizer) — mesh simplification, error control and integration options.
8. [Microsoft DXGI graphics memory query](https://learn.microsoft.com/en-us/windows/win32/api/dxgi1_4/nf-dxgi1_4-idxgiadapter3-queryvideomemoryinfo) — process budget semantics.
9. [Microsoft DirectXTex](https://github.com/microsoft/DirectXTex) — conversion tools and texture processing.
10. [Khronos SPIRV-Tools](https://github.com/KhronosGroup/SPIRV-Tools) — optimizer, validator and intermediate representation tools.
11. [Khronos Vulkan specification, pipelines](https://docs.vulkan.org/spec/latest/chapters/pipelines.html) — pipeline creation, cache reuse and compatibility.
12. [Quantic Dream on PC engine optimization](https://blog.quanticdream.com/quantech-blog-3d-engine-optimisation-for-pc/) — engine-level tradeoffs in Vulkan.
13. [Microsoft file caching](https://learn.microsoft.com/en-us/windows/win32/fileio/file-caching) — the built-in behavior an external predictor must beat.
14. [Windows quality of service](https://learn.microsoft.com/en-us/windows/win32/procthread/quality-of-service) and [process priority classes](https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-setpriorityclass) — scheduling controls.
15. [PresentMon](https://github.com/GameTechDev/PresentMon) and [console reference](https://github.com/GameTechDev/PresentMon/blob/main/README-ConsoleApplication.md) — timing limitations, schema versions and metric meanings.
16. [Rockstar PC launch parameters](https://support.rockstargames.com/articles/2VjbVziQCiTiiVhDbmnexc/full-list-of-command-line-parameters-for-grand-theft-auto-v-on-pc) — benchmark and graphics switches.
17. [Quantic Dream PC release requirements](https://blog.dev.quanticdream.com/detroit-become-human-is-now-available-on-pc/) — published minimum hardware.
18. [DSOGaming PC performance analysis](https://www.dsogaming.com/pc-performance-analyses/detroit-become-human-pc-performance-analysis/) — independent inventory of Detroit's graphics settings.
19. [GitHub repository licensing](https://docs.github.com/en/repositories/managing-your-repositorys-settings-and-features/customizing-your-repository/licensing-a-repository) — visibility and redistribution terms.
