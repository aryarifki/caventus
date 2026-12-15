use crate::config::CaventusConfig;
use crate::diag::diag_daemon_status_line;
use crate::ghostgms::ghostgms_status_line;
use crate::guard::guard_status_line;
use crate::render;
use crate::sysfs::{extract_bracketed, read_meminfo, read_top_swap_procs, read_zram_mm_stat};
use crate::util::{env_or, is_pid_matching, json_escape, moddir, read_first_line, read_trimmed, run_cmd_output};
use std::path::{Path, PathBuf};

fn getprop(key: &str) -> String {
    run_cmd_output("getprop", &[key])
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default()
}

fn pid_running(path: &Path, needles: &[&str]) -> bool {
    read_trimmed(path)
        .and_then(|s| s.parse::<u32>().ok())
        .map(|pid| is_pid_matching(pid, needles))
        .unwrap_or(false)
}

fn read_module_version() -> String {
    let prop_path = moddir().join("module.prop");
    if let Ok(content) = std::fs::read_to_string(&prop_path) {
        for line in content.lines() {
            if let Some(rest) = line.strip_prefix("version=") {
                let v = rest.trim();
                if !v.is_empty() {
                    return v.to_string();
                }
            }
        }
    }
    format!("v{}", env!("CARGO_PKG_VERSION"))
}

