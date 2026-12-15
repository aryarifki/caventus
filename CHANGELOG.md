# Caventus Changelog

## v2.3.0 (2026-12-15)
- **Render Mode (`RENDER_*`, config schema v8, auto-heal v7→v8):** profil kelas satu untuk render yang berjalan di container Droidspaces (Remotion, HyperFrames, renderer C++ kustom, FFmpeg, three.js/WebGL, Blender). Enam komitmen:
  - **Deteksi murah + histeresis:** scan `/proc` tiap 15s, wajib berada di cgroup container (`RENDER_CGROUP_MATCH=droidspaces`), signature `chromium/chrome-headless-shell/node(remotion|hyperframes)/ffmpeg/blender` + daftar kustom, dan butuh 2 sampel berturut ≥150% CPU agar pemakaian harian tidak salah terdeteksi.
  - **Cap CPU yang jujur:** hasil pengukuran di perangkat membuktikan `sched_pixel/limit_frequency` yang ditulis guard **tidak ditegakkan** (node 851 MHz, core 2.802 MHz) dan `scaling_max_freq` dimiliki thermal HAL. Render Mode karena itu tidak pernah meminta di atas window HAL, default target = hardware max (no-op), dan hanya **step-down bertahap** saat mendekati batas keras.
  - **Grup yang benar:** container ternyata di vendor_sched grup `sys` (bukan `bg`/`sys_bg`). Render Mode memberi `uclamp_min=384` di grup itu, memastikan `uclamp_max=1024`, dan mem-pin worker ke X1+A76 (critical `6,7`, sisanya `4-7`).
  - **GPU:** lantai `scaling_min_freq`/`hint_min_freq` 510 MHz + ceiling dari window HAL, jadi Mali tidak jatuh ke 151–400 MHz di tengah frame (tetap tunduk pada `thermal-gpufreq-0`).
  - **Memori & daya tahan:** proteksi `oom_score_adj=-600` untuk proses render, `memory.low=1 GiB` pada cgroup container (tanpa menaikkan `memory.max`), DeepDoze/zona `SOFF` ditahan selama render, dan forensic logger diperlonggar ke 60s.
  - **Rollback eksak:** snapshot atomic `/data/adb/caventus/render-state.env` dipulihkan saat stop, saat batas keras, saat guard start (`[render_recover]`), saat boot, dan saat uninstall. Diverifikasi dengan `bench/node_state.sh` + `diff`.
- **Observabilitas:** `render` + `r_procs` ditambahkan ke metrics TSV (42 → 44 kolom, migrasi otomatis), event `[render_enter]`, `[render_auto]`, `[render_step]`, `[render_exit]`, `[render_restore]`, `[render_recover]`, dan blok `render` di `status-json` + kartu Render Mode di WebUI (status, sisa durasi, suhu, frekuensi, start 30/120 menit, stop darurat).
- **Harness benchmark baru (`bench/`):** renderer C++ deterministik 48 frame 1024×576 dengan checksum yang membuktikan tidak ada frame yang dilewati, runner yang mencatat kondisi (suhu awal/akhir, charging, profil, screen, cap frekuensi), dan dump node read-only untuk bukti rollback. Hasil: 1 worker 40,3 s · 4 worker 13,7 s (2,9×) · 6 worker 17,1 s → default `RENDER_WORKERS=4`.
- **Temuan perangkat yang didokumentasikan:** container tanpa swap (`memory.swap.max=0`, 3,6 GB), Chromium memakai SwiftShader (tidak ada blob Mali userspace), dan HAL throttling berbasis *sustained power budget* (policy6 ~1 GHz saat Suhu 53 °C setelah sesi benchmark panjang).
- **Opt-in terpisah:** `THERMAL_FREQ_ENFORCE=legacy|scaling_max` (default `legacy`) agar profil harian tetap identik; `scaling_max` menegakkan cap zona guard lewat lever yang benar-benar berlaku.

