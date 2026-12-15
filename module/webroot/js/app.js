import { ACCENT_SWATCHES, TUNING_PRESETS } from './presets.js';
import { applyTheme, getThemeState, initTheme } from './theme.js';
import { callCtl, isKsuEnvironment, nativeToast, spawnCtl } from './bridge.js';

const I18N = {
  id: {
    hero_eyebrow: 'MEMORI PERANGKAT',
    ram_pressure: 'Pemakaian RAM Fisik',
    zram_usage: 'Swap zRAM Terpakai',
    tile_ratio: 'Rasio Kompresi zRAM',
    tile_art: 'ART dex2oat Filter',
    tile_lmkd: 'LMKD PSI / Thrash',
    tile_vm: 'VM Swappiness / MGLRU',
    tile_sched: 'GS101 Sched / CPU',
    tile_iogpu: 'UFS I/O & Mali GPU',
    tile_thermal: 'Thermal Guard (GS101)',
    tile_doze: 'DeepDoze & Baterai',
    tile_ghostgms: 'GhostGMS Legacy',
    main_tuning_title: 'Pengaturan Utama',
    main_tuning_desc: 'Kontrol inti suhu, baterai, GMS, dan ukuran zRAM.',
    ghostgms_label: 'GhostGMS Legacy',
    adv_tuning_title: 'Pengaturan Lanjutan (Kernel & Sistem)',
    adv_tuning_sub: 'Whitelist DeepDoze, zRAM algo, ART, LMKD, VM, Scheduler, I/O, GPU',
    adv_tools_title: 'Opsi Tools Lanjutan',
    adv_tools_sub: 'Tombol Action KernelSU & Drift Guard Watchdog',
    btn_ghostgms_logs: 'Log GhostGMS',
    chg_therm_title: 'Thermal Charging Guard',
    chg_therm_sub: 'Turunkan arus charge saat baterai >=41.5C / vskin >=43.5C',
    zram_compact_title: 'Auto-Compact zRAM Saat Idle/Penuh',
    zram_compact_sub: 'Padatkan & writeback zRAM otomatis saat Doze (>=75%) atau swap >=90%',
    quick_actions: 'Aksi Cepat',
    quick_actions_desc: 'Jalankan langsung di perangkat tanpa menunggu reboot.',
    qa_compact_title: 'Compact zRAM + Reinit LMKD',
    qa_compact_sub: 'Padatkan halaman zRAM & segarkan daemon LMKD',
    qa_recomp_title: 'Recompile Aplikasi (speed-profile)',
    qa_recomp_sub: "Paksa turun dari 'everything' ke 'speed-profile' (-f)",
    qa_apply_title: 'Terapkan Tuning Aktif',
    qa_apply_sub: 'Sinkronkan VM, MGLRU, LMKD & zRAM (aman OOM)',
    qa_diag_title: 'Ekspor Log Realtime (Multi-Jam)',
    qa_diag_sub: 'Gabungkan rekaman daemon /data/adb/caventus/realtime/ ke laporan lengkap',
    render_title: 'Render Mode',
    render_desc: 'Profil throughput berkelanjutan untuk render di container Droidspaces. CPU mengikuti window thermal HAL (tidak pernah melawan HAL), GPU dapat lantai frekuensi, DeepDoze ditahan, logger diperlonggar, dan semua node dipulihkan persis saat mode berhenti.',
    render_auto_title: 'Deteksi otomatis beban render',
    render_auto_sub: 'chromium / node (Remotion, HyperFrames) / ffmpeg / blender / renderer kustom di container — butuh 2 sampel berturut ≥150% CPU',
    render_start30: 'Mulai Render Mode — 30 menit',
    render_start30_sub: 'Render pendek / uji 48 frame',
    render_start120: 'Mulai Render Mode — 120 menit',
    render_start120_sub: 'Render panjang; keluar otomatis saat durasi habis, render selesai, atau batas keras suhu',
    render_stop_title: 'Berhenti darurat & pulihkan node',
    render_stop_sub: 'Kembalikan scaling_max_freq, Mali floor/hint, uclamp sys, dan memory.low ke nilai sebelum Render Mode',
    qa_render_title: 'Render Mode (30 menit)',
    qa_render_sub: 'Bebaskan container Droidspaces dari cap thermal harian & tahan DeepDoze',
    render_off: 'Render Mode: nonaktif',
    render_on: 'Render Mode: aktif',
    btn_start: 'Start',
    btn_stop: 'Stop',
    btn_run: 'Run',
    btn_execute: 'Execute',
    btn_capture: 'Capture',
    btn_export: 'Export',
    preset_title: 'Profil Optimasi Pixel 6',
    preset_desc: 'Pilih baseline cepat lalu sesuaikan parameter di bawah.',
    zram_desc: 'Ukuran dan kompresor /dev/block/zram0 (writeback-safe).',
    zram_size_label: 'Ukuran zRAM',
    zram_size_sub: 'Pixel 6 (8 GB) optimal di 5120 MB – 6144 MB (lz77eh)',
    zram_algo_label: 'Algoritma Kompresi',
    zram_algo_sub: 'lz77eh offload HW GS101 (hemat CPU/baterai); zstd paling padat',
    mmd_sync_title: 'Android 17 mmd zRAM Boot Sync',
    mmd_sync_sub: 'Sinkronkan mmd.zram.size & comp_algorithm sejak early-boot',
    zram_rt_resize_title: 'Izinkan Resize zRAM Runtime (swapoff)',
    zram_rt_resize_sub: 'Matikan untuk mencegah freeze pasca-boot jika ukuran zram0 berbeda',
    art_desc: 'Kontrol kompilasi aplikasi dan ukuran mmap odex/vdex.',
    art_filter_sub: 'speed-profile menghemat RAM mmap dibanding everything',
    art_madvise_sub: 'Batas prefetch mmap file bytecode (default aman 64 MB)',
    art_boot_props_title: 'Override Boot Framework Filter',
    art_boot_props_sub: 'Set dalvik.vm.*dex2oat-filter di system.prop (berisiko memicu odrefresh saat boot)',
    lmkd_desc: 'Tuning PSI agar app cached dibersihkan sebelum zRAM penuh.',
    vm_desc: 'Parameter sysctl memori kernel Linux 6.1 GS101.',
    swappiness_sub: 'Prioritas kompresi halaman anon ke zRAM',
    wm_sub: 'Headroom kswapd sebelum RAM benar-benar sesak',
    thp_sub: 'never paling hemat RAM; madvise seimbang (defrag=defer+madvise)',
    sched_title: 'GS101 Scheduler & CPU',
    sched_desc: 'Tuning vendor_sched uclamp & governor sched_pixel tanpa membuka core background.',
    sched_prof_label: 'Profil vendor_sched',
    sched_prof_sub: 'balanced membuka sf/sys; ptune membuka semua grup uclamp',
    cpu_rate_label: 'Respon sched_pixel CPUFreq',
    cpu_rate_sub: 'Atur up/down_rate_limit_us & response_time_ms tiap cluster',
    iogpu_title: 'UFS Storage I/O & Mali-G78 GPU',
    iogpu_desc: 'Optimasi antrean blok UFS 3.1 (/sys/block/sd*) dan GPU Mali GS101.',
    ra_sub: 'Turunkan dari 512 KB stok untuk menghemat page-cache RAM',
    nr_sub: 'Kedalaman antrean I/O UFS 3.1 (default optimal 128)',
    sf_title: 'SurfaceFlinger & Grafis',
    sf_desc: 'Manajemen slot buffer grafis & sinkronisasi HWC (efek penuh setelah reboot).',
    sf_mode_label: 'Mode SurfaceFlinger',
    sf_mode_sub: 'off paling aman saat boot; ram_safe aktifkan clear_slots; ptune +6 FB & ADPF 1KHz',
    guard_title: 'Thermal Guard & Smart DeepDoze (GS101)',
    guard_desc: 'Kontrol termal halus (VIRTUAL-SKIN) & DeepDoze ramah notifikasi tanpa overlay vendor.',
    therm_prof_label: 'Profil Thermal Dinamis',
    doze_mode_label: 'Mode Smart DeepDoze',
    doze_mode_sub: 'gentle = Deep Doze + bucket rare (notifikasi chat aman)',
    doze_grace_label: 'Jeda Masuk DeepDoze (Layar Mati)',
    doze_grace_sub: 'Tunggu sebelum aktifkan Deep Doze setelah layar mati (default 45s)',
    doze_skip_chg_title: 'Lewati DeepDoze Saat Mengisi Daya',
    doze_skip_chg_sub: 'Jaga sinkronisasi latar & dexopt saat charger terpasang',
    disable_tracing_title: 'Matikan Perfetto / Atrace Telemetry',
    disable_tracing_sub: 'Hemat CPU & baterai latar (persist.traced.enable=0)',
    btn_guard_start: 'Start Guard',
    btn_guard_stop: 'Stop Guard',
    doze_wl_title: 'Whitelist DeepDoze (/data/adb/caventus/doze-whitelist.txt)',
    doze_wl_sub: 'Aplikasi di daftar ini tidak dibatasi saat layar mati',
    watchdog_title: 'Sysfs Drift Guard (Watchdog)',
    watchdog_desc: 'Penjaga ringan (shell murni, cek tiap 300s) agar sysctl & GPU/IO tidak di-reset sistem.',
    watchdog_toggle: 'Aktifkan Drift Guard (300s)',
    recomp_studio: 'ART Recompile Studio',
    recomp_studio_desc: "Paksa aplikasi yang terlanjur dikompilasi 'everything' agar beralih ke 'speed-profile' (-f) dengan progres live.",
    recomp_scope_title: 'Cakupan Paket',
    recomp_scope_sub: 'Semua paket atau aplikasi pengguna saja (-3)',
    scope_all: 'Semua Paket',
    scope_user: 'Aplikasi User (-3)',
    recomp_reset_title: 'Reset ART Sebelum Compile (--reset)',
    recomp_reset_sub: 'Hapus sisa .odex/.art lama lebih agresif sebelum -m speed-profile -f',
    btn_run_recompile: 'Jalankan Recompile Sekarang',
    action_mode_title: 'Tombol Run / Action di KernelSU Manager',
    action_mode_desc: 'Atur apa yang dijalankan saat menekan tombol Action (Run/Execute) pada kartu modul Caventus di KernelSU.',
    logs_title: 'Log Runtime Caventus',
    btn_refresh_logs: 'Muat Ulang Log',
    btn_clear_logs: 'Hapus Log',
    diag_title: 'Realtime Forensic Logger (24/7)',
    diag_desc: 'Daemon latar anti-LMKD merekam telemetri terus-menerus ke /data/adb/caventus/realtime/ tanpa perlu menahan WebUI.',
    diag_daemon_title: 'Daemon Logger Permanen (/data/adb/caventus/realtime/)',
    diag_iv_label: 'Interval Sampling Daemon',
    diag_iv_sub: 'Rekaman kontinyu berputar otomatis (maks 15 MB) + snapshot tiap anomali/10m',
    diag_boot_title: 'Auto-Capture Setiap Boot',
    diag_boot_sub: 'Simpan laporan otomatis pasca-boot (--tag=boot) ke /sdcard/Download/Caventus-Logs/',
    btn_export_rt: 'Ekspor Laporan Lengkap (Multi-Jam)',
    btn_snap_0s: 'Snapshot Instan (0s)',
    btn_view_diag: 'Lihat Terakhir',
    btn_clear_diag: 'Bersihkan',
    theme_title: 'Tema Material 3 Expressive',
    theme_desc: 'Palet warna tonal terinspirasi dari Specter.',
    theme_mode_label: 'Mode Tampilan',
    theme_accent_label: 'Warna Aksen',
    theme_accent_sub: '9 palet tonal dinamis',
    lang_label: 'Bahasa / Language',
    module_mgmt: 'Manajemen Modul',
    reset_title: 'Reset ke Default Pixel 6 (oriole)',
    reset_sub: 'Kembalikan profil Oriole Safe & Cool (5 GB lz77eh, sched stock, anti-odrefresh)',
    unsaved_changes: 'Perubahan belum disimpan',
    btn_discard: 'Batal',
    btn_save_apply: 'Simpan & Terapkan',
    nav_home: 'Home',
    nav_tuning: 'Tuning',
    nav_tools: 'Tools',
    nav_settings: 'Settings',
    btn_copy: 'Salin Output',
    btn_close: 'Tutup',
  },
  en: {
    hero_eyebrow: 'DEVICE MEMORY',
    ram_pressure: 'Physical RAM Used',
    zram_usage: 'zRAM Swap Used',
    tile_ratio: 'zRAM Compression Ratio',
    tile_art: 'ART dex2oat Filter',
    tile_lmkd: 'LMKD PSI / Thrash',
    tile_vm: 'VM Swappiness / MGLRU',
    tile_sched: 'GS101 Sched / CPU',
    tile_iogpu: 'UFS I/O & Mali GPU',
    tile_thermal: 'Thermal Guard (GS101)',
    tile_doze: 'DeepDoze & Battery',
    tile_ghostgms: 'GhostGMS Legacy',
    main_tuning_title: 'Essential Settings',
    main_tuning_desc: 'Core controls for thermal, battery, GMS, and zRAM size.',
    ghostgms_label: 'GhostGMS Legacy',
    adv_tuning_title: 'Advanced Settings (Kernel & System)',
    adv_tuning_sub: 'DeepDoze Whitelist, zRAM algo, ART, LMKD, VM, Scheduler, I/O, GPU',
    adv_tools_title: 'Advanced Tools Options',
    adv_tools_sub: 'KernelSU Action Button & Drift Guard Watchdog',
    btn_ghostgms_logs: 'GhostGMS Logs',
    chg_therm_title: 'Thermal Charging Guard',
    chg_therm_sub: 'Throttle charge current when battery >=41.5C / vskin >=43.5C',
    zram_compact_title: 'Auto-Compact zRAM on Idle/Full',
    zram_compact_sub: 'Compact & writeback zRAM automatically on Doze (>=75%) or swap >=90%',
    quick_actions: 'Quick Actions',
    quick_actions_desc: 'Run directly on the device without rebooting.',
    qa_compact_title: 'Compact zRAM + Reinit LMKD',
    qa_compact_sub: 'Compact zRAM pages & reload LMKD daemon',
    qa_recomp_title: 'Recompile Apps (speed-profile)',
    qa_recomp_sub: "Force downgrade from 'everything' to 'speed-profile' (-f)",
    qa_apply_title: 'Apply Active Tuning',
    qa_apply_sub: 'Sync VM, MGLRU, LMKD & zRAM (OOM-guarded)',
    qa_diag_title: 'Export Realtime Logs (Multi-Hour)',
    qa_diag_sub: 'Bundle daemon logs from /data/adb/caventus/realtime/ into full report',
    render_title: 'Render Mode',
    render_desc: 'Sustained-throughput profile for renders inside the Droidspaces container. CPU follows the thermal HAL window (never fights it), the GPU gets a frequency floor, DeepDoze is held off, the logger backs off, and every node is restored exactly when the mode stops.',
    render_auto_title: 'Auto-detect render workload',
    render_auto_sub: 'chromium / node (Remotion, HyperFrames) / ffmpeg / blender / custom renderer inside the container — needs 2 consecutive samples ≥150% CPU',
    render_start30: 'Start Render Mode — 30 minutes',
    render_start30_sub: 'Short render / 48-frame benchmark',
    render_start120: 'Start Render Mode — 120 minutes',
    render_start120_sub: 'Long render; exits automatically on duration, idle, or hard thermal limits',
    render_stop_title: 'Emergency stop & restore nodes',
    render_stop_sub: 'Restores scaling_max_freq, Mali floor/hint, sys uclamp and memory.low to their pre-Render Mode values',
    qa_render_title: 'Render Mode (30 minutes)',
    qa_render_sub: 'Free the Droidspaces container from the daily thermal caps & hold off DeepDoze',
    render_off: 'Render Mode: off',
    render_on: 'Render Mode: on',
    btn_start: 'Start',
    btn_stop: 'Stop',
    btn_run: 'Run',
    btn_execute: 'Execute',
    btn_capture: 'Capture',
    btn_export: 'Export',
    preset_title: 'Pixel 6 Optimization Profiles',
    preset_desc: 'Pick a quick baseline then fine-tune parameters below.',
    zram_desc: 'Size and compressor for /dev/block/zram0 (writeback-safe).',
    zram_size_label: 'zRAM Size',
    zram_size_sub: 'Pixel 6 (8 GB) sweet spot is 5120 MB – 6144 MB (lz77eh)',
    zram_algo_label: 'Compression Algorithm',
    zram_algo_sub: 'lz77eh uses GS101 HW offload (lowest CPU/battery); zstd is densest',
    mmd_sync_title: 'Android 17 mmd zRAM Boot Sync',
    mmd_sync_sub: 'Sync mmd.zram.size & comp_algorithm during early boot',
    zram_rt_resize_title: 'Allow Runtime zRAM Resize (swapoff)',
    zram_rt_resize_sub: 'Keep OFF to prevent post-boot freeze if zram0 size differs',
    art_desc: 'Control app compilation filter and odex/vdex mmap limit.',
    art_filter_sub: 'speed-profile saves RAM mmap compared to everything',
    art_madvise_sub: 'Bytecode mmap prefetch limit (safe default 64 MB)',
    art_boot_props_title: 'Override Boot Framework Filter',
    art_boot_props_sub: 'Write dalvik.vm.*dex2oat-filter to system.prop (may trigger odrefresh on boot)',
    lmkd_desc: 'PSI tuning to trim cached apps before zRAM saturates.',
    vm_desc: 'Linux 6.1 GS101 kernel memory sysctl parameters.',
    swappiness_sub: 'Tendency to compress anonymous pages into zRAM',
    wm_sub: 'kswapd headroom before memory pressure stalls UI',
    thp_sub: 'never saves most RAM; madvise is balanced (defrag=defer+madvise)',
    sched_title: 'GS101 Scheduler & CPU',
    sched_desc: 'Tune vendor_sched uclamp & sched_pixel without unlocking background cores.',
    sched_prof_label: 'vendor_sched Profile',
    sched_prof_sub: 'balanced unlocks sf/sys; ptune unlocks all uclamp groups',
    cpu_rate_label: 'sched_pixel CPUFreq Response',
    cpu_rate_sub: 'Configure up/down_rate_limit_us & response_time_ms per cluster',
    iogpu_title: 'UFS Storage I/O & Mali-G78 GPU',
    iogpu_desc: 'Optimize UFS 3.1 block queues (/sys/block/sd*) & GS101 Mali GPU.',
    ra_sub: 'Lower from 512 KB stock to reduce page-cache RAM overhead',
    nr_sub: 'UFS 3.1 I/O queue depth (optimal default 128)',
    sf_title: 'SurfaceFlinger & Display Graphics',
    sf_desc: 'Graphics buffer slot cleanup & HWC sync (full effect after reboot).',
    sf_mode_label: 'SurfaceFlinger Mode',
    sf_mode_sub: 'off is boot-safe default; ram_safe enables clear_slots; ptune +6 FB & 1KHz ADPF',
    guard_title: 'Thermal Guard & Smart DeepDoze (GS101)',
    guard_desc: 'Smooth VIRTUAL-SKIN thermal guard & notification-safe DeepDoze without vendor overlays.',
    therm_prof_label: 'Dynamic Thermal Profile',
    doze_mode_label: 'Smart DeepDoze Mode',
    doze_mode_sub: 'gentle = Deep Doze + rare bucket (chat notifications preserved)',
    doze_grace_label: 'DeepDoze Entry Delay (Screen Off)',
    doze_grace_sub: 'Grace wait after screen turns off before Deep Doze (default 45s)',
    doze_skip_chg_title: 'Skip DeepDoze While Charging',
    doze_skip_chg_sub: 'Allow background sync & dexopt when charger is plugged in',
    disable_tracing_title: 'Disable Perfetto / Atrace Telemetry',
    disable_tracing_sub: 'Save background CPU & battery (persist.traced.enable=0)',
    btn_guard_start: 'Start Guard',
    btn_guard_stop: 'Stop Guard',
    doze_wl_title: 'DeepDoze Whitelist (/data/adb/caventus/doze-whitelist.txt)',
    doze_wl_sub: 'Packages listed here remain unrestricted when screen is off',
    watchdog_title: 'Sysfs Drift Guard (Watchdog)',
    watchdog_desc: 'Lightweight pure-shell guard (300s interval) to prevent sysctl/GPU/IO reset.',
    watchdog_toggle: 'Enable Drift Guard (300s)',
    recomp_studio: 'ART Recompile Studio',
    recomp_studio_desc: "Force apps previously compiled with 'everything' down to 'speed-profile' (-f) with live progress.",
    recomp_scope_title: 'Package Scope',
    recomp_scope_sub: 'All packages or third-party user apps only (-3)',
    scope_all: 'All Packages',
    scope_user: 'User Apps (-3)',
    recomp_reset_title: 'Reset ART Before Compile (--reset)',
    recomp_reset_sub: 'Clear old .odex/.art artifacts before -m speed-profile -f',
    btn_run_recompile: 'Run Recompile Now',
    action_mode_title: 'KernelSU Manager Run / Action Button',
    action_mode_desc: 'Choose what runs when tapping Action (Run/Execute) on Caventus in KernelSU Manager.',
    logs_title: 'Caventus Runtime Logs',
    btn_refresh_logs: 'Refresh Logs',
    btn_clear_logs: 'Clear Logs',
    diag_title: 'Realtime Forensic Logger (24/7)',
    diag_desc: 'LMKD-shielded background daemon records continuous telemetry to /data/adb/caventus/realtime/ without keeping WebUI open.',
    diag_daemon_title: 'Persistent Logger Daemon (/data/adb/caventus/realtime/)',
    diag_iv_label: 'Daemon Sampling Interval',
    diag_iv_sub: 'Auto-rotating continuous logs (15 MB cap) + full snapshot on anomaly/10m',
    diag_boot_title: 'Auto-Capture On Every Boot',
    diag_boot_sub: 'Save automatic post-boot report (--tag=boot) to /sdcard/Download/Caventus-Logs/',
    btn_export_rt: 'Export Full Multi-Hour Report',
    btn_snap_0s: 'Instant Snapshot (0s)',
    btn_view_diag: 'View Latest',
    btn_clear_diag: 'Clear Archives',
    theme_title: 'Material 3 Expressive Theme',
    theme_desc: 'Tonal color palettes inspired by Specter.',
    theme_mode_label: 'Appearance Mode',
    theme_accent_label: 'Accent Color',
    theme_accent_sub: '9 dynamic tonal palettes',
    lang_label: 'Bahasa / Language',
    module_mgmt: 'Module Management',
    reset_title: 'Reset to Pixel 6 (oriole) Defaults',
    reset_sub: 'Restore Oriole Safe & Cool defaults (5 GB lz77eh, stock sched, anti-odrefresh)',
    unsaved_changes: 'Unsaved changes',
    btn_discard: 'Discard',
    btn_save_apply: 'Save & Apply',
    nav_home: 'Home',
    nav_tuning: 'Tuning',
    nav_tools: 'Tools',
    nav_settings: 'Settings',
    btn_copy: 'Copy Output',
    btn_close: 'Close',
  },
};

