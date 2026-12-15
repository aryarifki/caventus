use crate::config::CaventusConfig;
use crate::events::KernelWatcher;
use crate::sysfs::{
    extract_bracketed, read_batt_ma, read_batt_pct, read_gpu_mhz, read_meminfo,
    read_policy_mhz, read_psi_avg10, read_top_rss_procs, read_top_swap_procs, read_uptime_s,
    read_vmstat, read_zram_bd_count, read_zram_mm_stat, SensorPaths,
};
use crate::util::{
    append_line, cmd_exists, dir_size_kb, env_or, file_size_bytes, is_pid_alive, is_pid_matching,
    kill_pid, moddir, now_epoch, now_hms, now_ymd_hms, read_first_line, read_trimmed, run_cmd_output,
    set_daemon_oom_adj, write_atomic,
};
use std::collections::HashMap;
use std::env;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

const METRICS_HEADER: &str = "ts\tuptime_s\tmem_avail_mb\tmem_free_mb\tcached_mb\tanon_mb\tswap_used_mb\tswap_total_mb\tzram_orig_mb\tzram_compr_mb\tzram_mem_mb\tbd_count\td_pswpin\td_pswpout\td_pgmajfault\td_pgsteal_direct\td_allocstall\td_oom\tpsi_cpu10\tpsi_io10\tpsi_mem10\tpsi_mem_full10\tbig_c\tmid_c\tbatt_c\tcool0\tcool1\tcool2\tp0_mhz\tp4_mhz\tp6_mhz\tquiet_c\tvskin_c\tcool_gpu\tgpu_mhz\tbatt_ma\tbatt_pct\tscreen\ttzone\tdoze\tguard_caps\trender\tr_procs\tflags";

fn rt_dir() -> PathBuf {
    PathBuf::from(env_or("CAVENTUS_RT_DIR", "/data/adb/caventus/realtime"))
}

fn diag_dir() -> PathBuf {
    PathBuf::from(env_or("CAVENTUS_DIAG_DIR", "/data/adb/caventus/diag"))
}

fn rt_pid_file() -> PathBuf {
    PathBuf::from(env_or("CAVENTUS_RT_PID_FILE", "/data/adb/caventus/diag-daemon.pid"))
}

fn guard_status_file() -> PathBuf {
    PathBuf::from(env_or("CAVENTUS_GUARD_STATUS_FILE", "/data/adb/caventus/guard.status"))
}

fn config_env_file() -> PathBuf {
    PathBuf::from(env_or("CAVENTUS_CONFIG_ENV", "/data/adb/caventus/config.env"))
}

fn ghostgms_log_file() -> PathBuf {
    PathBuf::from(env_or("CAVENTUS_GHOSTGMS_LOG", "/data/adb/caventus/ghostgms.log"))
}

fn ghostgms_state_file() -> PathBuf {
    PathBuf::from(env_or("CAVENTUS_GHOSTGMS_STATE", "/data/adb/caventus/ghostgms.state"))
}

fn whitelist_file() -> PathBuf {
    PathBuf::from(env_or("CAVENTUS_WHITELIST_FILE", "/data/adb/caventus/doze-whitelist.txt"))
}

fn rt_is_running() -> Option<u32> {
    let pid = read_trimmed(&rt_pid_file())?.parse::<u32>().ok()?;
    if is_pid_matching(pid, &["caventus-bin diag", "caventus-diag"]) {
        Some(pid)
    } else {
        None
    }
}

fn rt_read_status_field(key: &str, default: &str) -> String {
    let st = rt_dir().join("daemon.status");
    if let Ok(s) = fs::read_to_string(st) {
        for line in s.lines() {
            if let Some((k, v)) = line.split_once('=') {
                if k == key && !v.is_empty() {
                    return v.to_string();
                }
            }
        }
    }
    default.to_string()
}

#[allow(clippy::too_many_arguments)]
fn rt_write_status(
    target: &Path,
    state: &str,
    pid: u32,
    started: &str,
    samples: u64,
    anom: u64,
    iv: u64,
    sz_kb: u64,
    last_ts: &str,
    last_flags: &str,
) {
    let body = format!(
        "state={}\npid={}\nstarted={}\nsamples={}\nanomalies={}\ninterval_s={}\n\
         size_kb={}\nlast_ts={}\nlast_flags={}\n",
        state, pid, started, samples, anom, iv, sz_kb, last_ts, last_flags
    );
    let _ = write_atomic(target, &body);
}

fn init_tmpfs_status_target() -> PathBuf {
    let ds = rt_dir().join("daemon.status");
    if env::var("CAVENTUS_RT_DIR").is_ok() {
        return ds;
    }
    let tmp_dir = Path::new("/dev/.caventus");
    if fs::create_dir_all(tmp_dir).is_ok() {
        let tmp_f = tmp_dir.join("daemon.status");
        if write_atomic(&tmp_f, "").is_ok() {
            let _ = fs::remove_file(&ds);
            let _ = symlink(&tmp_f, &ds);
            return tmp_f;
        }
    }
    ds
}

