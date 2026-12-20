# Black Forest on Intel UHD — 2026-12-20

**Single development laptop, inconclusive. Retain native Level 1.** Neither candidate cleared the noise or win-rate gates. No HD 520, display-cadence, portability or visual-quality claim.

## Method

ASUS laptop, Core i7-13620H, 16 GB installed class, Intel UHD Graphics driver 32.0.101.6314 and RTX 4050 Laptop. AC checked at trial launch. The per-application Windows power-saving preference alone produced NVIDIA OpenGL. That warm-up was excluded. For all Intel comparisons the child process used the Vulkan loader's Intel driver selection and the game log identified Intel UHD, Vulkan 1.3.297. No device was disabled. No firmware, driver installation or machine-wide setting changed.

Official [SuperTuxKart 1.5 Windows portable archive](https://github.com/supertuxkart/stk-code/releases/tag/1.5), x86_64. The [1.5 profiler](https://github.com/supertuxkart/stk-code/blob/1fb491f507216c5d181ccd85f29ff08eca003827/src/utils/profiler.cpp) uses the outer CPU marker on thread zero. The bundled forward one-lap Black Forest ghost, standard camera 1, windowed 1280×720, render factor 1, VSync off, benchmark throttle bypass and foreground behavior as supplied by STK were held fixed. No input was sent in timed runs. Stock means the fresh-install graphics values corresponding to Level 3, with common backend, display, camera and timing controls. There was no preexisting player profile in the lab. The [Level 1 preset](https://github.com/supertuxkart/stk-code/blob/1.5/src/states_screens/options/options_screen_video.cpp) disables dynamic lights and animated characters, changes particles 2 to 1, geometry 2 to 0 and HD texture flags 1 to 2. Both use 4× anisotropy, compression on, no bloom, shadows, SSAO, MLAA, glow, light shafts, scattering, motion blur, depth of field or HQ mipmaps. Vulkan's fixed pipeline can make individual settings ineffective. The report verifies values, without proving individual GPU passes.

Each profile had a separate warm-up. Every launch used a fresh save and texture cache. OS and driver caches were left alone. Loading, menus and visual runs are outside the sample. Native profiling starts at Go and ends at results, about 38.1 s. Exclude the initial zero and retain stalls. The reader checks the count and truncated total milliseconds against the report. Percentiles use nearest rank. The 1% low is the reciprocal of the mean slowest ceil(N/100) frame time. These are **engine main-loop rates**. [Intel PresentMon 2.6.1](https://github.com/GameTechDev/PresentMon/releases/tag/v2.6.1) returned ETW access denied without elevation. No presentation trace was obtained.

## Run medians

Each column is a median across runs. Working set is the maximum observed process peak. Shared and dedicated GPU memory are maximum sampled per-process counter values at approximately one-second intervals, including launch. They do not measure physical residency. All memory in MiB.

| Profile | n | FPS | 1% low | P50 ms | P95 ms | P99 ms | RAM | GPU shared | Dedicated |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| Stock | 3 | 158.33 | 80.34 | 6.132 | 9.355 | 11.192 | 1120 | 576 | 13.3 |
| Native Low A/A | 8 | 179.47 | 90.94 | 5.575 | 8.111 | 9.637 | 755 | 319 | 13.3 |
| Low paired with filtering | 5 | 194.87 | 101.80 | 4.905 | 7.518 | 8.915 | 766 | 319 | 13.3 |
| ReducedAF, 2× | 5 | 197.78 | 103.02 | 4.838 | 7.295 | 8.799 | 771 | 319 | 13.3 |
| Low paired with grass | 5 | 181.68 | 94.71 | 5.371 | 7.933 | 9.518 | 770 | 319 | 13.3 |
| Asset, every third card plus bounds | 5 | 184.08 | 93.95 | 5.206 | 7.991 | 9.331 | 762 | 318 | 13.3 |

## Paired decisions

Use the median of within-pair percentage changes. Independent column medians can give a different sign. A is Level 1 and B the candidate. Lower P99 is favorable. All eligible runs exceed 1,000 frames.

| Trial | Order | A FPS | B FPS | FPS change | 1% low change | P99 change |
|---|---|---:|---:|---:|---:|---:|
| Filtering 1 | AB | 175.70 | timeout | — | — | — |
| Filtering 2 | BA | 199.22 | 197.78 | −0.72% | −1.22% | +1.60% |
| Filtering 3 | AB | 194.51 | 205.07 | +5.43% | +5.69% | −7.25% |
| Filtering 4 | BA | 185.70 | 207.63 | +11.81% | +6.10% | −8.12% |
| Filtering 5 | AB | 194.87 | 177.06 | −9.14% | −10.89% | +6.37% |
| Filtering 6 | BA | 201.44 | 191.30 | −5.03% | +2.62% | −1.30% |
| Grass 1 | AB | 119.67 | 132.13 | +10.41% | +125.43% | −46.86% |
| Grass 2 | BA | 122.50 | 28.60 | outside window | — | — |
| Grass 3 | AB | 191.93 | 184.08 | −4.09% | −3.91% | +0.84% |
| Grass 4 | BA | 181.68 | 178.31 | −1.86% | +2.74% | −1.96% |
| Grass 5 | AB | 192.68 | 187.11 | −2.89% | −2.19% | +1.56% |
| Grass 6 | BA | 177.03 | 204.91 | +15.75% | +23.56% | −18.45% |

Filtering median FPS change −0.72% (−9.14 to +11.81), 1% low +2.62%, P99 −1.30%. Grass median FPS change −1.86% (−4.09 to +15.75), 1% low +2.74%, P99 −1.96%. Each won 2/5 on FPS. Neither merits adoption. Stock runs were 63.76, 176.84 and 158.33 FPS. The four Low A/A pairs were 176.28→101.16, 197.06→200.54, 96.08→182.77 and 171.45→182.66. The last pair was added during screening. Median absolute FPS change 24.58% gives a roughly 49% screening threshold. The second Low run includes a 1.883 s stall. Temperature, focus, throttling and background contention were not controlled well enough to explain drift. No loads were added.

Filtering 1 reached the 240 s deadline without a report. Grass 2 recorded 95.830 s, 1.53 FPS low, 576.618 ms P99 and 112 frames over 100 ms. Its duration failed the 37–41 s check. The check was added after the first filtering timeout. This severe failure counts against adoption regardless of its cause. Both failures and their controls remain local. No sustained or second-scene confirmation was attempted after screening failed.

## Visual and functional checks

Separate client-window captures matched by the displayed race timer and visual inspection. At 16.758 s stock shows stronger lighting and more fence detail than Low. At 5.575 s the 2× bridge surface looks slightly softer. At 15.025 s thinned vegetation exposes more ground near the kart. HUD and course landmarks remain recognizable in the inspected images. Equal timer text does not ensure identical particle state or camera interpolation. No pixel score or human approval. No full motion, manual driving, contact, checkpoint, saves or audio certification. The ghost completes but cannot establish collision behavior.

The isolated grass variant changed only one of 267 track files. All six materials are marked ignore for physics and none is a surface. Bounds and material groups are preserved. The post-test copy was restored and compared to control. The texture bridge processed an opaque brick wall from 1024² to 512², already the Level 1 configured ceiling. No texture benefit measured. Planar grid geometry cannot represent these textured SPM meshes. No batching, shader, visibility or collision edits were included.

The Rust analyzer runs after game exit. Ten local invocations on one Low recording sampled a median 53.5 ms wall time including startup and 4.57 MiB peak working set. In the five filtering control runs the Windows PowerShell host reached a median 125.7 MiB lifetime peak and consumed 0.75 CPU seconds during roughly 49.8 s wall time. The host includes shell overhead and instrumentation. It exceeds the proposed resident memory target. No monitoring-off comparison, collector cost or causal overhead estimate. Do not ship the lab host as a resident optimizer.
