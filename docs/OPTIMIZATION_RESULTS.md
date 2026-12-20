# Black Forest renderer experiments

## Output sweep, 20 December 2026

Same Intel UHD laptop, official STK 1.5 x64, windowed Vulkan, Level 1, camera 1, AC at start. Two passes in the order below. This diagnostic changes the entire window and UI. Fresh saves, default caches left alone, no GPU polling, no separate per-size warm-up. PowerShell lab host with the requested size substituted into both the launch and readback checks. The committed `-Size` option reproduces those checks. Saved dimensions and game reports agreed. Race windows 38.111–38.128 s. All ten completed, none above 50 ms per frame. No causal estimate from two observations.

| Run | Output | FPS | 1% low | P50 / P95 / P99 ms | Peak MiB | Driver / drawAll mean ms |
|---|---|---:|---:|---|---:|---|
| 1 | 1280×720 | 180.60 | 96.48 | 5.37 / 8.01 / 9.39 | 770 | 4.90 / 2.64 |
| 2 | 640×360 | 335.14 | 115.98 | 2.65 / 5.43 / 7.52 | 766 | 2.60 / 1.66 |
| 3 | 1920×1080 | 128.29 | 68.15 | 7.83 / 11.08 / 13.07 | 769 | 6.93 / 3.04 |
| 4 | 960×540 | 278.77 | 115.29 | 3.34 / 5.76 / 7.35 | 764 | 3.15 / 1.93 |
| 5 | 854×480 | 245.85 | 110.83 | 3.77 / 6.56 / 8.02 | 770 | 3.55 / 2.24 |
| 6 | 960×540 | 218.52 | 99.01 | 4.32 / 7.02 / 8.76 | 766 | 3.98 / 2.46 |
| 7 | 1920×1080 | 129.28 | 68.21 | 7.70 / 10.97 / 12.68 | 770 | 6.86 / 3.06 |
| 8 | 854×480 | 264.01 | 117.87 | 3.52 / 6.00 / 7.40 | 768 | 3.33 / 2.05 |
| 9 | 640×360 | 297.71 | 112.60 | 3.04 / 6.03 / 7.46 | 763 | 2.92 / 1.93 |
| 10 | 1280×720 | 186.31 | 95.24 | 5.16 / 7.92 / 9.26 | 766 | 4.74 / 2.63 |

The inclusive CPU driver interval grows by about 4 ms between the extremes. Scene preparation also changes. This supports a resolution-sensitive rendering cost plus substantial fixed work. The non-monotonic middle sizes show why a single fitted bandwidth or CPU limit would be misleading. The next experiment fixes output and reduces only world pixels, paying for the extra target and upscale.

## Historical noise diagnosis

The old 1,883.002 ms frame contained 59.655 ms in IrrDriver and 0.694 ms in Update race. Most of this stall lies outside both. The same recording also had a high median (8.67 ms). Another slow run at 96.08 FPS had a worst frame of only 55.51 ms. Its mean drawAll was 6.46 ms versus 2.75 ms at 182.77 FPS in the paired run. The 24.58% variation therefore includes persistent slowdowns as well as isolated stalls. Startup and shutdown do not enter the main-loop sum. CPU scheduling, clocks, shared power, background work and driver waits still need direct attribution.