fn rt_write_session_meta(cfg: &CaventusConfig) {
    let rtd = rt_dir();
    let _ = fs::create_dir_all(&rtd);
    let mut s = String::new();
    s.push_str("######################################################################\n");
    s.push_str("# CAVENTUS REALTIME SESSION METADATA\n");
    s.push_str(&format!("# Updated: {}\n", now_ymd_hms()));
    s.push_str("######################################################################\n\n");

    s.push_str("[module.prop]\n");
    if let Ok(mp) = fs::read_to_string(moddir().join("module.prop")) {
        s.push_str(&mp);
        if !mp.ends_with('\n') {
            s.push('\n');
        }
    }
    s.push_str("\n[config.env]\n");
    if let Ok(ce) = fs::read_to_string(config_env_file()) {
        s.push_str(&ce);
        if !ce.ends_with('\n') {
            s.push('\n');
        }
    } else {
        s.push_str(&format!("CONFIG_SCHEMA_VERSION={}\n", cfg.config_schema_version));
    }

    s.push_str("\n[guard.status]\n");
    if let Ok(gs) = fs::read_to_string(guard_status_file()) {
        s.push_str(&gs);
    } else {
        s.push_str("(no guard.status)\n");
    }

    s.push_str("\n[ghostgms]\n");
    if let Ok(ggs) = fs::read_to_string(ghostgms_state_file()) {
        s.push_str(&ggs);
    } else {
        s.push_str("(no ghostgms.state)\n");
    }
    if let Ok(ggl) = fs::read_to_string(ghostgms_log_file()) {
        let lines: Vec<&str> = ggl.lines().collect();
        let start = lines.len().saturating_sub(30);
        s.push_str("--- ghostgms.log tail 30 ---\n");
        for l in &lines[start..] {
            s.push_str(l);
            s.push('\n');
        }
    }

    s.push_str("\n[doze-whitelist]\n");
    if let Ok(wl) = fs::read_to_string(whitelist_file()) {
        let entries: Vec<&str> = wl
            .lines()
            .map(|l| l.trim())
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .collect();
        s.push_str(&format!("count={}\n", entries.len()));
        for e in entries {
            s.push_str(e);
            s.push('\n');
        }
    }

    let boot_log = diag_dir().join("last-boot.log");
    s.push_str("\n[last-boot.log]\n");
    if let Ok(bl) = fs::read_to_string(&boot_log) {
        s.push_str(&bl);
    } else {
        s.push_str("(no last-boot.log)\n");
    }

    let _ = write_atomic(&rtd.join("session.meta"), &s);

    let metrics_p = rtd.join("metrics.tsv");
    let cur_hdr = fs::read_to_string(&metrics_p)
        .ok()
        .and_then(|c| c.lines().next().map(|l| l.to_string()));
    if let Some(hdr) = cur_hdr {
        if hdr != METRICS_HEADER {
            let _ = fs::rename(&metrics_p, rtd.join("metrics.tsv.v1.prev"));
        }
    }
    if file_size_bytes(&metrics_p) == 0 {
        let _ = write_atomic(&metrics_p, &format!("{}\n", METRICS_HEADER));
    }

    let marker = format!("# === SESSION START {} uptime={} ===", now_ymd_hms(), read_uptime_s());
    append_line(&metrics_p, &marker);
    append_line(&rtd.join("anomalies.log"), &marker);
    append_line(&rtd.join("events.log"), &marker);
}

fn rt_rotate_if_needed(max_mb: u64) {
    let rtd = rt_dir();
    let max_bytes = max_mb.saturating_mul(1_048_576);
    let lim_metrics = (max_bytes * 40) / 100;
    let lim_anom = (max_bytes * 35) / 100;
    let lim_evt = (max_bytes * 25) / 100;

    let mp = rtd.join("metrics.tsv");
    if file_size_bytes(&mp) > lim_metrics {
        let _ = fs::rename(&mp, rtd.join("metrics.tsv.prev"));
        let _ = write_atomic(&mp, &format!("{}\n", METRICS_HEADER));
    }
    let ap = rtd.join("anomalies.log");
    if file_size_bytes(&ap) > lim_anom {
        let _ = fs::rename(&ap, rtd.join("anomalies.log.prev"));
        let _ = write_atomic(&ap, "");
    }
    let ep = rtd.join("events.log");
    if file_size_bytes(&ep) > lim_evt {
        let _ = fs::rename(&ep, rtd.join("events.log.prev"));
        let _ = write_atomic(&ep, "");
    }
}

fn read_guard_all() -> HashMap<String, String> {
    let mut m = HashMap::new();
    if let Ok(s) = fs::read_to_string(guard_status_file()) {
        for line in s.lines() {
            if let Some((k, v)) = line.split_once('=') {
                if !v.is_empty() {
                    m.insert(k.to_string(), v.to_string());
                }
            }
        }
    }
    m
}