let currentLang = localStorage.getItem('caventus_lang') || 'id';
let liveState = null;
let savedConfig = {};
let draftConfig = {};
let selectedDiagDuration = '15';
let snackTimer = null;

function $(id) {
  return document.getElementById(id);
}

function showSnackbar(msg) {
  const el = $('snackbar');
  el.textContent = msg;
  el.classList.add('visible');
  clearTimeout(snackTimer);
  snackTimer = setTimeout(() => el.classList.remove('visible'), 3200);
  nativeToast(msg);
}

let navTrackRaf = 0;

function applyLanguage(lang) {
  currentLang = I18N[lang] ? lang : 'id';
  localStorage.setItem('caventus_lang', currentLang);
  const dict = I18N[currentLang];
  document.querySelectorAll('[data-i18n]').forEach(el => {
    const key = el.getAttribute('data-i18n');
    if (dict[key]) el.textContent = dict[key];
  });
  document.querySelectorAll('#lang-chips .m3-chip').forEach(btn => {
    btn.classList.toggle('selected', btn.dataset.lang === currentLang);
  });
  trackNavIndicator(240);
}

function updateNavIndicator(instant = false) {
  const navBar = $('nav-bar');
  const activeTab = document.querySelector('.nav-tab--active');
  const indicator = $('nav-indicator');
  if (!navBar || !activeTab || !indicator) return;
  const navRect = navBar.getBoundingClientRect();
  const tabRect = activeTab.getBoundingClientRect();
  if (!navRect.width || !tabRect.width) return;
  const left = tabRect.left - navRect.left;
  const width = tabRect.width;
  indicator.classList.toggle('nav-indicator--instant', Boolean(instant));
  indicator.style.transform = `translate3d(${left.toFixed(2)}px, 0, 0)`;
  indicator.style.width = `${width.toFixed(2)}px`;
}