## v2.2.0 (2026-12-14)
- **Log Diet & Native `/proc` Swap Snapshots (`diag`):** Replaced failing `dumpsys meminfo` forks with zero-fork native `/proc/<pid>/status` top-10 `VmSwap` snapshots, split anomaly cooldowns by severity (`60s` OOM/PSI_MEM, `120s` thermal, `240s` thrash/allocstall), dropped `binder_debug` spam, and summarized non-Caventus `avc: denied` noise.
- **Proactive zRAM Auto-Compact (`ZRAM_AUTO_COMPACT=1`):** Automatically compacts zRAM (and triggers idle writeback if backing_dev is active) on DeepDoze entry (`>=75%` swap) or active high-swap (`>=90%`).
- **Thermal Charging Guard (`CHARGING_THERMAL_GUARD=1`):** Gently throttles Pixel 6 `dc_icl` when charging at `batt >= 41.5C` or `vskin >= 43.5C`, restoring automatically below `38.5C`/`40.5C`.
- **Auto-Protect VPN Apps in DeepDoze:** Automatically excludes Magic V2Ray and common/active VPN packages from DeepDoze restriction, plus an installed-app picker in WebUI Whitelist.
- **Wakeup Blame & Top Swap Telemetry:** Exposes `last_top_wake`, `last_susp_ok/fail`, and `top_swap_app` in `status-json` and WebUI Home tiles.

## v2.1.2 (2026-12-12)
- **Fix Stale PID Collision After Reboot:** Both `diag` and `guard` (`caventus-bin` + shell fallbacks) now validate `/proc/<pid>/cmdline` before treating a PID file as active, preventing `diag` from failing to start after reboot when an unrelated Android process reuses the old PID.
- **Eliminate `[power_uevent]` Log Spam:** `guard` now logs `[power_uevent]` and wakes up early only on actual charging state transitions (`0->1` / `1->0`), ignoring periodic fuel-gauge `power_supply` uevents.

## v2.1.1 (2026-12-09)
- **WebUI Version Sync & Streamlined UI:**
  - Fixed hardcoded `v1.0.1-ci` label in Settings; WebUI now reads dynamic module `version` directly from `status-json` (`module.prop`).
  - Simplified Home & Tuning pages: 4 core telemetry tiles, 4 essential daily controls (Thermal Guard, Smart DeepDoze, GhostGMS Legacy `off`/`safe`/`aggressive`, and zRAM Size), plus a collapsible **Advanced Settings** section for kernel/VM/ART/LMKD/Scheduler/I/O/GPU knobs.
  - Added **GhostGMS Logs** viewer button in Tools and collapsed advanced Tools options.

## v2.1.0 (2026-12-09)
- **Event-driven Rust Native Engine (`caventus-bin`):**
  - Replaced periodic `config.env` polling in `guard` and `diag` with kernel `inotify` (`config.env` + `doze-whitelist.txt`) for instant zero-polling reload on atomic writes.
  - Added kernel `NETLINK_KOBJECT_UEVENT` socket listener in `guard` for real-time `power_supply` (charger plug/unplug) detection with <1 ms DeepDoze exit latency.
- **KernelSU / Fork Auto-Update Support:**
  - Added `updateJson` in `module.prop`, `update.json`, and `CHANGELOG.md` compatible with KernelSU, KernelSU Next, SukiSU, and Magisk.

## v2.0.1 (2026-12-09)
- Filtered all routine `I pixel-thermal:` logcat info spam from `realtime/events.log`.
- Added `(dumpsys meminfo unavailable/empty)` fallback text in `anomalies.log`.
- Pruned 12 obsolete Android 17 components from GhostGMS `safe` list (36/36 clean).

## v2.0.0 (2026-12-09)
- Rewrote `guard`, `diag` realtime daemon, `ghostgms`, and `ctl status-json` into a single static `aarch64-unknown-linux-musl` Rust binary (`caventus-bin`, 644 KB, zero external crates).
- **12.5x faster** `status-json` (`40.6 ms` vs `508.0 ms`), `>30x` lower `diag` loop overhead (`avg 10.3s` vs `20.6s`), `0` SELinux AVC denials, and `0` thermal flapping (`Z0 <-> Z3` fixed + `90C` emergency `BIG` bypass).
- Integrated overlay-free **GhostGMS Legacy 1.3** (`safe`/`aggressive`/`off`) with dedicated logger (`ghostgms.log`).

## v1.0.0 (2026-12-03)
- Initial public release with debounced `VIRTUAL-SKIN` guard, USB 80% bypass, balanced DeepDoze & wakeup forensics, 42-col logger, and 6 GB `lz77eh` zRAM.