fn rt_heal_sysfs_drift(cfg: &CaventusConfig) {
    if env::var("CAVENTUS_RT_NO_DRIFT_HEAL").as_deref() == Ok("1") {
        return;
    }
    let gmap = read_guard_all();
    if gmap.get("state").map(|s| s.as_str()) == Some("running") {
        return;
    }
    let ep = rt_dir().join("events.log");
    let ts = now_ymd_hms();
    let sda_ra = Path::new("/sys/block/sda/queue/read_ahead_kb");
    if let Some(cur) = read_trimmed(sda_ra) {
        let want = cfg.io_read_ahead_kb.to_string();
        if cur != want {
            if let Ok(rd) = fs::read_dir("/sys/block") {
                for ent in rd.flatten() {
                    if ent.file_name().to_string_lossy().starts_with("sd") {
                        let _ = fs::write(ent.path().join("queue/read_ahead_kb"), want.as_bytes());
                    }
                }
            }
            append_line(&ep, &format!("[{}] [drift_healed] sda_ra: {} -> {}", ts, cur, want));
        }
    }
    if cfg.mglru_enabled == 1 {
        let ttl_p = Path::new("/sys/kernel/mm/lru_gen/min_ttl_ms");
        if let Some(cur) = read_trimmed(ttl_p) {
            let want = cfg.mglru_min_ttl_ms.to_string();
            if cur != want {
                let _ = fs::write(ttl_p, want.as_bytes());
                append_line(&ep, &format!("[{}] [drift_healed] mglru_ttl: {} -> {}", ts, cur, want));
            }
        }
    }
    let wm_p = Path::new("/proc/sys/vm/watermark_scale_factor");
    if let Some(cur) = read_trimmed(wm_p) {
        let want = cfg.vm_watermark_scale_factor.to_string();
        if cur != want {
            let _ = fs::write(wm_p, want.as_bytes());
            append_line(&ep, &format!("[{}] [drift_healed] vm_wm: {} -> {}", ts, cur, want));
        }
    }
    let sw_p = Path::new("/proc/sys/vm/swappiness");
    if let Some(cur) = read_trimmed(sw_p) {
        let want = cfg.vm_swappiness.to_string();
        if cur != want {
            let _ = fs::write(sw_p, want.as_bytes());
            append_line(&ep, &format!("[{}] [drift_healed] vm_swappiness: {} -> {}", ts, cur, want));
        }
    }
}

fn capture_dmesg_raw() -> (String, String, i32) {
    let bins = [
        ("/system/bin/dmesg", Vec::<&str>::new()),
        ("toybox", vec!["dmesg"]),
        ("/data/adb/ksu/bin/busybox", vec!["dmesg"]),
        ("dmesg", Vec::<&str>::new()),
    ];
    for (bin, args) in bins {
        if cmd_exists(bin) {
            if let Some(out) = run_cmd_output(bin, &args) {
                let s = String::from_utf8_lossy(&out.stdout).to_string();
                let rc = out.status.code().unwrap_or(1);
                if !s.is_empty() {
                    return (s, bin.to_string(), rc);
                }
            }
        }
    }
    (String::new(), "none".to_string(), 127)
}

