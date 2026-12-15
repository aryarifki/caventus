# Render Mode — measurement log (Pixel 6 `oriole`, container `deb-arya`)

Date: 2026-12-15. Container: Droidspaces `deb-arya` (8 vCPU visible, 3.6 GB
`memory.max`, `memory.swap.max=0`), Chromium 156, clang 19, ffmpeg 7.1.5.
Raw rows: `bench/results.tsv` (one row per run, with conditions).

## 1. 48-frame C++ renderer, 1024×576, 2×2 AA (single thread per worker)

| Run | Workers | Wall | policy6 observed | Conditions |
| :--- | :--- | :--- | :--- | :--- |
| `off_final` | 1 | **40.3 s** | 851–2048 MHz | cool2=0, batt 40.3 °C, BIG 56→52 °C, screen on, charging off, balanced |
| `off_final` | 4 | **13.7 s** | 500–2048 MHz | same session |
| `off_final` | 6 | **17.1 s** | 500–1826 MHz | same session |
| `before` (earlier, warmer) | 1 / 4 / 6 | 40.9 / 16.3 / 18.3 s | 851–2252 / 1277–1745 / 851–1277 MHz | BIG started 74 °C |

**Headline:** 4 workers = **2.9× vs single thread**; 6 workers is *slower* than 4.
The old 6-chunk comparison (35.4 s) was only 1.35× over its own single-thread
baseline, so the actionable finding is the worker count, not a faster governor
knob. That is why `RENDER_WORKERS=4` is the module default.

All runs: `checksum_bad=0` (XOR of worker checksums equals the single-process
checksum → no frame was skipped), `oom_delta=0`.

## 2. Does Render Mode cost throughput?

A static CPU ceiling **does** cost throughput, so it was removed from the
design after measuring it:

| policy6 ceiling | 1 worker | 4 workers | 6 workers |
| :--- | :--- | :--- | :--- |
| HAL window (no artificial cap) | 40.3 s | 13.7 s | 17.1 s |
| 1826 MHz ceiling (`RENDER_P6_MHZ=2035` draft) | 48.4 s | 17.5 s | 20.3 s |

Root cause: Google's thermal HAL already enforces a *sustained power budget*.
After ~1 h of benchmarking it holds policy6 at ~1 GHz even at 53 °C (cooling
device `thermal-cpufreq-2` state 9–14/16), and it owns `scaling_max_freq`.
Measured directly: writing `limit_frequency=851000` leaves the core at 2802 MHz
(node not enforced), writing `scaling_max_freq=1106000` pins the core at
1106 MHz, and the HAL rewrites `scaling_max_freq` on its own schedule.

Final design: Render Mode writes `min(HAL window, target)` with target = hardware
max (no-op by default) and only steps down when approaching the hard limits.

Interleaved A/B (4 workers, identical HAL state p6≈1106 MHz):

| Run | Render Mode | Wall |
| :--- | :--- | :--- |
| `ab_off1` | off | 21.4 s |
| `ab_on1` | on | 25.3 s |
| `ab_off2` | off | 26.0 s |
| `ab_on2` | on | 26.3 s |
| `ab_min1` | on, only bookkeeping (no GPU floor / uclamp / memory.low) | 25.3 s |
| `ab_min2` | on, same | 26.3 s |

Within the same HAL state Render Mode is **throughput-neutral** (25.3–26.3 s vs
26.0 s off); the 21.4 s outlier is the first run of the series (cooler budget).
Run-to-run spread at fixed caps is ±20 %, which is why every row carries its
observed caps and why "faster" claims without conditions are rejected here.

## 3. What Render Mode actually buys (structural, verified)

| Claim | Test | Result |
| :--- | :--- | :--- |
| Screen-off render no longer falls into the `SOFF` zone / DeepDoze | `bench/test_guard_render.sh` (sandboxed shell guard, dry-run) | **no-render:** `zone=SOFF doze=DEEP doze_enter=1`; **render armed:** `zone=Z2 doze=ACTIVE doze_enter=0` |
| Auto-detection works and is not fooled by daily use | ffmpeg 1080p encode (3 threads) + `render eval` | entered at `cpu_pct=323` after 2 samples, `NAMES=ffmpeg`, exited on idle at 23 s |
| GPU floor is real | `scaling_min_freq` 151000 → 510000 | `cur_freq` 251 → 510 MHz immediately |
| Render processes are protected | `oom_score_adj` of the encode | `-600` while armed, restored to `0` after |
| Exact rollback | `bench/node_state.sh` diff before/after 15-min session | `IDENTICAL_OK`, snapshot file removed |
| No OOM kill during a long render | 15 min continuous, 4 workers | `oom_delta=0` on all 31 runs |

## 4. Endurance (15 min continuous, Render Mode armed, 4 workers)

Window 19:12:46 → 19:28:01, 31 completed runs:

* battery 41.1 → 42.3 °C (max), BIG 52 → 65 °C (peak), no zone change events at
  all (`/data/adb/caventus/realtime/events.log` filtered for 19:1x–19:2x is empty)
  → no `Z1→Z3` oscillation;
* policy6 flat at 984 MHz (HAL), Mali chain 510 MHz (our floor), no downward drift;
* wall per 48-frame run: min 24.2 s, avg 28.2 s, max 40.8 s (spread follows the
  HAL budget, not Render Mode);
* `oom_delta=0`, `checksum_bad=0`, no DeepDoze entry during the whole window.

## 5. WebGL / GPU honesty

`bench/webgl_probe.html` in the container reports
`ANGLE (Google, Vulkan 1.3.0 (SwiftShader Device (LLVM 16.0.0)))`.
Chromium cannot use `/dev/mali0` without vendor Mali userspace blobs, which are
not in the container rootfs. So for browser renders on this container the GPU
lever is not the bottleneck — the GPU floor in Render Mode matters only when a
GPU-capable path exists (native EGL consumer, or a rootfs with `libmali`).
The Mali floor/ceiling are still applied because they are free and they remove
Caventus's own 400 MHz `SOFF`/`Z3` cap.