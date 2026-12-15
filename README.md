<p align="center">
  <img src="assets/banner.webp" alt="Caventus — Pixel 6 KernelSU RAM Optimizer" width="100%" />
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Device-Pixel%206%20(oriole)-7CA982?style=flat-square&logo=android&logoColor=white" alt="Device: Pixel 6 (oriole)" />
  <img src="https://img.shields.io/badge/Core-Rust%20%2B%20KernelSU-121417?style=flat-square&logo=rust&logoColor=white" alt="Core: Rust + KernelSU" />
  <img src="https://img.shields.io/github/license/aryarifki/caventus?style=flat-square" alt="License" />
</p>

# Caventus — Pixel 6 (`oriole`) KernelSU RAM Optimizer + Material 3 Expressive WebUI

Modul **KernelSU** (*overlay-free*, tanpa modifikasi `/system` atau `/vendor`) yang dioptimalkan khusus untuk **Google Pixel 6 (`oriole` / Tensor GS101, 8 GB RAM)**, dilengkapi **KernelSU WebUI** bergaya **Material 3 Expressive** (terinspirasi dari [`dpejoh/specter`](https://github.com/dpejoh/specter)), **GS101 VIRTUAL-SKIN Dynamic Thermal Guard**, **Balanced Smart DeepDoze**, **Always-On 42-Column Realtime Forensic Logger**, serta **ART `speed-profile` recompile (`-f`)**.

---

## Table of Contents

- [Rilis Resmi `v1.0.0` (`versionCode=160`)](#rilis-resmi-v100-versioncode160)
- [Profil Default Otomatis `v1.0.0` (*Oriole Safe & Cool*)](#profil-default-otomatis-v100-oriole-safe--cool)
- [Render Mode (`v2.3.0`) — render kontainer Droidspaces](#render-mode-v230--render-kontainer-droidspaces)
- [Cara Mengambil & Mengirim Log Diagnostik Lengkap](#cara-mengambil--mengirim-log-diagnostik-lengkap)
- [Pemulihan Tanpa PC (*KernelSU Safe Mode*)](#pemulihan-tanpa-pc-kernelsu-safe-mode)
- [Build & Verifikasi Lokal](#build--verifikasi-lokal)

## Rilis Resmi `v1.0.0` (`versionCode=160`)

1. **GS101 VIRTUAL-SKIN Dynamic Thermal Guard (`caventus-guard.sh`):**
   - Mengendalikan suhu secara halus bertahap (`Z0 -> Z1 -> Z2 -> Z3 -> SOFF`) dengan hysteresis (`-1,5°C` / `-2,0°C`) dan **debounce 3-sampel pada lonjakan sesaat `big_c`** agar tidak terjadi *flapping* saat bodi perangkat masih dingin.
   - Mendukung deteksi pengisian daya penuh termasuk **USB / Wireless bypass limit 80%** (`usb/online`, `wireless/online`, `max77759tcpc/online`) sehingga `DEEPDOZE_SKIP_CHARGING` dan statistik `standby_ma_avg` tetap akurat.
2. **Balanced Notification-Safe DeepDoze (`DEEPDOZE_MODE=balanced`):**
   - Menargetkan hanya aplikasi pihak ke-3 yang sedang berjalan (*running-only*) non-whitelist saat layar mati (`restricted` + `RUN_ANY_IN_BACKGROUND ignore` + `make-uid-idle`), menjaga notifikasi chat/email/dialer tetap masuk melalui `doze-whitelist.txt` dan auto-proteksi role sistem.
   - Mencatat delta hardware suspend per siklus Doze (`susp_ok`, `susp_fail`, `top_wake` berbasis durasi awake terbesar).
3. **Config Schema `v6` Auto-Heal (`caventus-ctl.sh`):**
   - Otomatis menyehatkan konfigurasi agresif pemicu thrashing saat migrasi (`VM_SWAPPINESS > 100 -> 60`, `VM_VFS_CACHE_PRESSURE > 120 -> 100`, `IO_READ_AHEAD_KB > 256 -> 256`, `LMKD_SWAP_FREE_LOW_PCT > 20 -> 15`, `gentle -> balanced`) tanpa menimpa angka *custom* yang masih aman.
   - Batas slider WebUI diselaraskan dengan guardrail Schema `v6`.
4. **Always-On 42-Kolom Realtime Forensic Logger (`caventus-diag.sh`, `DIAG_DAEMON_ENABLED=1`):**
   - Berjalan otomatis pasca-boot (`oom_score_adj=-900`, rotasi otomatis max `15 MB`) dan langsung masuk **Quiet Mode** saat layar mati / `DEEP` (interval 60s, cooldown `SWAPFULL` 900s) agar tidak mengganggu Deep Sleep.
   - Dilengkapi reset otomatis `.last_dmesg_ts` pasca-reboot, ringkasan `suspend_stats`, `[top wakeup sources]`, `[dumpsys meminfo compact]` dengan fallback `/proc/meminfo`, serta detektor stub 0-byte `/system/bin/logcat` (`ghostgms`).
5. **6 GB `lz77eh` `mmd` zRAM + Balanced PSI LMKD:**
   - Rasio hardware Emerald Hill GS101 + `mmd.zram.writeback.huge_idle.enabled=true` dan kalibrasi PSI LMKD (`70/500/50/15%/90%`) untuk menjaga aplikasi aktif tanpa `OOM` / badai kill.

---

## Profil Default Otomatis `v1.0.0` (*Oriole Safe & Cool*)

| Komponen | Nilai Default (`v1.0.0`) | Keterangan |
| :--- | :--- | :--- |
| **zRAM + `mmd`** | **`6144 MB` (`6442450944` B)**, `lz77eh`, `mmd_sync=1`, `runtime_resize=0` | Hardware Emerald Hill GS101 + `huge_idle` writeback tanpa `swapoff` freeze pasca-boot. |
| **ART / `dex2oat`** | `pm.dexopt=speed-profile`, `madvise=64 MB`, `ART_BOOT_PROPS=0` | Tanpa memicu `odrefresh` saat boot + Thermal/Uptime Guard pada `recompile`. |
| **LMKD (PSI)** | `partial=70ms`, `complete=500ms`, `thrashing=50`, `swap_low=15%`, `swap_util=90%` | Balanced-responsive: menjaga cache & melepas app berat sebelum zRAM jenuh. |
| **Kernel VM & MGLRU** | `swappiness=60`, `watermark_scale=50`, `vfs=100`, `MGLRU=1 (0x0003)`, `THP=never` | Seimbang dan hemat RAM tanpa memicu *direct reclaim* / thrashing berlebih. |
| **Thermal Guard & Doze** | `THERMAL_PROFILE=balanced`, `DEEPDOZE_MODE=balanced`, `grace=45s` | VIRTUAL-SKIN smooth throttle + DeepDoze aman notifikasi & whitelist otomatis. |
| **Forensic Logger** | `DIAG_DAEMON_ENABLED=1`, `AUTO_BOOT_DIAG=1`, `interval=10s`, `max=15 MB` | Aktif default untuk telemetri, ekspor log multi-jam & peningkatan modul. |
| **UFS 3.1 & Mali** | `mq-deadline`, `read_ahead=256 KB`, `nr_requests=128`, `adaptive` | Optimal untuk I/O Pixel 6 dengan overhead rendah. |
| **SurfaceFlinger** | `off` | Tidak mengubah properti Composer HAL saat boot. |


---

## Render Mode (`v2.3.0`) — render kontainer Droidspaces

Profil tambahan (bukan pengganti profil harian) agar render video/browser yang
berjalan **di dalam container Droidspaces** — Remotion, HyperFrames, renderer C++
kustom, FFmpeg, three.js/WebGL, Blender — berjalan secepat yang perangkat izinkan,
tanpa menambah throttle buatan dan tanpa melawan thermal HAL Google.

Aktifkan dari WebUI (**Home → Render Mode**, 30/120 menit) atau:

```sh
su -c 'sh /data/adb/modules/caventus_oriole_ram/bin/caventus-ctl.sh render-start --minutes 60'
su -c 'sh /data/adb/modules/caventus_oriole_ram/bin/caventus-ctl.sh render-status'
su -c 'sh /data/adb/modules/caventus_oriole_ram/bin/caventus-ctl.sh render-stop'
```

### Yang benar-benar diubah (dan mengapa aman)

| Node | Render Mode | Arah | Alasan |
| :--- | :--- | :--- | :--- |
| `cpufreq/policy{0,4,6}/scaling_max_freq` | `min(window HAL saat itu, target)` | **tidak pernah melebihi HAL** | Hal pertama yang diukur: `sched_pixel/limit_frequency` yang selama ini ditulis guard **tidak ditegakkan kernel** (node 851 MHz, core tetap 2.802 MHz). Lever yang benar-benar berlaku adalah `scaling_max_freq`, dan pemiliknya adalah HAL (cooling device `thermal-cpufreq-*`). Render Mode hanya menyempitkan window; default target = hardware max sehingga praktis no-op kecuali saat step-down. |
| `policy*/sched_pixel/limit_frequency` | tetap ditulis guard seperti biasa | — | kompatibilitas status/log lama; tidak diandalkan (inert) |
| `vendor_sched/groups/sys/uclamp_min` | `0 → 384` | naik sementara | container Droidspaces nyata berada di grup **`sys`** (bukan `bg`/`sys_bg`; diverifikasi via `/proc/vendor_sched/dump_task`), jadi lantai OPP diberikan di grup itu agar worker tidak diparkir di frekuensi terendah antar-frame |
| `vendor_sched/groups/sys/uclamp_max` | dipastikan `1024` | naik | grup `sys` tidak pernah dicekik guard; dipastikan tidak ada cap sisa |
| affinity proses render | **default kosong (tanpa pin)**; bisa diisi `RENDER_AFFINITY=4-7` | opsional | diukur interleaved (48 frame, 4 worker): bebas 18,75 s / 27,47 s vs pin `4-7` 21,84 s / 27,43 s → pin tidak menang (A55 tetap berguna untuk menutup latensi memori). Mask asli per-PID tetap disimpan bila opsi dipakai |
| Mali `scaling_min_freq` + `hint_min_freq` | lantai `510000` | naik | mencegah GPU jatuh ke 151–400 MHz di tengah frame; diverifikasi langsung (cur_freq 251 → 510 MHz) |
| Mali `scaling_max_freq` + `hint_max_freq` | `min(window HAL GPU, 762000)` | boleh naik hanya bila cap datang dari zona Caventus, bukan dari HAL | throttle `thermal-gpufreq-0` tetap di atas modul |
| `cgroup/memory.low` (container) | `1024 MB` | naik | melindungi halaman container dari reclaim host; `memory.high/max` **tidak** disentuh |
| `oom_score_adj` proses render | `-600` | sementara | LMKD/OOM global memilih korban lain dulu, sistem tetap bisa membunuh saat benar-benar habis |
| DeepDoze / zona `SOFF` | ditahan selama render | — | tanpa ini, render layar-mati turun ke zona SOFF (Mali 400 MHz, `bg` 192) |
| Forensic logger | `10s → 60s` (`RENDER_DIAG_INTERVAL_SEC`) | longgar | berhenti mencuri CPU/I/O; event masuk/keluar tetap dicatat |

**Tidak disentuh:** batas thermal Google/HAL, `thermal_cap_margin` (read-only di
kernel ini), `bg`/`sys_bg`/`ta`/`fg` milik guard, profil harian, `/system`,
`/vendor`. Modul tetap overlay-free dan bisa di-rollback dengan menonaktifkannya.

### Deteksi beban render

Interval `15s` (murah: satu scan `/proc/*/cmdline` + `/proc/<pid>/cgroup`):

1. **Wajib** berada di cgroup container (`RENDER_CGROUP_MATCH=droidspaces`) —
   saat scanner berjalan di dalam container, filter ini otomatis dilewati karena
   PID namespace sudah mengisolasi.
2. Nama/argumen cocok: `chromium`/`chrome`/`chrome-headless-shell`, `node` dengan
   `remotion`/`hyperframes`/`puppeteer`/`playwright`, `ffmpeg`/`ffprobe`,
   `blender`, atau daftar kustom `RENDER_BIN_EXTRA` (mis. `cpp-3d-styles`).
3. **Sustained**: 2 sampel berturut dengan total CPU ≥ `RENDER_CPU_THRESHOLD`
   (default 150% satu core) → `node --version` tidak memicu.
4. Keluar otomatis saat: durasi habis (`RENDER_MAX_MIN`), render idle
   (`RENDER_IDLE_SEC`), manual, atau batas keras (`RENDER_HARD_BATT_C=43`,
   `RENDER_HARD_VSKIN_C=44`, `RENDER_HARD_BIG_C=85`) — dengan step-down bertahap
   (`RENDER_STEP_PCT=12`) sebelum keluar.

### Jaminan pemulihan

Snapshot ditulis **lebih dulu** ke `/data/adb/caventus/render-state.env` (atomic
write) berisi nilai asli setiap node, affinity + `oom_score_adj` per PID, dan
metadata sesi. Restore dijalankan oleh: keluar normal, `render-stop`,
`guard loop` saat start (`[render_recover]` bila daemon mati di tengah render),
`ctl apply` saat boot, dan `uninstall.sh`. Bukti rollback: `bench/node_state.sh`
+ `diff` (lihat `bench/README.md`).

### Temuan pengukuran yang mengubah desain

| Temuan | Bukti |
| :--- | :--- |
| Proses container ada di grup `sys` (`uclamp_max=1024`), bukan `bg` | `/proc/vendor_sched/dump_task`: `systemd sys 0 1024`, `python3 sys`, … |
| `sched_pixel/limit_frequency` tidak ditegakkan | tulis 851000/1106000/1426000 → `scaling_cur_freq` 2802/2630/2048 MHz |
| `scaling_max_freq` ditegakkan tapi dimiliki HAL | tulis 1106000 → core 1106 MHz konstan; HAL menurunkan sendiri ke 984 MHz saat power budget habis meski SoC 53 °C |
| Chromium di container memakai SwiftShader | `bench/webgl_probe.html` → `ANGLE ... SwiftShader Device`; tidak ada blob Mali userspace di rootfs |
| Container tanpa swap | `memory.max=3.6 GB`, `memory.swap.max=0`, hanya controller `memory` |
| 4 worker mengalahkan 6 worker | 13,7 s vs 17,1 s untuk 48 frame 1024×576 |

Karena HAL sudah memegang "anggaran sustained" berbasis power budget, cap CPU
statis justru merugikan (diukur: cap 1.826 MHz membuat 1 worker 48,4 s vs 40,3 s
tanpa cap). Karena itu default Render Mode sekarang `RENDER_P6_MHZ=2802`,
`P4=2253`, `P0=1803` (window HAL) dan step-down hanya aktif saat mendekati batas
keras. Angka lengkap + kondisi tiap run ada di `bench/results.tsv`.

### Konfigurasi

`RENDER_ENABLED`, `RENDER_AUTO`, `RENDER_DETECT_INTERVAL_SEC`, `RENDER_DETECT_HITS`,
`RENDER_IDLE_SEC`, `RENDER_MAX_MIN`, `RENDER_CPU_THRESHOLD`, `RENDER_UCLAMP_MIN`,
`RENDER_P6_MHZ`/`RENDER_P4_MHZ`/`RENDER_P0_MHZ`, `RENDER_STEP_PCT`,
`RENDER_GPU_FLOOR`/`RENDER_GPU_MAX`, `RENDER_WORKERS`, `RENDER_OOM_ADJ`,
`RENDER_MEMLOW_MB`, `RENDER_DIAG_INTERVAL_SEC`, `RENDER_HARD_BATT_C`/
`RENDER_HARD_VSKIN_C`/`RENDER_HARD_BIG_C`, `RENDER_CGROUP_MATCH`,
`RENDER_BIN_EXTRA`, `RENDER_AFFINITY`/`RENDER_AFFINITY_CRITICAL`, dan
`THERMAL_FREQ_ENFORCE` (`legacy` default = perilaku harian identik; `scaling_max`
= opt-in agar cap zona guard juga ditegakkan lewat lever yang benar-benar berlaku).

### Benchmark & reproduksi

```bash
python3 scripts/build_zip.py && python3 scripts/verify_module.py   # gate rilis
bench/run_render_bench.sh --workers 1,4,6 --tag before             # 48 frame 1024x576
bench/run_render_bench.sh --workers 4 --tag endurance --seconds 900
```

---

## Cara Mengambil & Mengirim Log Diagnostik Lengkap

1. Flash **`caventus-oriole-v1.0.0.zip`** di **KernelSU Manager** → **Modules** → **Install**, lalu **Reboot**.
2. Buka **KernelSU Manager** → tap **WebUI** pada Caventus → buka tab **Tools** (atau tap *Tangkap Log Diagnostik (15s)* di **Home**).
3. Pilih durasi (**Instan 0s**, **Normal 15s**, atau **Uji Buka App 30s**) → tap **Rekam & Ekspor Log Lengkap** (atau **Ekspor Log Realtime** untuk sesi multi-jam).
4. File laporan tersimpan di **`/sdcard/Download/Caventus-Logs/latest-caventus-diag.log`** dan **`latest-caventus-realtime.log`**.

---

## Pemulihan Tanpa PC (*KernelSU Safe Mode*)

Jika terjadi kendala boot: tahan tombol **Power ±10–15 detik** hingga restart, lalu begitu logo **Google** muncul **tekan-lepas tombol Volume Down berulang (>3 kali)** untuk masuk ke **KernelSU Safe Mode** (menonaktifkan semua modul).

---

## Build & Verifikasi Lokal

```bash
python3 scripts/build_zip.py
python3 scripts/verify_module.py
```

---

## License

Licensed under MIT License. See [LICENSE](LICENSE) for full terms.

---

<p align="center">Maintained by <a href="https://github.com/aryarifki">Arya Rifki</a> · <a href="https://avenia.my.id">avenia.my.id</a></p>
