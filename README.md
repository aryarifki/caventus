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