fn cmd_status_json() -> i32 {
    let cfg_path = PathBuf::from(env_or("CAVENTUS_CONFIG_ENV", "/data/adb/caventus/config.env"));
    let cfg = CaventusConfig::load(&cfg_path);

    let dev = {
        let d = getprop("ro.product.device");
        if d.is_empty() { "oriole".to_string() } else { d }
    };
    let and = {
        let a = getprop("ro.build.version.release");
        if a.is_empty() { "17".to_string() } else { a }
    };
    let bld = {
        let b = getprop("ro.build.display.id");
        if b.is_empty() { "unknown".to_string() } else { b }
    };
    let kern = run_cmd_output("uname", &["-r"])
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "unknown".to_string());
    let up = run_cmd_output("uptime", &[])
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "unknown".to_string());

    let mi = read_meminfo();
    let zsize: u64 = read_trimmed(Path::new("/sys/block/zram0/disksize"))
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let zalgos = read_first_line(Path::new("/sys/block/zram0/comp_algorithm"));
    let zactive = extract_bracketed(Path::new("/sys/block/zram0/comp_algorithm"));
    let zbdev = read_trimmed(Path::new("/sys/block/zram0/backing_dev")).unwrap_or_else(|| "none".to_string());
    let (zorig, zcompr, zmem) = read_zram_mm_stat();

    let v_swap = read_first_line(Path::new("/proc/sys/vm/swappiness"));
    let v_vfs = read_first_line(Path::new("/proc/sys/vm/vfs_cache_pressure"));
    let v_wm = read_first_line(Path::new("/proc/sys/vm/watermark_scale_factor"));
    let v_dbr = read_first_line(Path::new("/proc/sys/vm/dirty_background_ratio"));
    let v_dr = read_first_line(Path::new("/proc/sys/vm/dirty_ratio"));
    let v_pc = read_first_line(Path::new("/proc/sys/vm/page-cluster"));
    let mglru_en = read_first_line(Path::new("/sys/kernel/mm/lru_gen/enabled"));
    let mglru_ttl = read_first_line(Path::new("/sys/kernel/mm/lru_gen/min_ttl_ms"));

    let thp_en = extract_bracketed(Path::new("/sys/kernel/mm/transparent_hugepage/enabled"));
    let thp_shmem = extract_bracketed(Path::new("/sys/kernel/mm/transparent_hugepage/shmem_enabled"));

    let vs_lat = read_first_line(Path::new("/proc/vendor_sched/latency_ns"));
    let vs_ramp = read_first_line(Path::new("/proc/vendor_sched/adpf_rampup_multiplier"));
    let vs_ta_min = read_first_line(Path::new("/proc/vendor_sched/groups/ta/uclamp_min"));
    let vs_bg_max = read_first_line(Path::new("/proc/vendor_sched/groups/bg/uclamp_max"));

    let cpu_p0_up = read_first_line(Path::new("/sys/devices/system/cpu/cpufreq/policy0/sched_pixel/up_rate_limit_us"));
    let cpu_p0_dn = read_first_line(Path::new("/sys/devices/system/cpu/cpufreq/policy0/sched_pixel/down_rate_limit_us"));
    let cpu_p0_resp = read_first_line(Path::new("/sys/devices/system/cpu/cpufreq/policy0/sched_pixel/response_time_ms"));

    let io_sched = extract_bracketed(Path::new("/sys/block/sda/queue/scheduler"));
    let io_ra = read_first_line(Path::new("/sys/block/sda/queue/read_ahead_kb"));
    let io_nr = read_first_line(Path::new("/sys/block/sda/queue/nr_requests"));

    let gpu_pp = extract_bracketed(Path::new("/sys/devices/platform/1c500000.mali/power_policy"));
    let gpu_gov = read_first_line(Path::new("/sys/devices/platform/1c500000.mali/devfreq/1c500000.mali/governor"));
    let gpu_dvfs = read_first_line(Path::new("/sys/devices/platform/1c500000.mali/dvfs_period"));
    let gpu_min = read_first_line(Path::new("/sys/devices/platform/1c500000.mali/scaling_min_freq"));
    let gpu_max = read_first_line(Path::new("/sys/devices/platform/1c500000.mali/scaling_max_freq"));

    let sf_clear = getprop("ro.surface_flinger.clear_slots_with_set_layer_buffer");
    let sf_bufs = getprop("ro.surface_flinger.max_frame_buffer_acquired_buffers");

    let l_psi = getprop("ro.lmk.use_psi");
    let l_part = getprop("ro.lmk.psi_partial_stall_ms");
    let l_comp = getprop("ro.lmk.psi_complete_stall_ms");
    let l_thr = getprop("ro.lmk.thrashing_limit");
    let l_slow = getprop("ro.lmk.swap_free_low_percentage");
    let l_smax = getprop("ro.lmk.swap_util_max");

    let a_flt = getprop("dalvik.vm.dex2oat-filter");
    let a_img = getprop("dalvik.vm.image-dex2oat-filter");
    let a_mad = getprop("dalvik.vm.madvise.odexfile.size");

    let recomp_run = pid_running(
        Path::new(&env_or("CAVENTUS_LOCK_FILE", "/data/adb/caventus/recompile.lock")),
        &["caventus"],
    );
    let wd_run = pid_running(
        Path::new(&env_or("CAVENTUS_WATCHDOG_PID_FILE", "/data/adb/caventus/watchdog.pid")),
        &["caventus"],
    );

    let dd_raw = diag_daemon_status_line();
    let dd: Vec<&str> = dd_raw.split('|').collect();
    let dd_run = dd.first().copied() == Some("running");
    let dd_pid: u32 = dd.get(1).and_then(|s| s.parse().ok()).unwrap_or(0);
    let dd_samples: u64 = dd.get(2).and_then(|s| s.parse().ok()).unwrap_or(0);
    let dd_anom: u64 = dd.get(3).and_then(|s| s.parse().ok()).unwrap_or(0);
    let dd_sz: u64 = dd.get(4).and_then(|s| s.parse().ok()).unwrap_or(0);
    let dd_iv: u64 = dd.get(5).and_then(|s| s.parse().ok()).unwrap_or(10);
    let dd_ts = dd.get(6).copied().unwrap_or("never");
    let dd_flags = dd.get(7).copied().unwrap_or("OK");

    let gd_raw = guard_status_line();
    let gd: Vec<&str> = gd_raw.split('|').collect();
    let gd_run = gd.first().copied() == Some("running");
    let gd_pid: u32 = gd.get(1).and_then(|s| s.parse().ok()).unwrap_or(0);
    let gd_tp = gd.get(2).copied().unwrap_or(&cfg.thermal_profile);
    let gd_dm = gd.get(3).copied().unwrap_or(&cfg.deepdoze_mode);
    let gd_scr = gd.get(4).copied().unwrap_or("on");
    let gd_tz = gd.get(5).copied().unwrap_or("OFF");
    let gd_ds = gd.get(6).copied().unwrap_or("ACTIVE");
    let gd_vsk = gd.get(7).copied().unwrap_or("0.0");
    let gd_qc = gd.get(8).copied().unwrap_or("0.0");
    let gd_bma = gd.get(9).copied().unwrap_or("0");
    let gd_bpct = gd.get(10).copied().unwrap_or("0");
    let gd_savg = gd.get(11).copied().unwrap_or("0");
    let gd_smin = gd.get(12).copied().unwrap_or("0");
    let gd_smax = gd.get(13).copied().unwrap_or("0");
    let gd_dcyc: u64 = gd.get(14).and_then(|s| s.parse().ok()).unwrap_or(0);
    let gd_rcnt: u64 = gd.get(15).and_then(|s| s.parse().ok()).unwrap_or(0);
    let gd_bgu: u64 = gd.get(16).and_then(|s| s.parse().ok()).unwrap_or(512);
    let gd_p6l: u64 = gd.get(17).and_then(|s| s.parse().ok()).unwrap_or(2507);
    let gd_gpul: u64 = gd.get(18).and_then(|s| s.parse().ok()).unwrap_or(848);
    let gd_le = gd.get(19).copied().unwrap_or("-");
    let gd_ltw = gd.get(20).copied().unwrap_or("");
    let gd_lsok: u64 = gd.get(21).and_then(|s| s.parse().ok()).unwrap_or(0);
    let gd_lsfl: u64 = gd.get(22).and_then(|s| s.parse().ok()).unwrap_or(0);

    let top_swap_app = read_top_swap_procs(1)
        .into_iter()
        .next()
        .map(|(sw_kb, _, _, nm)| format!("{} ({} MB)", nm, sw_kb / 1024))
        .unwrap_or_default();

    let gg_raw = ghostgms_status_line();
    let gg: Vec<&str> = gg_raw.split('|').collect();
    let gg_mode = gg.first().copied().unwrap_or("off");
    let gg_dis: u64 = gg.get(1).and_then(|s| s.parse().ok()).unwrap_or(0);
    let gg_fail: u64 = gg.get(2).and_then(|s| s.parse().ok()).unwrap_or(0);
    let gg_tot: u64 = gg.get(3).and_then(|s| s.parse().ok()).unwrap_or(0);
    let gg_ts = gg.get(4).copied().unwrap_or("never");
    let gg_la = gg.get(5).copied().unwrap_or("none");

    let mod_ver = read_module_version();

    println!(
        "{{\"version\":\"{}\",\"device\":\"{}\",\"android\":\"{}\",\"build\":\"{}\",\"kernel\":\"{}\",\"uptime\":\"{}\",\
        \"ram\":{{\"total_kb\":{},\"free_kb\":{},\"available_kb\":{},\"cached_kb\":{},\"swap_total_kb\":{},\"swap_free_kb\":{},\"swap_used_kb\":{}}},\
        \"zram\":{{\"disksize_bytes\":{},\"active_algo\":\"{}\",\"avail_algos\":\"{}\",\"backing_dev\":\"{}\",\"orig_data_bytes\":{},\"compr_data_bytes\":{},\"mem_used_bytes\":{},\"top_swap_app\":\"{}\"}},\
        \"vm\":{{\"swappiness\":\"{}\",\"vfs_cache_pressure\":\"{}\",\"watermark_scale_factor\":\"{}\",\"dirty_background_ratio\":\"{}\",\"dirty_ratio\":\"{}\",\"page_cluster\":\"{}\",\"mglru_enabled\":\"{}\",\"mglru_min_ttl_ms\":\"{}\"}},\
        \"thp\":{{\"enabled\":\"{}\",\"shmem_enabled\":\"{}\"}},\
        \"sched\":{{\"profile\":\"{}\",\"latency_ns\":\"{}\",\"adpf_rampup\":\"{}\",\"ta_uclamp_min\":\"{}\",\"bg_uclamp_max\":\"{}\"}},\
        \"cpufreq\":{{\"profile\":\"{}\",\"p0_up_us\":\"{}\",\"p0_down_us\":\"{}\",\"p0_resp_ms\":\"{}\"}},\
        \"io\":{{\"scheduler\":\"{}\",\"read_ahead_kb\":\"{}\",\"nr_requests\":\"{}\"}},\
        \"gpu\":{{\"power_policy\":\"{}\",\"governor\":\"{}\",\"dvfs_period_ms\":\"{}\",\"min_freq\":\"{}\",\"max_freq\":\"{}\"}},\
        \"sf\":{{\"mode\":\"{}\",\"clear_slots\":\"{}\",\"max_fb_buffers\":\"{}\"}},\
        \"lmkd\":{{\"use_psi\":\"{}\",\"psi_partial_ms\":\"{}\",\"psi_complete_ms\":\"{}\",\"thrashing_limit\":\"{}\",\"swap_free_low_pct\":\"{}\",\"swap_util_max\":\"{}\"}},\
        \"art\":{{\"dex2oat_filter\":\"{}\",\"image_filter\":\"{}\",\"madvise_odex_bytes\":\"{}\"}},\
        \"recompile_running\":{},\"watchdog_running\":{},\
        \"diag_daemon\":{{\"running\":{},\"pid\":{},\"samples\":{},\"anomalies\":{},\"size_kb\":{},\"interval_s\":{},\"last_ts\":\"{}\",\"last_flags\":\"{}\"}},\
        \"guard\":{{\"running\":{},\"pid\":{},\"thermal_profile\":\"{}\",\"doze_mode\":\"{}\",\"screen\":\"{}\",\"thermal_zone\":\"{}\",\"doze_state\":\"{}\",\"vskin_c\":\"{}\",\"quiet_c\":\"{}\",\"batt_ma\":\"{}\",\"batt_pct\":\"{}\",\"standby_ma_avg\":\"{}\",\"standby_ma_min\":\"{}\",\"standby_ma_max\":\"{}\",\"doze_cycles\":{},\"restricted_cnt\":{},\"bg_uclamp\":{},\"p6_lim_mhz\":{},\"gpu_max_mhz\":{},\"last_event\":\"{}\",\"last_top_wake\":\"{}\",\"last_susp_ok\":{},\"last_susp_fail\":{}}},\
        \"render\":{},\
        \"ghostgms\":{{\"mode\":\"{}\",\"disabled_cnt\":{},\"failed_cnt\":{},\"total_cnt\":{},\"applied_ts\":\"{}\",\"last_action\":\"{}\"}},\
        \"config\":{{\"CONFIG_SCHEMA_VERSION\":{},\"ZRAM_SIZE_MB\":{},\"ZRAM_ALGO\":\"{}\",\"MMD_ZRAM_SYNC\":{},\"ZRAM_RUNTIME_RESIZE\":{},\"SWAPOFF_HEADROOM_PCT\":{},\"VM_SWAPPINESS\":{},\"VM_VFS_CACHE_PRESSURE\":{},\"VM_WATERMARK_SCALE_FACTOR\":{},\"VM_DIRTY_BACKGROUND_RATIO\":{},\"VM_DIRTY_RATIO\":{},\"VM_PAGE_CLUSTER\":{},\"VM_STAT_INTERVAL\":{},\"MGLRU_ENABLED\":{},\"MGLRU_MIN_TTL_MS\":{},\"THP_MODE\":\"{}\",\"SCHED_PROFILE\":\"{}\",\"CPU_RATE_PROFILE\":\"{}\",\"IO_SCHEDULER\":\"{}\",\"IO_READ_AHEAD_KB\":{},\"IO_NR_REQUESTS\":{},\"GPU_POWER_POLICY\":\"{}\",\"GPU_DVFS_PERIOD_MS\":{},\"SF_TUNING_MODE\":\"{}\",\"WATCHDOG_ENABLED\":{},\"THERMAL_PROFILE\":\"{}\",\"DEEPDOZE_MODE\":\"{}\",\"DEEPDOZE_GRACE_SEC\":{},\"DEEPDOZE_SKIP_CHARGING\":{},\"DISABLE_TRACING\":{},\"GHOSTGMS_MODE\":\"{}\",\"ZRAM_AUTO_COMPACT\":{},\"CHARGING_THERMAL_GUARD\":{},\"ART_DEX2OAT_FILTER\":\"{}\",\"ART_MADVISE_MB\":{},\"ART_BOOT_PROPS\":{},\"LMKD_USE_PSI\":\"{}\",\"LMKD_PSI_PARTIAL_MS\":{},\"LMKD_PSI_COMPLETE_MS\":{},\"LMKD_THRASHING_LIMIT\":{},\"LMKD_THRASHING_DECAY\":{},\"LMKD_SWAP_FREE_LOW_PCT\":{},\"LMKD_SWAP_UTIL_MAX\":{},\"LMKD_KILL_HEAVIEST\":\"{}\",\"LMKD_KILL_TIMEOUT_MS\":{},\"LMKD_DOWNGRADE_PRESSURE\":{},\"AUTO_BOOT_DIAG\":{},\"DIAG_DAEMON_ENABLED\":{},\"DIAG_DAEMON_INTERVAL_SEC\":{},\"DIAG_DAEMON_MAX_MB\":{},\"ACTION_MODE\":\"{}\",\"RECOMPILE_SCOPE\":\"{}\",\
        \"RENDER_ENABLED\":{},\"RENDER_AUTO\":{},\"RENDER_DETECT_INTERVAL_SEC\":{},\"RENDER_DETECT_HITS\":{},\
        \"RENDER_IDLE_SEC\":{},\"RENDER_MAX_MIN\":{},\"RENDER_CPU_THRESHOLD\":{},\"RENDER_UCLAMP_MIN\":{},\
        \"RENDER_P6_MHZ\":{},\"RENDER_P4_MHZ\":{},\"RENDER_P0_MHZ\":{},\"RENDER_STEP_PCT\":{},\
        \"RENDER_GPU_FLOOR\":{},\"RENDER_GPU_MAX\":{},\"RENDER_WORKERS\":{},\"RENDER_OOM_ADJ\":{},\
        \"RENDER_MEMLOW_MB\":{},\"RENDER_DIAG_INTERVAL_SEC\":{},\"RENDER_HARD_BATT_C\":{},\
        \"RENDER_HARD_VSKIN_C\":{},\"RENDER_HARD_BIG_C\":{},\"RENDER_CGROUP_MATCH\":\"{}\",\
        \"RENDER_BIN_EXTRA\":\"{}\",\"RENDER_AFFINITY\":\"{}\",\"RENDER_AFFINITY_CRITICAL\":\"{}\",\
        \"THERMAL_FREQ_ENFORCE\":\"{}\"}}}}",
        json_escape(&mod_ver), json_escape(&dev), json_escape(&and), json_escape(&bld), json_escape(&kern), json_escape(&up),
        mi.total_kb, mi.free_kb, mi.avail_kb, mi.cached_kb, mi.swap_total_kb, mi.swap_free_kb, mi.swap_used_kb(),
        zsize, json_escape(&zactive), json_escape(&zalgos), json_escape(&zbdev), zorig, zcompr, zmem, json_escape(&top_swap_app),
        json_escape(&v_swap), json_escape(&v_vfs), json_escape(&v_wm), json_escape(&v_dbr), json_escape(&v_dr), json_escape(&v_pc), json_escape(&mglru_en), json_escape(&mglru_ttl),
        json_escape(&thp_en), json_escape(&thp_shmem),
        json_escape(&cfg.sched_profile), json_escape(&vs_lat), json_escape(&vs_ramp), json_escape(&vs_ta_min), json_escape(&vs_bg_max),
        json_escape(&cfg.cpu_rate_profile), json_escape(&cpu_p0_up), json_escape(&cpu_p0_dn), json_escape(&cpu_p0_resp),
        json_escape(&io_sched), json_escape(&io_ra), json_escape(&io_nr),
        json_escape(&gpu_pp), json_escape(&gpu_gov), json_escape(&gpu_dvfs), json_escape(&gpu_min), json_escape(&gpu_max),
        json_escape(&cfg.sf_tuning_mode), json_escape(&sf_clear), json_escape(&sf_bufs),
        json_escape(&l_psi), json_escape(&l_part), json_escape(&l_comp), json_escape(&l_thr), json_escape(&l_slow), json_escape(&l_smax),
        json_escape(&a_flt), json_escape(&a_img), json_escape(&a_mad),
        recomp_run, wd_run,
        dd_run, dd_pid, dd_samples, dd_anom, dd_sz, dd_iv, json_escape(dd_ts), json_escape(dd_flags),
        gd_run, gd_pid, json_escape(gd_tp), json_escape(gd_dm), json_escape(gd_scr), json_escape(gd_tz), json_escape(gd_ds), json_escape(gd_vsk), json_escape(gd_qc), json_escape(gd_bma), json_escape(gd_bpct), json_escape(gd_savg), json_escape(gd_smin), json_escape(gd_smax), gd_dcyc, gd_rcnt, gd_bgu, gd_p6l, gd_gpul, json_escape(gd_le), json_escape(gd_ltw), gd_lsok, gd_lsfl,
        render::status_json_field(),
        json_escape(gg_mode), gg_dis, gg_fail, gg_tot, json_escape(gg_ts), json_escape(gg_la),
        cfg.config_schema_version, cfg.zram_size_mb, json_escape(&cfg.zram_algo), cfg.mmd_zram_sync, cfg.zram_runtime_resize, cfg.swapoff_headroom_pct,
        cfg.vm_swappiness, cfg.vm_vfs_cache_pressure, cfg.vm_watermark_scale_factor, cfg.vm_dirty_background_ratio, cfg.vm_dirty_ratio, cfg.vm_page_cluster, cfg.vm_stat_interval, cfg.mglru_enabled, cfg.mglru_min_ttl_ms,
        json_escape(&cfg.thp_mode), json_escape(&cfg.sched_profile), json_escape(&cfg.cpu_rate_profile), json_escape(&cfg.io_scheduler), cfg.io_read_ahead_kb, cfg.io_nr_requests,
        json_escape(&cfg.gpu_power_policy), cfg.gpu_dvfs_period_ms, json_escape(&cfg.sf_tuning_mode), cfg.watchdog_enabled,
        json_escape(&cfg.thermal_profile), json_escape(&cfg.deepdoze_mode), cfg.deepdoze_grace_sec, cfg.deepdoze_skip_charging, cfg.disable_tracing, json_escape(&cfg.ghostgms_mode), cfg.zram_auto_compact, cfg.charging_thermal_guard,
        json_escape(&cfg.art_dex2oat_filter), cfg.art_madvise_mb, cfg.art_boot_props,
        json_escape(&cfg.lmkd_use_psi), cfg.lmkd_psi_partial_ms, cfg.lmkd_psi_complete_ms, cfg.lmkd_thrashing_limit, cfg.lmkd_thrashing_decay, cfg.lmkd_swap_free_low_pct, cfg.lmkd_swap_util_max, json_escape(&cfg.lmkd_kill_heaviest), cfg.lmkd_kill_timeout_ms, cfg.lmkd_downgrade_pressure,
        cfg.auto_boot_diag, cfg.diag_daemon_enabled, cfg.diag_daemon_interval_sec, cfg.diag_daemon_max_mb, json_escape(&cfg.action_mode), json_escape(&cfg.recompile_scope),
        cfg.render_enabled, cfg.render_auto, cfg.render_detect_interval_sec, cfg.render_detect_hits,
        cfg.render_idle_sec, cfg.render_max_min, cfg.render_cpu_threshold, cfg.render_uclamp_min,
        cfg.render_p6_mhz, cfg.render_p4_mhz, cfg.render_p0_mhz, cfg.render_step_pct,
        cfg.render_gpu_floor, cfg.render_gpu_max, cfg.render_workers, cfg.render_oom_adj,
        cfg.render_memlow_mb, cfg.render_diag_interval_sec, cfg.render_hard_batt_c,
        cfg.render_hard_vskin_c, cfg.render_hard_big_c, json_escape(&cfg.render_cgroup_match),
        json_escape(&cfg.render_bin_extra), json_escape(&cfg.render_affinity), json_escape(&cfg.render_affinity_critical),
        json_escape(&cfg.thermal_freq_enforce)
    );
    0
}

pub fn main(args: &[String]) -> i32 {
    let cmd = args.first().map(|s| s.as_str()).unwrap_or("status-json");
    match cmd {
        "status-json" => cmd_status_json(),
        _ => {
            eprintln!("Unknown ctl command: {}", cmd);
            1
        }
    }
}
