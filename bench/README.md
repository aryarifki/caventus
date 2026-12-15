# Caventus render benchmark harness

Repeatable, on-device measurements for **Render Mode** (and for any future tuning
change that claims to make renders faster). Everything here runs inside the
Droidspaces container; nothing is written to `/system` or `/vendor`.

## Why a new harness

The previous comparisons (a C++ renderer in a cloud VM, a Chromium harness on a
single worker) could not be reproduced on this device. This harness is:

* **Deterministic** — a fixed-work ray tracer (`cpp3d_render.cpp`), same scene,
  same camera path, same per-frame work. The per-frame checksum is stable, and
  because XOR is associative the XOR of all workers' checksums must equal the
  single-process checksum. A silently skipped or duplicated frame changes the
  value, so "faster" can never mean "did less work".
* **Chunkable** — `--chunk START COUNT` mirrors the old "6 chunks × 8 frames"
  pattern (independent processes), `--threads N` gives in-process scaling.
* **Self-documenting** — every row in `results.tsv` records the conditions that
  actually determine throughput on oriole: battery/SoC temperature at start and
  end, peak temperature, charging state, screen state, Caventus thermal profile,
  Render Mode state, and the observed policy0/4/6 + Mali min/max frequency.

On oriole the limiting factor is the **Google thermal HAL**, not the governor
knobs: the HAL drives `thermal-cpufreq-{0,1,2}` / `thermal-gpufreq-0` cooling
devices from a *sustained power budget* (see `PowerRails` in
`/vendor/etc/thermal_info_config.json`). After a long benchmark session the HAL
holds policy6 at ~1 GHz even at 53 °C, then recovers over tens of minutes. Any
A/B comparison must therefore be interleaved and must carry the observed caps —
a number without its conditions is treated as invalid in this repo.

## Usage

```sh
# inside the container (root)
cd ~/caventus

# 1 framework run, then 4 workers, then 6 workers; tag the session
bench/run_render_bench.sh --workers 1,4,6 --tag before

# sustained load for 15 minutes with the recommended 4 workers
bench/run_render_bench.sh --workers 4 --tag endurance --seconds 900

# different workload size
bench/run_render_bench.sh --workers 4 --frames 480 --width 1280 --height 720 --tag long
```

The binary is cached in `/var/tmp/caventus-render/` (never `/tmp`: it is tmpfs on
this container). Rebuild happens automatically when the source is newer.

## Exact-rollback proof

```sh
bench/node_state.sh > /var/tmp/caventus-render/before.tsv
caventus-bin render start --minutes 5
bench/node_state.sh > /var/tmp/caventus-render/active.tsv
caventus-bin render stop
bench/node_state.sh > /var/tmp/caventus-render/after.tsv
diff /var/tmp/caventus-render/before.tsv /var/tmp/caventus-render/after.tsv   # empty = exact restore
```

`node_state.sh` is read-only and dumps every node Render Mode touches (CPU
`scaling_max_freq`/`limit_frequency`, Mali scaling + hint bounds + power policy,
vendor_sched group uclamp, `memory.low`, logger interval, thermal zones, cooling
states). Dynamic columns (`cur_freq`) legitimately differ between snapshots; the
configuration columns must not.

## What was measured (2026-12-15, Pixel 6 `oriole`, container `deb-arya`)

48 frames, 1024×576, 2×2 AA, single thread per worker:

| Workers | Compose wall | Notes |
| :--- | :--- | :--- |
| 1 | 40.3 s | one process, HAL gave 851–2048 MHz on policy6 |
| 4 | 13.7 s | **2.9× vs single thread** — best result |
| 6 | 17.1 s | slower than 4: bandwidth + big.LITTLE asymmetry |
| 8 | — | not measured here; the old 8-chunk run was worse than 6 |

Baseline for comparison (older harnesses, different workloads): 47.7 s single
thread / 35.4 s with 6 chunks (1.35×), so the useful finding is not "a faster
machine" but **4 workers on X1+A76 is the sweet spot on this device**, which is
why the module now recommends `RENDER_WORKERS=4` instead of 6–8.

## Files

| File | Purpose |
| :--- | :--- |
| `cpp3d_render.cpp` | deterministic ray tracer, `--chunk/--threads/--aa/--json` |
| `run_render_bench.sh` | runner: builds, samples SoC state, verifies checksums, appends `results.tsv` |
| `node_state.sh` | read-only node dump for exact-rollback diffs |
| `results.tsv` | one row per run, with conditions |
| `webgl_probe.html` | prints the WebGL renderer string (SwiftShader vs hardware) |