function trackNavIndicator(durationMs = 260) {
  if (navTrackRaf) {
    cancelAnimationFrame(navTrackRaf);
    navTrackRaf = 0;
  }
  const start = performance.now();
  const step = now => {
    updateNavIndicator(true);
    if (now - start < durationMs) {
      navTrackRaf = requestAnimationFrame(step);
    } else {
      navTrackRaf = 0;
      requestAnimationFrame(() => updateNavIndicator(false));
    }
  };
  navTrackRaf = requestAnimationFrame(step);
}

function switchPage(pageId) {
  document.querySelectorAll('.page').forEach(p => {
    p.classList.toggle('active', p.id === `page-${pageId}`);
  });
  document.querySelectorAll('.nav-tab').forEach(t => {
    t.classList.toggle('nav-tab--active', t.dataset.page === pageId);
  });
  trackNavIndicator(260);
  if (pageId === 'tools') {
    refreshLogs();
    refreshDiagList();
  }
}

function renderRenderMode(r) {
  const st = $('render-state');
  const det = $('render-detail');
  const pill = $('render-pill');
  if (!st) return;
  const active = r && r.state === 'active';
  const L = I18N[currentLang] || I18N.id;
  st.textContent = active ? L.render_on : L.render_off;
  if (pill) {
    pill.textContent = active ? 'ON' : 'OFF';
    pill.classList.toggle('m3-value-pill--error', false);
    pill.classList.toggle('m3-value-pill--ok', active);
  }
  if (!det) return;
  if (!active) {
    const auto = String(liveState?.config?.RENDER_AUTO ?? 1) === '1' ? 'auto on' : 'auto off';
    const workers = liveState?.config?.RENDER_WORKERS ?? 4;
    det.textContent = `${auto} · worker ${workers} · suhu — · freq —`;
    return;
  }
  const rem = Math.max(0, Math.round(Number(r.remaining_s || 0) / 60));
  det.textContent = `${r.names || '—'} · ${r.procs || 0} proc · sisa ${rem}m · ${r.zone || '—'} · CPU ${r.cpu_target || '—'} MHz · GPU ${r.gpu || '—'} MHz · ${r.batt_c || '—'}°C`;
}