fn rt_collect_events(first: bool) {
    let rtd = rt_dir();
    let ev_path = rtd.join("events.log");
    let state_dm = rtd.join(".last_dmesg_ts");
    let state_lc = rtd.join(".last_lc_line");
    let ev_now = now_ymd_hms();

    let (dm_raw, dm_used, dm_rc) = capture_dmesg_raw();
    let lc_bin = if cmd_exists("/system/bin/logcat") {
        Some("/system/bin/logcat")
    } else if cmd_exists("logcat") {
        Some("logcat")
    } else {
        None
    };
    let mut lc_raw = String::new();
    let mut lc_rc = 127;
    if let Some(lb) = lc_bin {
        if let Some(out) = run_cmd_output(lb, &["-b", "main", "-b", "system", "-b", "events", "-b", "crash", "-d", "-v", "threadtime", "-t", "250"]) {
            lc_rc = out.status.code().unwrap_or(1);
            lc_raw = String::from_utf8_lossy(&out.stdout).to_string();
        }
        if lc_raw.is_empty() {
            if let Some(out) = run_cmd_output(lb, &["-b", "all", "-d", "-t", "250"]) {
                lc_rc = out.status.code().unwrap_or(1);
                lc_raw = String::from_utf8_lossy(&out.stdout).to_string();
            }
        }
    }

    if first {
        append_line(
            &ev_path,
            &format!(
                "[{}] [events_init dmesg_bin={} rc={} raw={} logcat_bin={} rc={} raw={}]",
                ev_now,
                dm_used,
                dm_rc,
                dm_raw.lines().count(),
                lc_bin.unwrap_or("none"),
                lc_rc,
                lc_raw.lines().count()
            ),
        );
    }

    if !dm_raw.is_empty() {
        let mut last_dm: f64 = read_trimmed(&state_dm)
            .and_then(|s| s.parse::<f64>().ok())
            .unwrap_or(-1.0);
        let cur_up = read_uptime_s() as f64;
        if last_dm > cur_up + 5.0 {
            last_dm = -1.0;
            let _ = write_atomic(&state_dm, "-1\n");
        }
        let mut max_ts = last_dm;
        let mut norm = Vec::new();
        let mut avc_rel = Vec::new();
        let mut avc_total = 0usize;
        for line in dm_raw.lines() {
            let low = line.to_ascii_lowercase();
            if low.contains("binder_debug:") {
                continue;
            }
            let matched = ["zram", "swap", "oom", "lmk", "thermal", "throttle", "cpufreq", "vendor_sched", "mali", "ufshcd", "denied", "hung_task", "blocked for more than", "artd", "odrefresh", "pm: suspend", "freezing of tasks", "suspend entry", "suspend exit", "alarmtimer", "warning:", "call trace:", "bug:", "failed to freeze"]
                .iter()
                .any(|kw| low.contains(kw));
            if !matched || (low.contains("avc:") && low.contains("granted")) {
                continue;
            }
            let ts = if let Some(rest) = line.strip_prefix('[') {
                if let Some(end) = rest.find(']') {
                    rest[..end].trim().parse::<f64>().unwrap_or(-1.0)
                } else {
                    -1.0
                }
            } else {
                -1.0
            };
            if ts > last_dm || (ts < 0.0 && last_dm < 0.0) {
                if low.contains("avc:") && low.contains("denied") {
                    avc_total += 1;
                    if (low.contains("caventus") || low.contains("lmkd") || low.contains("thermal"))
                        && avc_rel.len() < 5
                    {
                        avc_rel.push(line);
                    }
                } else {
                    norm.push(line);
                }
                if ts > max_ts {
                    max_ts = ts;
                }
            }
        }
        if !norm.is_empty() || avc_total > 0 {
            append_line(&ev_path, &format!("--- [dmesg @ {}] ---", ev_now));
            let start = norm.len().saturating_sub(60);
            for l in &norm[start..] {
                append_line(&ev_path, l);
            }
            for l in &avc_rel {
                append_line(&ev_path, l);
            }
            if avc_total > avc_rel.len() {
                append_line(&ev_path, &format!("[avc_summary] total={} suppressed={}", avc_total, avc_total - avc_rel.len()));
            }
            if max_ts > last_dm {
                let _ = write_atomic(&state_dm, &format!("{:.6}\n", max_ts));
            }
        }
    }

    if !lc_raw.is_empty() {
        let prev_lc = read_trimmed(&state_lc).unwrap_or_default();
        let filt: Vec<&str> = lc_raw
            .lines()
            .filter(|line| {
                let low = line.to_ascii_lowercase();
                let hit = ["odrefresh", "dex2oat", "artd", "lowmemorykiller", "lmkd", "kill ", "mmd", "zram", "displayed ", "anr in", "slow operation", "thermal", "powerhal", "choreographer", "skipped "]
                    .iter()
                    .any(|kw| low.contains(kw));
                if !hit {
                    return false;
                }
                if line.contains("I pixel-thermal:") {
                    return false;
                }
                true
            })
            .collect();
        if !filt.is_empty() {
            let mut idx = 0usize;
            if !prev_lc.is_empty() {
                if let Some(pos) = filt.iter().rposition(|&l| l == prev_lc) {
                    idx = pos + 1;
                }
            }
            let start = idx.max(filt.len().saturating_sub(60));
            if start < filt.len() {
                append_line(&ev_path, &format!("--- [logcat @ {}] ---", ev_now));
                for l in &filt[start..] {
                    append_line(&ev_path, l);
                }
            }
            if let Some(last) = filt.last() {
                let _ = write_atomic(&state_lc, &format!("{}\n", last));
            }
        }
    }
}

fn rt_write_anomaly_snapshot(reason: &str, sp: &SensorPaths) {
    let ap = rt_dir().join("anomalies.log");
    let mi = read_meminfo();
    let (zorig, zcomp, zmem) = read_zram_mm_stat();
    let gmap = read_guard_all();
    let mut s = String::new();
    s.push_str(&format!(
        "=== SNAPSHOT [{}] @ {} | uptime={}s | load={} ===\n",
        reason,
        now_ymd_hms(),
        read_uptime_s(),
        read_first_line(Path::new("/proc/loadavg"))
    ));
    s.push_str(&format!(
        "MemAvailable: {} kB | Cached: {} kB | AnonPages: {} kB | SwapUsed: {} kB | SUnreclaim: {} kB | PageTables: {} kB\n",
        mi.avail_kb, mi.cached_kb, mi.anon_kb, mi.swap_used_kb(), mi.s_unreclaim_kb, mi.page_tables_kb
    ));
    s.push_str(&format!("zram0/mm_stat: {} {} {}\n", zorig, zcomp, zmem));
    s.push_str(&format!(
        "psi_cpu: {} | psi_io: {} | psi_mem: {}\n",
        read_psi_avg10("/proc/pressure/cpu", "some"),
        read_psi_avg10("/proc/pressure/io", "some"),
        read_psi_avg10("/proc/pressure/memory", "some")
    ));
    s.push_str(&format!(
        "thermal_power: vskin={}C quiet={}C batt_ma={}mA batt_pct={}% gpu_mhz={} guard={}/{}/{}\n",
        sp.compute_vskin_c(),
        sp.read_tz_c(&sp.quiet),
        read_batt_ma(),
        read_batt_pct(),
        read_gpu_mhz(),
        gmap.get("state").map(|x| x.as_str()).unwrap_or("stopped"),
        gmap.get("thermal_zone").map(|x| x.as_str()).unwrap_or("OFF"),
        gmap.get("doze_state").map(|x| x.as_str()).unwrap_or("ACTIVE"),
    ));
    s.push_str("[proc top 15 RSS]\n  PID    RSS_KB NAME\n");
    for (pid, rss, comm) in read_top_rss_procs(15) {
        s.push_str(&format!("{:>5} {:>8} {}\n", pid, rss, comm));
    }
    if matches!(
        reason,
        r if r.contains("CHECKPOINT_10M")
            || r.contains("LOWMEM")
            || r.contains("SWAPFULL")
            || r.contains("THRASH")
            || r.contains("PSI_MEM")
            || r.contains("ALLOCSTALL")
            || r.contains("OOM")
    ) {
        s.push_str("[proc top 10 VmSwap (native /proc)]\n  PID  SWAP_KB   RSS_KB NAME\n");
        let top_sw = read_top_swap_procs(10);
        if top_sw.is_empty() {
            s.push_str("(no VmSwap processes)\n");
        } else {
            for (sw_kb, rss_kb, pid, name) in top_sw {
                s.push_str(&format!("{:>5} {:>8} {:>8} {}\n", pid, sw_kb, rss_kb, name));
            }
        }
    }
    s.push('\n');
    append_line(&ap, &s);
}

