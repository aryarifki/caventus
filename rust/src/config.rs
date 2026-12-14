use std::fs;
use std::path::Path;

#[derive(Clone, Debug)]
pub struct CaventusConfig {
    pub config_schema_version: u32,
    pub zram_size_mb: u32,
    pub zram_algo: String,
    pub mmd_zram_sync: u32,
    pub zram_runtime_resize: u32,
    pub swapoff_headroom_pct: u32,
    pub vm_swappiness: u32,
    pub vm_vfs_cache_pressure: u32,
    pub vm_watermark_scale_factor: u32,
    pub vm_dirty_background_ratio: u32,
    pub vm_dirty_ratio: u32,
    pub vm_page_cluster: u32,
    pub vm_stat_interval: u32,
    pub mglru_enabled: u32,
    pub mglru_min_ttl_ms: u32,
    pub thp_mode: String,
    pub sched_profile: String,
    pub cpu_rate_profile: String,
    pub io_scheduler: String,
    pub io_read_ahead_kb: u32,
    pub io_nr_requests: u32,
    pub gpu_power_policy: String,
    pub gpu_dvfs_period_ms: u32,
    pub sf_tuning_mode: String,
    pub watchdog_enabled: u32,
    pub thermal_profile: String,
    pub deepdoze_mode: String,
    pub deepdoze_grace_sec: u64,
    pub deepdoze_skip_charging: u32,
    pub disable_tracing: u32,
    pub ghostgms_mode: String,
    pub zram_auto_compact: u32,
    pub charging_thermal_guard: u32,
    pub art_dex2oat_filter: String,
    pub art_madvise_mb: u32,
    pub art_boot_props: u32,
    pub lmkd_use_psi: String,
    pub lmkd_psi_partial_ms: u32,
    pub lmkd_psi_complete_ms: u32,
    pub lmkd_thrashing_limit: u32,
    pub lmkd_thrashing_decay: u32,
    pub lmkd_swap_free_low_pct: u32,
    pub lmkd_swap_util_max: u32,
    pub lmkd_kill_heaviest: String,
    pub lmkd_kill_timeout_ms: u32,
    pub lmkd_downgrade_pressure: u32,
    pub auto_boot_diag: u32,
    pub diag_daemon_enabled: u32,
    pub diag_daemon_interval_sec: u64,
    pub diag_daemon_max_mb: u64,
    pub action_mode: String,
    pub recompile_scope: String,
}

impl Default for CaventusConfig {
    fn default() -> Self {
        Self {
            config_schema_version: 7,
            zram_size_mb: 6144,
            zram_algo: "lz77eh".to_string(),
            mmd_zram_sync: 1,
            zram_runtime_resize: 0,
            swapoff_headroom_pct: 80,
            vm_swappiness: 60,
            vm_vfs_cache_pressure: 100,
            vm_watermark_scale_factor: 50,
            vm_dirty_background_ratio: 10,
            vm_dirty_ratio: 20,
            vm_page_cluster: 0,
            vm_stat_interval: 10,
            mglru_enabled: 1,
            mglru_min_ttl_ms: 1000,
            thp_mode: "never".to_string(),
            sched_profile: "stock".to_string(),
            cpu_rate_profile: "stock".to_string(),
            io_scheduler: "mq-deadline".to_string(),
            io_read_ahead_kb: 256,
            io_nr_requests: 128,
            gpu_power_policy: "adaptive".to_string(),
            gpu_dvfs_period_ms: 20,
            sf_tuning_mode: "off".to_string(),
            watchdog_enabled: 0,
            thermal_profile: "balanced".to_string(),
            deepdoze_mode: "balanced".to_string(),
            deepdoze_grace_sec: 45,
            deepdoze_skip_charging: 1,
            disable_tracing: 1,
            ghostgms_mode: "safe".to_string(),
            zram_auto_compact: 1,
            charging_thermal_guard: 1,
            art_dex2oat_filter: "speed-profile".to_string(),
            art_madvise_mb: 64,
            art_boot_props: 0,
            lmkd_use_psi: "true".to_string(),
            lmkd_psi_partial_ms: 70,
            lmkd_psi_complete_ms: 500,
            lmkd_thrashing_limit: 35,
            lmkd_thrashing_decay: 10,
            lmkd_swap_free_low_pct: 20,
            lmkd_swap_util_max: 90,
            lmkd_kill_heaviest: "true".to_string(),
            lmkd_kill_timeout_ms: 150,
            lmkd_downgrade_pressure: 80,
            auto_boot_diag: 1,
            diag_daemon_enabled: 1,
            diag_daemon_interval_sec: 10,
            diag_daemon_max_mb: 15,
            action_mode: "both".to_string(),
            recompile_scope: "all".to_string(),
        }
    }
}