function renderTelemetry(data) {
  liveState = data;
  renderRenderMode(data.render);
  const pill = $('device-pill');
  if (!isKsuEnvironment()) {
    pill.textContent = `${data.device} · Preview`;
    pill.classList.add('device-pill--preview');
  } else {
    pill.textContent = `${data.device} · A${data.android}`;
    pill.classList.remove('device-pill--preview');
  }

  const totalMb = Math.round((data.ram.total_kb || 0) / 1024);
  const availMb = Math.round((data.ram.available_kb || 0) / 1024);
  const usedMb = Math.max(0, totalMb - availMb);
  const ramPct = totalMb > 0 ? Math.min(100, Math.round((usedMb / totalMb) * 100)) : 0;

  $('hero-avail').innerHTML = `${availMb} MB <span style="font-size:0.9rem;font-weight:500;opacity:0.8">Avail</span>`;
  $('hero-sub').textContent = `MemTotal ${totalMb} MB · Kernel ${data.kernel}`;
  $('ram-meter-text').textContent = `${usedMb} / ${totalMb} MB (${ramPct}%)`;
  $('ram-meter-fill').style.width = `${ramPct}%`;

  const zTotalMb = Math.round((data.zram.disksize_bytes || 0) / 1048576);
  const zUsedMb = Math.round((data.ram.swap_used_kb || 0) / 1024);
  const zPct = zTotalMb > 0 ? Math.min(100, Math.round((zUsedMb / zTotalMb) * 100)) : 0;
  $('zram-meter-text').textContent = `${zUsedMb} / ${zTotalMb} MB (${zPct}%)`;
  $('zram-meter-fill').style.width = `${zPct}%`;

  const activeAlgo = data.zram.active_algo || '—';
  const chip = $('hero-status-chip');
  chip.textContent = `${activeAlgo} · ${Math.round(zTotalMb / 1024 * 10) / 10} GB`;
  chip.classList.toggle('status-chip--warn', zPct > 85);

  const orig = Number(data.zram.orig_data_bytes || 0);
  const compr = Number(data.zram.compr_data_bytes || 0);
  const ratio = compr > 0 ? `${(orig / compr).toFixed(2)}x` : '—';
  if ($('tile-ratio')) $('tile-ratio').textContent = ratio;
  if ($('tile-algo')) {
    const topSw = data.zram.top_swap_app ? ` · top: ${data.zram.top_swap_app}` : '';
    $('tile-algo').textContent = `${activeAlgo}${topSw}`;
  }

  if ($('tile-art')) $('tile-art').textContent = data.art.dex2oat_filter || '—';
  const madvMb = Math.round(Number(data.art.madvise_odex_bytes || 0) / 1048576);
  if ($('tile-madvise')) $('tile-madvise').textContent = `madvise: ${madvMb} MB`;

  if ($('tile-lmkd')) $('tile-lmkd').textContent = `${data.lmkd.psi_partial_ms}ms / ${data.lmkd.thrashing_limit}`;
  if ($('tile-swaplow')) $('tile-swaplow').textContent = `swap_low: ${data.lmkd.swap_free_low_pct}%`;

  if ($('tile-vm')) $('tile-vm').textContent = `swap ${data.vm.swappiness} · wm ${data.vm.watermark_scale_factor}`;
  if ($('tile-mglru')) $('tile-mglru').textContent = `mglru: ${data.vm.mglru_enabled} · thp: ${data.thp?.enabled || 'never'}`;

  if ($('about-version') && data.version) {
    $('about-version').textContent = `Caventus ${data.version}`;
  }

  const gg = data.ghostgms || {};
  const ggMode = gg.mode || data.config?.GHOSTGMS_MODE || 'off';
  if ($('tile-ghostgms')) {
    $('tile-ghostgms').textContent = ggMode;
  }
  if ($('tile-ghostgms-sub')) {
    $('tile-ghostgms-sub').textContent = `${gg.disabled_cnt || 0}/${gg.total_cnt || 0} disabled`;
  }
  if ($('ghostgms-status-badge')) {
    $('ghostgms-status-badge').textContent = `Mode: ${ggMode} · ${gg.disabled_cnt || 0}/${gg.total_cnt || 0} disabled · fail ${gg.failed_cnt || 0}`;
  }

  if ($('tile-sched')) {
    $('tile-sched').textContent = `${data.sched?.profile || 'balanced'} · ${data.cpufreq?.profile || 'responsive'}`;
    $('tile-cpu-resp').textContent = `p0_resp: ${data.cpufreq?.p0_resp_ms || '—'}ms · ramp: ${data.sched?.adpf_rampup || '—'}`;
  }
  if ($('tile-io')) {
    $('tile-io').textContent = `${data.io?.scheduler || 'mq-deadline'} · ${data.io?.read_ahead_kb || '128'}KB`;
    $('tile-gpu').textContent = `mali: ${data.gpu?.power_policy || 'adaptive'} · ${data.gpu?.dvfs_period_ms || '20'}ms`;
  }
  const g = data.guard || {};
  if ($('tile-thermal')) {
    $('tile-thermal').textContent = `${g.thermal_zone || 'OFF'} · ${g.thermal_profile || 'balanced'}`;
    $('tile-vskin').textContent = `vskin: ${g.vskin_c || '0.0'}°C · p6: ${g.p6_lim_mhz || '2507'}MHz`;
  }
  if ($('tile-doze')) {
    $('tile-doze').textContent = `${g.doze_mode || 'gentle'} · ${g.doze_state || 'ACTIVE'}`;
    const wk = g.last_top_wake && g.last_top_wake !== 'none' ? ` · ${g.last_top_wake}` : '';
    const susp = (g.last_susp_ok || g.last_susp_fail) ? ` · s+${g.last_susp_ok || 0}/-${g.last_susp_fail || 0}` : '';
    $('tile-drain').textContent = `${g.batt_ma || '0'}mA · stby ${g.standby_ma_avg || '0'}mA${susp}${wk}`;
  }
  if ($('guard-status-badge')) {
    $('guard-status-badge').textContent = g.running
      ? `RUNNING (PID ${g.pid} · ${g.thermal_zone} · bg ${g.bg_uclamp} · ${g.doze_state} · cyc ${g.doze_cycles || 0})`
      : `STOPPED (${g.thermal_profile || 'balanced'} / ${g.doze_mode || 'gentle'})`;
  }
  if ($('watchdog-badge')) {
    const wdRun = Boolean(data.watchdog_running);
    $('watchdog-badge').textContent = currentLang === 'id'
      ? `Status: ${wdRun ? 'berjalan (interval 300s)' : 'berhenti'}`
      : `Status: ${wdRun ? 'running (300s interval)' : 'stopped'}`;
  }

  if ($('rt-daemon-badge')) {
    const dd = data.diag_daemon || {};
    if (dd.running) {
      $('rt-daemon-badge').textContent = currentLang === 'id'
        ? `AKTIF (PID ${dd.pid} · ${dd.samples || 0} sampel · ${dd.anomalies || 0} anomali · ${dd.size_kb || 0} KB · last: ${dd.last_flags || 'OK'})`
        : `RUNNING (PID ${dd.pid} · ${dd.samples || 0} samples · ${dd.anomalies || 0} anomalies · ${dd.size_kb || 0} KB · last: ${dd.last_flags || 'OK'})`;
    } else {
      $('rt-daemon-badge').textContent = currentLang === 'id'
        ? `BERHENTI (${dd.samples || 0} sampel tersimpan · ${dd.size_kb || 0} KB)`
        : `STOPPED (${dd.samples || 0} stored samples · ${dd.size_kb || 0} KB)`;
    }
  }

  savedConfig = { ...data.config };
  draftConfig = { ...data.config };
  syncControlsFromDraft();
  updateSaveDock();
}