fn cmd_daemon_loop() -> i32 {
    set_daemon_oom_adj();
    let rtd = rt_dir();
    let _ = fs::create_dir_all(&rtd);
    let status_target = init_tmpfs_status_target();
    let _ = write_atomic(&rt_pid_file(), &format!("{}\n", std::process::id()));

    let mut cfg = CaventusConfig::load(&config_env_file());
    let sp = SensorPaths::discover();
    let watcher = KernelWatcher::new(&config_env_file(), None, false);
    rt_write_session_meta(&cfg);

    let state_dm = rtd.join(".last_dmesg_ts");
    let boot_up = read_uptime_s() as f64;
    if let Some(saved) = read_trimmed(&state_dm).and_then(|s| s.parse::<f64>().ok()) {
        if saved > boot_up + 5.0 {
            let _ = write_atomic(&state_dm, "-1\n");
            let _ = fs::remove_file(rtd.join(".last_lc_line"));
        }
    }

    let mut prev_vm = read_vmstat();
    let mut samples: u64 = 0;
    let mut anom_count: u64 = 0;
    let mut last_anom_ep: i64 = 0;
    let mut last_evt_ep: i64 = 0;
    let mut last_chk_ep: i64 = now_epoch();
    let mut last_heal_ep: i64 = last_chk_ep;
    let mut prev_up_s = read_uptime_s();
    let started_ts = now_ymd_hms();
    let mut sz_kb = dir_size_kb(&rtd);

    loop {
        let now_ep = now_epoch();
        let now_t = now_hms();
        let up_s = read_uptime_s();
        let dt_s = up_s.saturating_sub(prev_up_s).max(1);
        prev_up_s = up_s;

        let mi = read_meminfo();
        let ma_mb = mi.avail_kb / 1024;
        let mf_mb = mi.free_kb / 1024;
        let ca_mb = mi.cached_kb / 1024;
        let an_mb = mi.anon_kb / 1024;
        let su_mb = mi.swap_used_kb() / 1024;
        let st_mb = mi.swap_total_kb / 1024;

        let (zorig, zcomp, zmem) = read_zram_mm_stat();
        let zorig_mb = zorig / 1_048_576;
        let zcomp_mb = zcomp / 1_048_576;
        let zmem_mb = zmem / 1_048_576;
        let bd_cnt = read_zram_bd_count();

        let cur_vm = read_vmstat();
        let d_pin = cur_vm.pswpin.saturating_sub(prev_vm.pswpin);
        let d_pout = cur_vm.pswpout.saturating_sub(prev_vm.pswpout);
        let d_maj = cur_vm.pgmajfault.saturating_sub(prev_vm.pgmajfault);
        let d_sd = cur_vm.pgsteal_direct.saturating_sub(prev_vm.pgsteal_direct);
        let d_ast = cur_vm.allocstall.saturating_sub(prev_vm.allocstall);
        let d_oom = cur_vm.oom_kill.saturating_sub(prev_vm.oom_kill);
        prev_vm = cur_vm;

        let p_cpu = read_psi_avg10("/proc/pressure/cpu", "some");
        let p_io = read_psi_avg10("/proc/pressure/io", "some");
        let p_mem = read_psi_avg10("/proc/pressure/memory", "some");
        let p_mem_f = read_psi_avg10("/proc/pressure/memory", "full");

        let big_c = sp.read_tz_c(&sp.big);
        let mid_c = sp.read_tz_c(&sp.mid);
        let bat_c = sp.read_tz_c(&sp.batt);
        let mut quiet_c = sp.read_tz_c(&sp.quiet);
        if quiet_c == "N/A" {
            quiet_c = "0.0".to_string();
        }

        let c0 = SensorPaths::read_cool_state(&sp.cd_cpu0);
        let c1 = SensorPaths::read_cool_state(&sp.cd_cpu1);
        let c2 = SensorPaths::read_cool_state(&sp.cd_cpu2);
        let cgpu = SensorPaths::read_cool_state(&sp.cd_gpu0);
        let m0 = read_policy_mhz("policy0");
        let m4 = read_policy_mhz("policy4");
        let m6 = read_policy_mhz("policy6");
        let mgpu = read_gpu_mhz();
        let bma = read_batt_ma();
        let bpct = read_batt_pct();

        let gmap = read_guard_all();
        let gstate = gmap.get("state").map(|s| s.as_str()).unwrap_or("stopped");
        let (scr, tzone, doze, vskin_c, gcaps) = if gstate == "running" {
            let v = gmap
                .get("vskin_c")
                .filter(|x| x.as_str() != "0.0")
                .cloned()
                .unwrap_or_else(|| sp.compute_vskin_c());
            let bgu = gmap.get("bg_uclamp").map(|s| s.as_str()).unwrap_or("512");
            let p6l = gmap.get("p6_lim_mhz").map(|s| s.as_str()).unwrap_or("2507");
            (
                gmap.get("screen").map(|s| s.as_str()).unwrap_or("on").to_string(),
                gmap.get("thermal_zone").map(|s| s.as_str()).unwrap_or("OFF").to_string(),
                gmap.get("doze_state").map(|s| s.as_str()).unwrap_or("ACTIVE").to_string(),
                v,
                format!("{}/{}", bgu, p6l),
            )
        } else {
            let bgu = read_trimmed(Path::new("/proc/vendor_sched/groups/bg/uclamp_max")).unwrap_or_else(|| "512".to_string());
            let p6k: u64 = read_trimmed(Path::new("/sys/devices/system/cpu/cpufreq/policy6/sched_pixel/limit_frequency"))
                .and_then(|s| s.parse().ok())
                .unwrap_or(2507000);
            (
                "on".to_string(),
                "OFF".to_string(),
                "ACTIVE".to_string(),
                sp.compute_vskin_c(),
                format!("{}/{}", bgu, p6k / 1000),
            )
        };

        let c0_n: u64 = c0.split('/').next().and_then(|x| x.parse().ok()).unwrap_or(0);
        let c2_n: u64 = c2.split('/').next().and_then(|x| x.parse().ok()).unwrap_or(0);
        let big_f: f64 = big_c.parse().unwrap_or(0.0);
        let vsk_f: f64 = vskin_c.parse().unwrap_or(0.0);
        let pio_f: f64 = p_io.parse().unwrap_or(0.0);
        let pmem_f: f64 = p_mem.parse().unwrap_or(0.0);
        let pmemf_f: f64 = p_mem_f.parse().unwrap_or(0.0);

        let mut fl = Vec::new();
        if big_f >= 80.0 || c0_n >= 7 || c2_n >= 11 {
            fl.push("THERMAL");
        }
        if vsk_f >= 43.0 {
            fl.push("VSKIN_CLIFF");
        }
        if ma_mb > 0 && ma_mb <= 500 {
            fl.push("LOWMEM");
        }
        if st_mb > 0 && (su_mb * 100 / st_mb) >= 95 {
            fl.push("SWAPFULL");
        }
        if d_maj >= 15000 && (d_maj / dt_s) >= 1500 {
            fl.push("THRASH");
        }
        if pmem_f >= 10.0 || pmemf_f >= 3.0 {
            fl.push("PSI_MEM");
        }
        if pio_f >= 20.0 {
            fl.push("PSI_IO");
        }
        if d_ast > 0 {
            fl.push("ALLOCSTALL");
        }
        if d_oom > 0 {
            fl.push("OOM");
        }
        let flags = if fl.is_empty() { "OK".to_string() } else { fl.join(",") };

        let metrics_p = rtd.join("metrics.tsv");
        if file_size_bytes(&metrics_p) == 0 {
            let _ = write_atomic(&metrics_p, &format!("{}\n", METRICS_HEADER));
        }
        let render_st = crate::render::status();
        let render_state = if crate::render::is_active() { "active" } else { "off" };
        let render_procs: u64 = render_st
            .lines()
            .find(|l| l.starts_with("PROCS="))
            .and_then(|l| l.split('=').nth(1))
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(0);
        let row = format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            now_t, up_s, ma_mb, mf_mb, ca_mb, an_mb, su_mb, st_mb,
            zorig_mb, zcomp_mb, zmem_mb, bd_cnt,
            d_pin, d_pout, d_maj, d_sd, d_ast, d_oom,
            p_cpu, p_io, p_mem, p_mem_f,
            big_c, mid_c, bat_c, c0, c1, c2, m0, m4, m6,
            quiet_c, vskin_c, cgpu, mgpu, bma, bpct, scr, tzone, doze, gcaps,
            render_state, render_procs, flags
        );
        append_line(&metrics_p, &row);
        samples += 1;

        let in_deep = env::var("CAVENTUS_RT_TEST_FAST").as_deref() != Ok("1")
            && (doze == "DEEP" || scr == "off");

        if flags != "OK" {
            if in_deep {
                if (flags.contains("OOM") || flags.contains("LOWMEM") || flags.contains("PSI_MEM"))
                    && (now_ep - last_anom_ep) >= 300
                {
                    anom_count += 1;
                    last_anom_ep = now_ep;
                    rt_write_anomaly_snapshot(&flags, &sp);
                } else if flags.contains("SWAPFULL") && (now_ep - last_anom_ep) >= 900 {
                    anom_count += 1;
                    last_anom_ep = now_ep;
                    rt_write_anomaly_snapshot(&flags, &sp);
                }
            } else {
                let cd = if ["OOM", "LOWMEM", "SWAPFULL", "PSI_MEM"]
                    .iter()
                    .any(|k| flags.contains(k))
                {
                    60
                } else if ["THERMAL", "VSKIN_CLIFF"]
                    .iter()
                    .any(|k| flags.contains(k))
                {
                    120
                } else if ["THRASH", "ALLOCSTALL", "PSI_IO"]
                    .iter()
                    .any(|k| flags.contains(k))
                {
                    240
                } else {
                    300
                };
                if (now_ep - last_anom_ep) >= cd {
                    anom_count += 1;
                    last_anom_ep = now_ep;
                    rt_write_anomaly_snapshot(&flags, &sp);
                }
            }
        }

        if !in_deep {
            if (now_ep - last_chk_ep) >= 600 {
                last_chk_ep = now_ep;
                rt_write_anomaly_snapshot("CHECKPOINT_10M", &sp);
            }
            if (now_ep - last_heal_ep) >= 300 {
                last_heal_ep = now_ep;
                rt_heal_sysfs_drift(&cfg);
            }
            if samples == 1 || (now_ep - last_evt_ep) >= 60 {
                let first = samples == 1;
                last_evt_ep = now_ep;
                rt_collect_events(first);
                rt_rotate_if_needed(cfg.diag_daemon_max_mb);
                sz_kb = dir_size_kb(&rtd);
                cfg = CaventusConfig::load(&config_env_file());
                if cfg.diag_daemon_enabled != 1 {
                    break;
                }
            }
        }

        // Render Mode defers the forensic logger so it does not steal CPU/IO
        // from a render; the moment Render Mode exits the normal interval returns.
        let render_active = crate::render::is_active();
        let sleep_iv = if in_deep {
            if doze == "DEEP" { 60 } else { 30 }
        } else if render_active {
            cfg.render_diag_interval_sec.max(cfg.diag_daemon_interval_sec)
        } else {
            cfg.diag_daemon_interval_sec
        };
        rt_write_status(
            &status_target,
            "running",
            std::process::id(),
            &started_ts,
            samples,
            anom_count,
            sleep_iv,
            sz_kb,
            &now_t,
            &flags,
        );
        let ev = watcher.wait((sleep_iv * 1000) as i32);
        if ev.config_changed {
            cfg = CaventusConfig::load(&config_env_file());
            if cfg.diag_daemon_enabled != 1 {
                break;
            }
        }
    }

    let final_sz = dir_size_kb(&rtd);
    rt_write_status(
        &status_target,
        "stopped",
        0,
        &started_ts,
        samples,
        anom_count,
        cfg.diag_daemon_interval_sec,
        final_sz,
        &now_ymd_hms(),
        "DISABLED",
    );
    let _ = fs::remove_file(rt_pid_file());
    0
}