fn in_range_u32(v: &str, lo: u32, hi: u32) -> Option<u32> {
    let n = v.parse::<u32>().ok()?;
    if n >= lo && n <= hi {
        Some(n)
    } else {
        None
    }
}

fn in_range_u64(v: &str, lo: u64, hi: u64) -> Option<u64> {
    let n = v.parse::<u64>().ok()?;
    if n >= lo && n <= hi {
        Some(n)
    } else {
        None
    }
}

impl CaventusConfig {
    pub fn load(path: &Path) -> Self {
        let mut cfg = Self::default();
        let Ok(content) = fs::read_to_string(path) else {
            return cfg;
        };
        for raw in content.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            match k.trim() {
                "CONFIG_SCHEMA_VERSION" => if let Some(n) = in_range_u32(v, 1, 100) { cfg.config_schema_version = n; },
                "ZRAM_SIZE_MB" => if let Some(n) = in_range_u32(v, 512, 8192) { cfg.zram_size_mb = n; },
                "ZRAM_ALGO" => if matches!(v, "zstd" | "lz4" | "lzo-rle" | "lzo" | "lz77eh") { cfg.zram_algo = v.to_string(); },
                "MMD_ZRAM_SYNC" => if matches!(v, "0" | "1") { cfg.mmd_zram_sync = v.parse().unwrap_or(1); },
                "ZRAM_RUNTIME_RESIZE" => if matches!(v, "0" | "1") { cfg.zram_runtime_resize = v.parse().unwrap_or(0); },
                "SWAPOFF_HEADROOM_PCT" => if let Some(n) = in_range_u32(v, 20, 95) { cfg.swapoff_headroom_pct = n; },
                "VM_SWAPPINESS" => if let Some(n) = in_range_u32(v, 1, 200) { cfg.vm_swappiness = n; },
                "VM_VFS_CACHE_PRESSURE" => if let Some(n) = in_range_u32(v, 10, 500) { cfg.vm_vfs_cache_pressure = n; },
                "VM_WATERMARK_SCALE_FACTOR" => if let Some(n) = in_range_u32(v, 10, 500) { cfg.vm_watermark_scale_factor = n; },
                "VM_DIRTY_BACKGROUND_RATIO" => if let Some(n) = in_range_u32(v, 1, 50) { cfg.vm_dirty_background_ratio = n; },
                "VM_DIRTY_RATIO" => if let Some(n) = in_range_u32(v, 5, 80) { cfg.vm_dirty_ratio = n; },
                "VM_PAGE_CLUSTER" => if let Some(n) = in_range_u32(v, 0, 4) { cfg.vm_page_cluster = n; },
                "VM_STAT_INTERVAL" => if let Some(n) = in_range_u32(v, 1, 60) { cfg.vm_stat_interval = n; },
                "MGLRU_ENABLED" => if matches!(v, "0" | "1") { cfg.mglru_enabled = v.parse().unwrap_or(1); },
                "MGLRU_MIN_TTL_MS" => if let Some(n) = in_range_u32(v, 0, 10000) { cfg.mglru_min_ttl_ms = n; },
                "THP_MODE" => if matches!(v, "never" | "madvise" | "always") { cfg.thp_mode = v.to_string(); },
                "SCHED_PROFILE" => if matches!(v, "stock" | "balanced" | "ptune") { cfg.sched_profile = v.to_string(); },
                "CPU_RATE_PROFILE" => if matches!(v, "stock" | "responsive" | "ptune") { cfg.cpu_rate_profile = v.to_string(); },
                "IO_SCHEDULER" => if matches!(v, "mq-deadline" | "kyber" | "bfq" | "none") { cfg.io_scheduler = v.to_string(); },
                "IO_READ_AHEAD_KB" => if let Some(n) = in_range_u32(v, 0, 1024) { cfg.io_read_ahead_kb = n; },
                "IO_NR_REQUESTS" => if let Some(n) = in_range_u32(v, 64, 512) { cfg.io_nr_requests = n; },
                "GPU_POWER_POLICY" => if matches!(v, "adaptive" | "coarse_demand" | "always_on") { cfg.gpu_power_policy = v.to_string(); },
                "GPU_DVFS_PERIOD_MS" => if let Some(n) = in_range_u32(v, 10, 50) { cfg.gpu_dvfs_period_ms = n; },
                "SF_TUNING_MODE" => if matches!(v, "off" | "ram_safe" | "ptune") { cfg.sf_tuning_mode = v.to_string(); },
                "WATCHDOG_ENABLED" => if matches!(v, "0" | "1") { cfg.watchdog_enabled = v.parse().unwrap_or(0); },
                "THERMAL_PROFILE" => if matches!(v, "off" | "balanced" | "cool" | "performance") { cfg.thermal_profile = v.to_string(); },
                "DEEPDOZE_MODE" => if matches!(v, "off" | "gentle" | "balanced" | "aggressive") { cfg.deepdoze_mode = v.to_string(); },
                "DEEPDOZE_GRACE_SEC" => if let Some(n) = in_range_u64(v, 10, 600) { cfg.deepdoze_grace_sec = n; },
                "DEEPDOZE_SKIP_CHARGING" => if matches!(v, "0" | "1") { cfg.deepdoze_skip_charging = v.parse().unwrap_or(1); },
                "DISABLE_TRACING" => if matches!(v, "0" | "1") { cfg.disable_tracing = v.parse().unwrap_or(1); },
                "GHOSTGMS_MODE" => if matches!(v, "off" | "safe" | "aggressive") { cfg.ghostgms_mode = v.to_string(); },
                "ZRAM_AUTO_COMPACT" => if matches!(v, "0" | "1") { cfg.zram_auto_compact = v.parse().unwrap_or(1); },
                "CHARGING_THERMAL_GUARD" => if matches!(v, "0" | "1") { cfg.charging_thermal_guard = v.parse().unwrap_or(1); },
                "ART_DEX2OAT_FILTER" => if matches!(v, "speed-profile" | "speed" | "quicken" | "verify" | "everything") { cfg.art_dex2oat_filter = v.to_string(); },
                "ART_MADVISE_MB" => if let Some(n) = in_range_u32(v, 8, 256) { cfg.art_madvise_mb = n; },
                "ART_BOOT_PROPS" => if matches!(v, "0" | "1") { cfg.art_boot_props = v.parse().unwrap_or(0); },
                "LMKD_USE_PSI" => if matches!(v, "true" | "false") { cfg.lmkd_use_psi = v.to_string(); },
                "LMKD_PSI_PARTIAL_MS" => if let Some(n) = in_range_u32(v, 20, 500) { cfg.lmkd_psi_partial_ms = n; },
                "LMKD_PSI_COMPLETE_MS" => if let Some(n) = in_range_u32(v, 100, 2000) { cfg.lmkd_psi_complete_ms = n; },
                "LMKD_THRASHING_LIMIT" => if let Some(n) = in_range_u32(v, 10, 200) { cfg.lmkd_thrashing_limit = n; },
                "LMKD_THRASHING_DECAY" => if let Some(n) = in_range_u32(v, 1, 100) { cfg.lmkd_thrashing_decay = n; },
                "LMKD_SWAP_FREE_LOW_PCT" => if let Some(n) = in_range_u32(v, 5, 50) { cfg.lmkd_swap_free_low_pct = n; },
                "LMKD_SWAP_UTIL_MAX" => if let Some(n) = in_range_u32(v, 50, 100) { cfg.lmkd_swap_util_max = n; },
                "LMKD_KILL_HEAVIEST" => if matches!(v, "true" | "false") { cfg.lmkd_kill_heaviest = v.to_string(); },
                "LMKD_KILL_TIMEOUT_MS" => if let Some(n) = in_range_u32(v, 20, 1000) { cfg.lmkd_kill_timeout_ms = n; },
                "LMKD_DOWNGRADE_PRESSURE" => if let Some(n) = in_range_u32(v, 10, 100) { cfg.lmkd_downgrade_pressure = n; },
                "AUTO_BOOT_DIAG" => if matches!(v, "0" | "1") { cfg.auto_boot_diag = v.parse().unwrap_or(1); },
                "DIAG_DAEMON_ENABLED" => if matches!(v, "0" | "1") { cfg.diag_daemon_enabled = v.parse().unwrap_or(1); },
                "DIAG_DAEMON_INTERVAL_SEC" => if let Some(n) = in_range_u64(v, 5, 60) { cfg.diag_daemon_interval_sec = n; },
                "DIAG_DAEMON_MAX_MB" => if let Some(n) = in_range_u64(v, 2, 100) { cfg.diag_daemon_max_mb = n; },
                "ACTION_MODE" => if matches!(v, "both" | "recompile" | "compact" | "diag") { cfg.action_mode = v.to_string(); },
                "RECOMPILE_SCOPE" => if matches!(v, "all" | "third_party") { cfg.recompile_scope = v.to_string(); },
                _ => {}
            }
        }
        cfg
    }
}