function setChipSelection(groupId, val) {
  document.querySelectorAll(`#${groupId} .m3-chip`).forEach(btn => {
    btn.classList.toggle('selected', btn.dataset.val === String(val));
  });
}

function syncControlsFromDraft() {
  const sliders = [
    ['ZRAM_SIZE_MB', v => `${v} MB`],
    ['ART_MADVISE_MB', v => `${v} MB`],
    ['LMKD_PSI_PARTIAL_MS', v => `${v} ms`],
    ['LMKD_THRASHING_LIMIT', v => `${v}`],
    ['LMKD_SWAP_FREE_LOW_PCT', v => `${v}%`],
    ['VM_SWAPPINESS', v => `${v}`],
    ['VM_WATERMARK_SCALE_FACTOR', v => `${v}`],
    ['VM_VFS_CACHE_PRESSURE', v => `${v}`],
    ['IO_READ_AHEAD_KB', v => `${v} KB`],
    ['IO_NR_REQUESTS', v => `${v}`],
    ['GPU_DVFS_PERIOD_MS', v => `${v} ms`],
    ['DEEPDOZE_GRACE_SEC', v => `${v}s`],
  ];
  sliders.forEach(([key, fmt]) => {
    const input = $(`cfg-${key}`);
    const badge = $(`val-${key}`);
    if (input && draftConfig[key] !== undefined) {
      input.value = draftConfig[key];
      if (badge) badge.textContent = fmt(draftConfig[key]);
    }
  });

  if ($('cfg-MMD_ZRAM_SYNC')) {
    $('cfg-MMD_ZRAM_SYNC').checked = Number(draftConfig.MMD_ZRAM_SYNC) === 1;
  }
  if ($('cfg-RENDER_AUTO')) {
    $('cfg-RENDER_AUTO').checked = Number(draftConfig.RENDER_AUTO ?? 1) === 1;
  }
  if ($('cfg-ZRAM_RUNTIME_RESIZE')) {
    $('cfg-ZRAM_RUNTIME_RESIZE').checked = Number(draftConfig.ZRAM_RUNTIME_RESIZE) === 1;
  }
  if ($('cfg-ART_BOOT_PROPS')) {
    $('cfg-ART_BOOT_PROPS').checked = Number(draftConfig.ART_BOOT_PROPS) === 1;
  }
  if ($('cfg-AUTO_BOOT_DIAG')) {
    $('cfg-AUTO_BOOT_DIAG').checked = Number(draftConfig.AUTO_BOOT_DIAG) === 1;
  }
  if ($('cfg-DIAG_DAEMON_ENABLED')) {
    $('cfg-DIAG_DAEMON_ENABLED').checked = Number(draftConfig.DIAG_DAEMON_ENABLED ?? 1) === 1;
  }
  if ($('cfg-LMKD_USE_PSI')) {
    $('cfg-LMKD_USE_PSI').checked = String(draftConfig.LMKD_USE_PSI) === 'true';
  }
  if ($('cfg-MGLRU_ENABLED')) {
    $('cfg-MGLRU_ENABLED').checked = Number(draftConfig.MGLRU_ENABLED) === 1;
  }
  if ($('cfg-WATCHDOG_ENABLED')) {
    $('cfg-WATCHDOG_ENABLED').checked = Number(draftConfig.WATCHDOG_ENABLED) === 1;
  }
  if ($('cfg-DEEPDOZE_SKIP_CHARGING')) {
    $('cfg-DEEPDOZE_SKIP_CHARGING').checked = Number(draftConfig.DEEPDOZE_SKIP_CHARGING ?? 1) === 1;
  }
  if ($('cfg-DISABLE_TRACING')) {
    $('cfg-DISABLE_TRACING').checked = Number(draftConfig.DISABLE_TRACING ?? 1) === 1;
  }
  if ($('cfg-ZRAM_AUTO_COMPACT')) {
    $('cfg-ZRAM_AUTO_COMPACT').checked = Number(draftConfig.ZRAM_AUTO_COMPACT ?? 1) === 1;
  }
  if ($('cfg-CHARGING_THERMAL_GUARD')) {
    $('cfg-CHARGING_THERMAL_GUARD').checked = Number(draftConfig.CHARGING_THERMAL_GUARD ?? 1) === 1;
  }

  setChipSelection('chips-ZRAM_ALGO', draftConfig.ZRAM_ALGO);
  setChipSelection('chips-THP_MODE', draftConfig.THP_MODE);
  setChipSelection('chips-SCHED_PROFILE', draftConfig.SCHED_PROFILE);
  setChipSelection('chips-CPU_RATE_PROFILE', draftConfig.CPU_RATE_PROFILE);
  setChipSelection('chips-IO_SCHEDULER', draftConfig.IO_SCHEDULER);
  setChipSelection('chips-GPU_POWER_POLICY', draftConfig.GPU_POWER_POLICY);
  setChipSelection('chips-SF_TUNING_MODE', draftConfig.SF_TUNING_MODE);
  setChipSelection('chips-THERMAL_PROFILE', draftConfig.THERMAL_PROFILE ?? 'balanced');
  setChipSelection('chips-DEEPDOZE_MODE', draftConfig.DEEPDOZE_MODE ?? 'balanced');
  setChipSelection('chips-GHOSTGMS_MODE', draftConfig.GHOSTGMS_MODE ?? 'safe');
  setChipSelection('chips-ART_DEX2OAT_FILTER', draftConfig.ART_DEX2OAT_FILTER);
  setChipSelection('chips-RECOMPILE_SCOPE', draftConfig.RECOMPILE_SCOPE);
  setChipSelection('chips-ACTION_MODE', draftConfig.ACTION_MODE);
  setChipSelection('chips-DIAG_DAEMON_INTERVAL_SEC', draftConfig.DIAG_DAEMON_INTERVAL_SEC ?? 10);
}