fn cmd_daemon_start() -> i32 {
    if let Some(pid) = rt_is_running() {
        println!("ALREADY_RUNNING pid={}", pid);
        return 0;
    }
    let _ = fs::create_dir_all(rt_dir());
    let pid_file = rt_pid_file();
    let _ = fs::remove_file(&pid_file);
    let exe = match env::current_exe() {
        Ok(e) => e,
        Err(e) => {
            eprintln!("Failed to locate caventus-bin: {}", e);
            return 1;
        }
    };
    let child = match Command::new(&exe)
        .args(["diag", "daemon-loop"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(c) => c,
        Err(e) => {
            eprintln!("Failed to spawn diag daemon: {}", e);
            return 1;
        }
    };
    let mut npid = child.id();
    for _ in 0..20 {
        if let Some(p) = read_trimmed(&pid_file).and_then(|s| s.parse::<u32>().ok()) {
            npid = p;
            break;
        }
        thread::sleep(Duration::from_millis(100));
    }
    println!("STARTED pid={}", npid);
    0
}

fn cmd_daemon_stop() -> i32 {
    if let Some(pid) = rt_is_running() {
        kill_pid(pid, false);
        for _ in 0..10 {
            if !is_pid_alive(pid) {
                break;
            }
            thread::sleep(Duration::from_millis(100));
        }
        if is_pid_alive(pid) {
            kill_pid(pid, true);
        }
    }
    let _ = fs::remove_file(rt_pid_file());
    let cfg = CaventusConfig::load(&config_env_file());
    let samples = rt_read_status_field("samples", "0").parse().unwrap_or(0);
    let anom = rt_read_status_field("anomalies", "0").parse().unwrap_or(0);
    let started = rt_read_status_field("started", "-");
    let sz = dir_size_kb(&rt_dir());
    rt_write_status(
        &rt_dir().join("daemon.status"),
        "stopped",
        0,
        &started,
        samples,
        anom,
        cfg.diag_daemon_interval_sec,
        sz,
        &now_ymd_hms(),
        "STOPPED",
    );
    println!("STOPPED");
    0
}

pub fn diag_daemon_status_line() -> String {
    let cfg = CaventusConfig::load(&config_env_file());
    let (state, pid) = match rt_is_running() {
        Some(p) => ("running", p),
        None => ("stopped", 0),
    };
    let samples = rt_read_status_field("samples", "0");
    let anom = rt_read_status_field("anomalies", "0");
    let iv = rt_read_status_field("interval_s", &cfg.diag_daemon_interval_sec.to_string());
    let ts = rt_read_status_field("last_ts", "never");
    let fl = rt_read_status_field("last_flags", "OK");
    let sz = dir_size_kb(&rt_dir());
    format!("{}|{}|{}|{}|{}|{}|{}|{}", state, pid, samples, anom, sz, iv, ts, fl)
}

fn cmd_daemon_clear() -> i32 {
    let rtd = rt_dir();
    let _ = fs::create_dir_all(&rtd);
    let _ = write_atomic(&rtd.join("metrics.tsv"), &format!("{}\n", METRICS_HEADER));
    let _ = write_atomic(&rtd.join("anomalies.log"), "");
    let _ = write_atomic(&rtd.join("events.log"), "");
    for f in [
        "metrics.tsv.prev",
        "anomalies.log.prev",
        "events.log.prev",
        ".last_dmesg_ts",
        ".last_lc_line",
    ] {
        let _ = fs::remove_file(rtd.join(f));
    }
    println!("Realtime logs cleared ({}).", rtd.display());
    0
}

fn cmd_boot_snapshot(phase: &str) -> i32 {
    let dd = diag_dir();
    let _ = fs::create_dir_all(&dd);
    let boot_log = dd.join("last-boot.log");
    if phase == "pre" {
        let _ = write_atomic(&boot_log, "");
    }
    let mi = read_meminfo();
    let sp = SensorPaths::discover();
    let mut s = String::new();
    s.push_str(&format!("=== BOOT SNAPSHOT ({}) @ {} ===\n", phase, now_ymd_hms()));
    s.push_str(&format!("uptime: {}\n", read_first_line(Path::new("/proc/uptime"))));
    s.push_str(&format!(
        "mem: MemAvailable_kB={} SwapTotal_kB={} SwapFree_kB={}\n",
        mi.avail_kb, mi.swap_total_kb, mi.swap_free_kb
    ));
    s.push_str(&format!(
        "zram0: initstate={} disksize={} algo={} bdev={}\n",
        read_first_line(Path::new("/sys/block/zram0/initstate")),
        read_first_line(Path::new("/sys/block/zram0/disksize")),
        read_first_line(Path::new("/sys/block/zram0/comp_algorithm")),
        read_first_line(Path::new("/sys/block/zram0/backing_dev"))
    ));
    s.push_str(&format!(
        "thermals_C: BIG={} MID={} LITTLE={} G3D={} battery={} quiet={}\n",
        sp.read_tz_c(&sp.big),
        sp.read_tz_c(&sp.mid),
        sp.read_tz_c(&sp.little),
        sp.read_tz_c(&sp.g3d),
        sp.read_tz_c(&sp.batt),
        sp.read_tz_c(&sp.quiet)
    ));
    s.push_str(&format!(
        "cooling: cpufreq0={} cpufreq1={} cpufreq2={} gpufreq0={}\n",
        SensorPaths::read_cool_state(&sp.cd_cpu0),
        SensorPaths::read_cool_state(&sp.cd_cpu1),
        SensorPaths::read_cool_state(&sp.cd_cpu2),
        SensorPaths::read_cool_state(&sp.cd_gpu0)
    ));
    s.push_str(&format!(
        "sda_queue: sched={} ra={} nr={}\n",
        extract_bracketed(Path::new("/sys/block/sda/queue/scheduler")),
        read_first_line(Path::new("/sys/block/sda/queue/read_ahead_kb")),
        read_first_line(Path::new("/sys/block/sda/queue/nr_requests"))
    ));
    s.push_str(&format!("psi_cpu: {}\n", read_first_line(Path::new("/proc/pressure/cpu"))));
    s.push_str(&format!("psi_io: {}\n", read_first_line(Path::new("/proc/pressure/io"))));
    s.push_str(&format!("psi_mem: {}\n", read_first_line(Path::new("/proc/pressure/memory"))));
    append_line(&boot_log, &s);
    0
}

pub fn main(args: &[String]) -> i32 {
    let cmd = args.first().map(|s| s.as_str()).unwrap_or("daemon-status");
    let rest = if args.len() > 1 { &args[1..] } else { &[] };
    match cmd {
        "boot-snapshot" => cmd_boot_snapshot(rest.first().map(|s| s.as_str()).unwrap_or("post")),
        "daemon-start" => cmd_daemon_start(),
        "daemon-stop" => cmd_daemon_stop(),
        "daemon-status" => {
            println!("{}", diag_daemon_status_line());
            0
        }
        "daemon-loop" => cmd_daemon_loop(),
        "daemon-clear" => cmd_daemon_clear(),
        _ => {
            eprintln!("Unknown diag command: {}", cmd);
            1
        }
    }
}