function getChangedPairs() {
  const pairs = [];
  Object.keys(draftConfig).forEach(k => {
    if (String(draftConfig[k]) !== String(savedConfig[k])) {
      pairs.push(`${k}=${draftConfig[k]}`);
    }
  });
  return pairs;
}

function updateSaveDock() {
  const changed = getChangedPairs();
  const dock = $('save-dock');
  dock.classList.toggle('visible', changed.length > 0);
  if (changed.length > 0) {
    $('save-dock-text').textContent =
      currentLang === 'id' ? `${changed.length} perubahan belum disimpan` : `${changed.length} unsaved changes`;
  }
}

async function refreshWhitelist() {
  const box = $('doze-whitelist-box');
  if (!box) return;
  const res = await callCtl(['doze-whitelist-list']);
  box.textContent = (res.stdout || '').trim() || '(empty)';
  const picker = $('doze-wl-picker');
  if (picker && picker.options.length <= 1) {
    const pRes = await callCtl(['list-user-pkgs']);
    const pkgs = (pRes.stdout || '').trim().split('\n').filter(Boolean);
    pkgs.forEach(pkg => {
      const opt = document.createElement('option');
      opt.value = pkg;
      opt.textContent = pkg;
      picker.appendChild(opt);
    });
  }
}

async function refreshTelemetry() {
  const btn = $('btn-refresh');
  btn.classList.add('spinning');
  try {
    const res = await callCtl(['status-json']);
    if (res.code === 0 && res.stdout) {
      renderTelemetry(JSON.parse(res.stdout.trim()));
      await refreshWhitelist();
    } else {
      showSnackbar(res.stderr || 'Failed to read status');
    }
  } catch (err) {
    showSnackbar(`Status error: ${err.message}`);
  } finally {
    btn.classList.remove('spinning');
  }
}

async function saveAndApplyConfig() {
  const pairs = getChangedPairs();
  if (!pairs.length) return;
  const saveRes = await callCtl(['save-config', ...pairs]);
  if (saveRes.code !== 0) {
    showSnackbar(saveRes.stderr || 'Save failed');
    return;
  }
  const applyRes = await callCtl(['apply']);
  const zramChanged =
    String(draftConfig.ZRAM_SIZE_MB) !== String(savedConfig.ZRAM_SIZE_MB) ||
    String(draftConfig.ZRAM_ALGO) !== String(savedConfig.ZRAM_ALGO);
  const bootPropChanged =
    String(draftConfig.SF_TUNING_MODE) !== String(savedConfig.SF_TUNING_MODE) ||
    String(draftConfig.MMD_ZRAM_SYNC) !== String(savedConfig.MMD_ZRAM_SYNC) ||
    String(draftConfig.DISABLE_TRACING) !== String(savedConfig.DISABLE_TRACING) ||
    String(draftConfig.ART_BOOT_PROPS) !== String(savedConfig.ART_BOOT_PROPS);

  await refreshTelemetry();
  if (zramChanged && ((applyRes.stdout || '').includes('DEFERRED') || (applyRes.stdout || '').includes('SKIPPED'))) {
    showSnackbar(
      currentLang === 'id'
        ? 'Disimpan! Reboot disarankan untuk menerapkan zRAM mmd saat boot.'
        : 'Saved! Reboot recommended for boot-time mmd zRAM setup.'
    );
  } else if (bootPropChanged) {
    showSnackbar(
      currentLang === 'id'
        ? 'Disimpan & diterapkan! Reboot disarankan untuk properti boot.'
        : 'Saved & applied! Reboot recommended for boot properties.'
    );
  } else {
    showSnackbar(currentLang === 'id' ? 'Pengaturan disimpan & diterapkan' : 'Settings saved & applied');
  }
}

function runRecompileStream() {
  const modal = $('recompile-modal');
  const titleEl = $('recomp-modal-title');
  const term = $('recomp-terminal');
  const pill = $('recomp-progress-pill');
  const bar = $('recomp-progress-bar');
  const closeBtn = $('btn-close-recomp');

  const filter = draftConfig.ART_DEX2OAT_FILTER || 'speed-profile';
  const scope = draftConfig.RECOMPILE_SCOPE || 'all';
  const useReset = $('opt-recompile-reset')?.checked;

  const args = ['recompile', `--filter=${filter}`, `--scope=${scope}`];
  if (useReset) args.push('--reset');

  titleEl.textContent = `ART Recompile (${filter})`;
  term.textContent = `> caventus-ctl.sh ${args.join(' ')}\n`;
  pill.textContent = '0 / ?';
  bar.style.width = '0%';
  closeBtn.disabled = true;
  modal.classList.add('open');

  let total = 0;
  const appendLine = line => {
    if (!line) return;
    if (line.startsWith('TOTAL=')) {
      total = Number(line.slice(6)) || 0;
      pill.textContent = `0 / ${total}`;
      return;
    }
    const m = line.match(/^\[(\d+)\/(\d+)\]/);
    if (m) {
      const cur = Number(m[1]);
      const tot = Number(m[2]);
      pill.textContent = `${cur} / ${tot}`;
      bar.style.width = `${tot > 0 ? Math.round((cur / tot) * 100) : 0}%`;
    }
    term.textContent += `${line}\n`;
    term.scrollTop = term.scrollHeight;
  };

  const child = spawnCtl(args);
  child.stdout.on('data', appendLine);
  child.stderr.on('data', errLine => appendLine(`[ERR] ${errLine}`));
  child.on('exit', code => {
    closeBtn.disabled = false;
    if (code === 0) {
      bar.style.width = '100%';
      showSnackbar(currentLang === 'id' ? 'ART recompile selesai' : 'ART recompile completed');
    } else if (code === 2) {
      showSnackbar(
        currentLang === 'id'
          ? 'Ditahan Thermal Guard — tunggu HP dingin / >2 mnt pasca-boot'
          : 'Blocked by Thermal Guard — wait until cool / >2m after boot',
        true,
      );
    } else {
      showSnackbar(`Recompile exited with code ${code}`);
    }
    refreshTelemetry();
  });
  child.on('error', err => {
    closeBtn.disabled = false;
    appendLine(`[ERROR] ${err.message}`);
  });
}

function runDiagCapture(durationSec = selectedDiagDuration) {
  const modal = $('recompile-modal');
  const titleEl = $('recomp-modal-title');
  const term = $('recomp-terminal');
  const pill = $('recomp-progress-pill');
  const bar = $('recomp-progress-bar');
  const closeBtn = $('btn-close-recomp');

  const dur = String(durationSec || '15');
  const args = ['diag-capture', `--duration=${dur}`, '--interval=3', '--export=1', `--tag=webui_${dur}s`];

  titleEl.textContent = currentLang === 'id' ? `Forensic Diagnostic Capture (${dur}s)` : `Forensic Diagnostic Capture (${dur}s)`;
  term.textContent = `> caventus-ctl.sh ${args.join(' ')}\n`;
  pill.textContent = '0 / 13';
  bar.style.width = '0%';
  closeBtn.disabled = true;
  modal.classList.add('open');

  let exportPath = '';
  const appendLine = line => {
    if (!line) return;
    const st = line.match(/^STAGE=(\d+)\/(\d+)\s*(.*)$/);
    if (st) {
      const cur = Number(st[1]);
      const tot = Number(st[2]);
      pill.textContent = `${cur} / ${tot}`;
      bar.style.width = `${tot > 0 ? Math.round((cur / tot) * 100) : 0}%`;
    }
    if (line.startsWith('SAVED_EXPORT=')) {
      exportPath = line.slice(13).trim();
    }
    term.textContent += `${line}\n`;
    term.scrollTop = term.scrollHeight;
  };

  const child = spawnCtl(args);
  child.stdout.on('data', appendLine);
  child.stderr.on('data', errLine => appendLine(`[ERR] ${errLine}`));
  child.on('exit', code => {
    closeBtn.disabled = false;
    if (code === 0) {
      bar.style.width = '100%';
      pill.textContent = '13 / 13';
      showSnackbar(
        exportPath
          ? (currentLang === 'id' ? `Diekspor: ${exportPath}` : `Exported: ${exportPath}`)
          : (currentLang === 'id' ? 'Diagnostik selesai' : 'Diagnostic capture completed')
      );
      refreshDiagList();
    } else {
      showSnackbar(`Diagnostic exited with code ${code}`);
    }
  });
  child.on('error', err => {
    closeBtn.disabled = false;
    appendLine(`[ERROR] ${err.message}`);
  });
}

async function runRealtimeExport() {
  const modal = $('recompile-modal');
  const titleEl = $('recomp-modal-title');
  const term = $('recomp-terminal');
  const pill = $('recomp-progress-pill');
  const bar = $('recomp-progress-bar');
  const closeBtn = $('btn-close-recomp');

  titleEl.textContent = currentLang === 'id' ? 'Ekspor Log Realtime (Multi-Jam)' : 'Export Realtime Logs (Multi-Hour)';
  term.textContent = '> caventus-ctl.sh diag-daemon-export\n';
  pill.textContent = '...';
  bar.style.width = '40%';
  closeBtn.disabled = true;
  modal.classList.add('open');

  const res = await callCtl(['diag-daemon-export']);
  closeBtn.disabled = false;
  const out = (res.stdout || '').trim();
  const err = (res.stderr || '').trim();
  if (out) term.textContent += `${out}\n`;
  if (err) term.textContent += `[ERR] ${err}\n`;
  term.scrollTop = term.scrollHeight;

  if (res.code === 0) {
    bar.style.width = '100%';
    pill.textContent = 'OK';
    const m = out.match(/^SAVED_EXPORT=(.+)$/m) || out.match(/^SAVED_INTERNAL=(.+)$/m);
    const saved = m ? m[1].trim() : '/data/adb/caventus/realtime/';
    showSnackbar(currentLang === 'id' ? `Diekspor: ${saved}` : `Exported: ${saved}`);
    refreshDiagList();
    refreshTelemetry();
  } else {
    pill.textContent = 'ERR';
    showSnackbar(`Export exited with code ${res.code}`);
  }
}

async function viewLastDiag() {
  const modal = $('recompile-modal');
  const titleEl = $('recomp-modal-title');
  const term = $('recomp-terminal');
  const pill = $('recomp-progress-pill');
  const bar = $('recomp-progress-bar');
  const closeBtn = $('btn-close-recomp');

  titleEl.textContent = currentLang === 'id' ? 'Laporan Diagnostik Terakhir' : 'Latest Diagnostic Report';
  pill.textContent = 'tail 250';
  bar.style.width = '100%';
  closeBtn.disabled = false;
  term.textContent = 'Loading...';
  modal.classList.add('open');

  const res = await callCtl(['diag-read', '--tail=250']);
  term.textContent = res.stdout || res.stderr || 'No diagnostic logs yet.';
  term.scrollTop = term.scrollHeight;
}

async function refreshDiagList() {
  const el = $('diag-list-terminal');
  if (!el) return;
  const res = await callCtl(['diag-list']);
  const txt = (res.stdout || '').trim();
  if (!txt || txt === 'NONE|0KB') {
    el.textContent = currentLang === 'id'
      ? 'Belum ada arsip diagnostik.\nEkspor akan tersimpan di /sdcard/Download/Caventus-Logs/'
      : 'No diagnostic archives yet.\nExports will save to /sdcard/Download/Caventus-Logs/';
  } else {
    el.textContent = txt.split('\n').map(l => `• ${l.replace('|', ' — ')}`).join('\n');
  }
}

async function refreshLogs() {
  const res = await callCtl(['logs', '120']);
  $('log-terminal').textContent = res.stdout || res.stderr || 'No logs yet.';
}

function wireControls() {
  // Top bar scroll elevation
  window.addEventListener('scroll', () => {
    $('top-bar').classList.toggle('app-top-bar--scrolled', window.scrollY > 8);
  }, { passive: true });

  // Bottom nav tabs
  document.querySelectorAll('.nav-tab').forEach(tab => {
    tab.addEventListener('click', () => switchPage(tab.dataset.page));
  });
  window.addEventListener('resize', () => updateNavIndicator(true));
  $('nav-bar')?.addEventListener('transitionend', () => updateNavIndicator(true));
  if (typeof ResizeObserver === 'function' && $('nav-bar')) {
    const ro = new ResizeObserver(() => updateNavIndicator(true));
    ro.observe($('nav-bar'));
    document.querySelectorAll('.nav-tab').forEach(tab => ro.observe(tab));
  }

  // Refresh
  $('btn-refresh').addEventListener('click', refreshTelemetry);

  // Quick Actions
  $('qa-compact').addEventListener('click', async () => {
    const res = await callCtl(['compact']);
    showSnackbar(res.stdout.trim() || 'Compact complete');
    refreshTelemetry();
  });
  $('qa-recompile').addEventListener('click', runRecompileStream);
  $('qa-apply').addEventListener('click', async () => {
    await callCtl(['apply']);
    showSnackbar(currentLang === 'id' ? 'Tuning diterapkan' : 'Tuning applied');
    refreshTelemetry();
  });
  $('qa-diag')?.addEventListener('click', runRealtimeExport);
  const startRender = async (minutes) => {
    const res = await callCtl(['render-start', '--minutes', String(minutes), '--reason', 'webui']);
    showSnackbar((res.stdout || res.stderr || 'render-start').trim());
    await refreshTelemetry();
  };
  $('qa-render-30')?.addEventListener('click', () => startRender(30));
  $('render-start-30')?.addEventListener('click', () => startRender(30));
  $('render-start-120')?.addEventListener('click', () => startRender(120));
  $('render-stop')?.addEventListener('click', async () => {
    const res = await callCtl(['render-stop', '--reason', 'webui_stop']);
    showSnackbar((res.stdout || res.stderr || 'render-stop').trim());
    await refreshTelemetry();
  });
  $('cfg-RENDER_AUTO')?.addEventListener('change', e => {
    draftConfig.RENDER_AUTO = e.target.checked ? 1 : 0;
    updateSaveDock();
  });

  // Tuning Presets
  document.querySelectorAll('#preset-chips .m3-chip').forEach(btn => {
    btn.addEventListener('click', () => {
      const preset = TUNING_PRESETS[btn.dataset.preset];
      if (!preset) return;
      document.querySelectorAll('#preset-chips .m3-chip').forEach(b => b.classList.remove('selected'));
      btn.classList.add('selected');
      Object.assign(draftConfig, preset);
      syncControlsFromDraft();
      updateSaveDock();
    });
  });

  // Range sliders
  const sliderFormats = {
    ZRAM_SIZE_MB: v => `${v} MB`,
    ART_MADVISE_MB: v => `${v} MB`,
    LMKD_PSI_PARTIAL_MS: v => `${v} ms`,
    LMKD_THRASHING_LIMIT: v => `${v}`,
    LMKD_SWAP_FREE_LOW_PCT: v => `${v}%`,
    VM_SWAPPINESS: v => `${v}`,
    VM_WATERMARK_SCALE_FACTOR: v => `${v}`,
    VM_VFS_CACHE_PRESSURE: v => `${v}`,
    IO_READ_AHEAD_KB: v => `${v} KB`,
    IO_NR_REQUESTS: v => `${v}`,
    GPU_DVFS_PERIOD_MS: v => `${v} ms`,
    DEEPDOZE_GRACE_SEC: v => `${v}s`,
  };
  Object.entries(sliderFormats).forEach(([key, fmt]) => {
    const input = $(`cfg-${key}`);
    if (!input) return;
    input.addEventListener('input', () => {
      draftConfig[key] = Number(input.value);
      $(`val-${key}`).textContent = fmt(input.value);
      updateSaveDock();
    });
  });

  // Switches
  $('cfg-MMD_ZRAM_SYNC')?.addEventListener('change', e => {
    draftConfig.MMD_ZRAM_SYNC = e.target.checked ? 1 : 0;
    updateSaveDock();
  });
  $('cfg-ZRAM_RUNTIME_RESIZE')?.addEventListener('change', e => {
    draftConfig.ZRAM_RUNTIME_RESIZE = e.target.checked ? 1 : 0;
    updateSaveDock();
  });
  $('cfg-ART_BOOT_PROPS')?.addEventListener('change', e => {
    draftConfig.ART_BOOT_PROPS = e.target.checked ? 1 : 0;
    updateSaveDock();
  });
  $('cfg-AUTO_BOOT_DIAG')?.addEventListener('change', e => {
    draftConfig.AUTO_BOOT_DIAG = e.target.checked ? 1 : 0;
    updateSaveDock();
  });
  $('cfg-DIAG_DAEMON_ENABLED')?.addEventListener('change', e => {
    draftConfig.DIAG_DAEMON_ENABLED = e.target.checked ? 1 : 0;
    updateSaveDock();
  });
  $('cfg-LMKD_USE_PSI')?.addEventListener('change', e => {
    draftConfig.LMKD_USE_PSI = e.target.checked ? 'true' : 'false';
    updateSaveDock();
  });
  $('cfg-MGLRU_ENABLED')?.addEventListener('change', e => {
    draftConfig.MGLRU_ENABLED = e.target.checked ? 1 : 0;
    updateSaveDock();
  });
  $('cfg-WATCHDOG_ENABLED')?.addEventListener('change', e => {
    draftConfig.WATCHDOG_ENABLED = e.target.checked ? 1 : 0;
    updateSaveDock();
  });
  $('cfg-DEEPDOZE_SKIP_CHARGING')?.addEventListener('change', e => {
    draftConfig.DEEPDOZE_SKIP_CHARGING = e.target.checked ? 1 : 0;
    updateSaveDock();
  });
  $('cfg-DISABLE_TRACING')?.addEventListener('change', e => {
    draftConfig.DISABLE_TRACING = e.target.checked ? 1 : 0;
    updateSaveDock();
  });
  $('cfg-ZRAM_AUTO_COMPACT')?.addEventListener('change', e => {
    draftConfig.ZRAM_AUTO_COMPACT = e.target.checked ? 1 : 0;
    updateSaveDock();
  });
  $('cfg-CHARGING_THERMAL_GUARD')?.addEventListener('change', e => {
    draftConfig.CHARGING_THERMAL_GUARD = e.target.checked ? 1 : 0;
    updateSaveDock();
  });
  $('doze-wl-picker')?.addEventListener('change', e => {
    if (e.target.value && $('doze-wl-input')) {
      $('doze-wl-input').value = e.target.value;
    }
  });

  // Chip groups bound to config keys
  [
    'ZRAM_ALGO',
    'THP_MODE',
    'SCHED_PROFILE',
    'CPU_RATE_PROFILE',
    'IO_SCHEDULER',
    'GPU_POWER_POLICY',
    'SF_TUNING_MODE',
    'THERMAL_PROFILE',
    'DEEPDOZE_MODE',
    'GHOSTGMS_MODE',
    'ART_DEX2OAT_FILTER',
    'RECOMPILE_SCOPE',
    'ACTION_MODE',
    'DIAG_DAEMON_INTERVAL_SEC',
  ].forEach(key => {
    document.querySelectorAll(`#chips-${key} .m3-chip`).forEach(btn => {
      btn.addEventListener('click', () => {
        draftConfig[key] = /^\d+$/.test(btn.dataset.val) ? Number(btn.dataset.val) : btn.dataset.val;
        setChipSelection(`chips-${key}`, btn.dataset.val);
        updateSaveDock();
      });
    });
  });

  // Save Dock
  $('btn-discard').addEventListener('click', () => {
    draftConfig = { ...savedConfig };
    syncControlsFromDraft();
    updateSaveDock();
  });
  $('btn-save-apply').addEventListener('click', saveAndApplyConfig);

  // Guard daemon & DeepDoze whitelist controls
  $('btn-guard-start')?.addEventListener('click', async () => {
    const res = await callCtl(['guard-start']);
    showSnackbar((res.stdout || 'Guard started').trim());
    await refreshTelemetry();
  });
  $('btn-guard-stop')?.addEventListener('click', async () => {
    const res = await callCtl(['guard-stop']);
    showSnackbar((res.stdout || 'Guard stopped').trim());
    await refreshTelemetry();
  });
  $('btn-wl-add')?.addEventListener('click', async () => {
    const inp = $('doze-wl-input');
    const pkg = (inp?.value || '').trim();
    if (!pkg) return;
    const res = await callCtl(['doze-whitelist-add', pkg]);
    if (res.code === 0) {
      inp.value = '';
      await refreshWhitelist();
    }
    showSnackbar((res.stdout || res.stderr || pkg).trim());
  });
  $('btn-wl-remove')?.addEventListener('click', async () => {
    const inp = $('doze-wl-input');
    const pkg = (inp?.value || '').trim();
    if (!pkg) return;
    const res = await callCtl(['doze-whitelist-remove', pkg]);
    if (res.code === 0) {
      inp.value = '';
      await refreshWhitelist();
    }
    showSnackbar((res.stdout || res.stderr || pkg).trim());
  });

  // Tools
  $('btn-run-recompile').addEventListener('click', runRecompileStream);
  $('btn-export-rt')?.addEventListener('click', runRealtimeExport);
  $('btn-run-diag')?.addEventListener('click', () => runDiagCapture('0'));
  $('btn-view-diag')?.addEventListener('click', viewLastDiag);
  $('btn-clear-diag')?.addEventListener('click', async () => {
    await callCtl(['diag-clear']);
    await callCtl(['diag-daemon-clear']);
    refreshDiagList();
    refreshTelemetry();
    showSnackbar(currentLang === 'id' ? 'Arsip diagnostik dibersihkan' : 'Diagnostic archives cleared');
  });
  $('btn-refresh-logs').addEventListener('click', refreshLogs);
  $('btn-ghostgms-logs')?.addEventListener('click', async () => {
    const res = await callCtl(['ghostgms-logs', '120']);
    $('log-terminal').textContent = res.stdout || res.stderr || 'No GhostGMS logs yet.';
  });
  $('btn-clear-logs').addEventListener('click', async () => {
    await callCtl(['clear-logs']);
    refreshLogs();
    showSnackbar(currentLang === 'id' ? 'Log dibersihkan' : 'Logs cleared');
  });

  // Recompile Modal buttons
  $('btn-close-recomp').addEventListener('click', () => $('recompile-modal').classList.remove('open'));
  $('btn-copy-recomp').addEventListener('click', async () => {
    try {
      await navigator.clipboard.writeText($('recomp-terminal').textContent);
      showSnackbar(currentLang === 'id' ? 'Output disalin' : 'Output copied');
    } catch {
      showSnackbar('Clipboard unavailable');
    }
  });

  // Theme mode & accents
  const syncThemeUi = () => {
    const st = getThemeState();
    document.querySelectorAll('#theme-mode-chips .m3-chip').forEach(b => {
      b.classList.toggle('selected', b.dataset.mode === st.mode);
    });
    document.querySelectorAll('#accent-swatches .swatch-btn').forEach(b => {
      b.classList.toggle('selected', b.dataset.accent === st.accent);
    });
  };

  const swGrid = $('accent-swatches');
  Object.entries(ACCENT_SWATCHES).forEach(([name, hex]) => {
    const b = document.createElement('button');
    b.type = 'button';
    b.className = 'swatch-btn';
    b.dataset.accent = name;
    b.style.background = hex;
    b.title = name;
    b.addEventListener('click', () => {
      applyTheme(getThemeState().mode, name);
      syncThemeUi();
    });
    swGrid.appendChild(b);
  });

  document.querySelectorAll('#theme-mode-chips .m3-chip').forEach(btn => {
    btn.addEventListener('click', () => {
      applyTheme(btn.dataset.mode, getThemeState().accent);
      syncThemeUi();
    });
  });
  syncThemeUi();

  // Language
  document.querySelectorAll('#lang-chips .m3-chip').forEach(btn => {
    btn.addEventListener('click', () => applyLanguage(btn.dataset.lang));
  });

  // Reset defaults
  $('btn-reset-defaults').addEventListener('click', async () => {
    await callCtl(['reset-defaults']);
    await refreshTelemetry();
    showSnackbar(currentLang === 'id' ? 'Konfigurasi direset ke default' : 'Reset to defaults');
  });
}

document.addEventListener('DOMContentLoaded', async () => {
  initTheme();
  applyLanguage(currentLang);
  wireControls();
  requestAnimationFrame(() => updateNavIndicator(true));
  if (document.fonts?.ready) {
    document.fonts.ready.then(() => updateNavIndicator(true)).catch(() => {});
  }
  await refreshTelemetry();
  requestAnimationFrame(() => updateNavIndicator(true));
});
