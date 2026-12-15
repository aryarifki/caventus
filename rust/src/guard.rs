use crate::config::CaventusConfig;
use crate::render;
use crate::events::{EventMask, KernelWatcher};
use crate::sysfs::{read_batt_ma, read_batt_pct, read_batt_uah, read_meminfo, read_wakeup_sources_map, SensorPaths};
use crate::util::{
    append_line, cmd_exists, env_or, is_pid_alive, is_pid_matching, kill_pid, now_epoch, now_hms,
    now_ymd_hms, read_trimmed, run_cmd_output, run_cmd_quiet, set_daemon_oom_adj, to_deci,
    valid_pkg_name, write_atomic,
};
use std::collections::{HashMap, HashSet};
use std::env;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum DozeState {
    Active,
    Grace,
    Deep,
}

impl DozeState {
    fn as_str(self) -> &'static str {
        match self {
            DozeState::Active => "ACTIVE",
            DozeState::Grace => "GRACE",
            DozeState::Deep => "DEEP",
        }
    }
}

fn guard_pid_file() -> PathBuf {
    PathBuf::from(env_or("CAVENTUS_GUARD_PID_FILE", "/data/adb/caventus/guard.pid"))
}

fn guard_status_file() -> PathBuf {
    PathBuf::from(env_or("CAVENTUS_GUARD_STATUS_FILE", "/data/adb/caventus/guard.status"))
}

fn whitelist_file() -> PathBuf {
    PathBuf::from(env_or("CAVENTUS_WHITELIST_FILE", "/data/adb/caventus/doze-whitelist.txt"))
}

fn doze_state_dir() -> PathBuf {
    PathBuf::from(env_or("CAVENTUS_DOZE_STATE_DIR", "/data/adb/caventus/doze-state"))
}

fn rt_events_file() -> PathBuf {
    PathBuf::from(env_or("CAVENTUS_RT_DIR", "/data/adb/caventus/realtime")).join("events.log")
}

fn config_env_file() -> PathBuf {
    PathBuf::from(env_or("CAVENTUS_CONFIG_ENV", "/data/adb/caventus/config.env"))
}

fn dry_run() -> bool {
    env::var("CAVENTUS_GUARD_DRY_RUN").as_deref() == Ok("1")
}

fn rt_event(msg: &str) {
    append_line(&rt_events_file(), &format!("[{}] {}", now_ymd_hms(), msg));
}

pub fn zone_rank(z: &str) -> i32 {
    match z {
        "Z1" => 1,
        "Z2" => 2,
        "Z3" => 3,
        _ => 0,
    }
}

pub fn decide_thermal_zone(prof: &str, cur: &str, vsk_s: &str, big_s: &str, bat_s: &str) -> &'static str {
    if prof == "off" {
        return "OFF";
    }
    let vsk = to_deci(vsk_s);
    let big = to_deci(big_s);
    let bat = to_deci(bat_s);
    let cz = zone_rank(cur);

    let (e1v, e1b, e1t, e2v, e2b, e2t, e3v, e3b, e3t) = match prof {
        "cool" => (355, 680, 370, 380, 740, 395, 410, 800, 420),
        "performance" => (395, 760, 400, 420, 820, 425, 445, 880, 450),
        _ => (375, 720, 385, 400, 780, 410, 430, 850, 435),
    };

    if vsk >= e3v || big >= e3b || bat >= e3t {
        return "Z3";
    }
    if cz >= 3 && (vsk >= e3v - 20 || big >= e3b - 80 || bat >= e3t - 20) {
        return "Z3";
    }
    if vsk >= e2v || big >= e2b || bat >= e2t {
        return "Z2";
    }
    if cz >= 2 && (vsk >= e2v - 15 || big >= e2b - 60 || bat >= e2t - 15) {
        return "Z2";
    }
    if vsk >= e1v || big >= e1b || bat >= e1t {
        return "Z1";
    }
    if cz >= 1 && (vsk >= e1v - 15 || big >= e1b - 60 || bat >= e1t - 15) {
        return "Z1";
    }
    "Z0"
}

fn write_node(path: &str, val: &str) {
    if dry_run() {
        return;
    }
    let p = Path::new(path);
    if p.exists() {
        let _ = fs::write(p, val.as_bytes());
    }
}

struct Caps {
    bg: u32,
    p6_mhz: u32,
    gpu_mhz: u32,
}

fn apply_zone_caps_ex(prof: &str, zone: &str, skip_gpu: bool) -> Caps {
    let (ta, fg, bg, sbg, d2o, p0, p4, p6, gpu) = match zone {
        "SOFF" => ("512", "512", "192", "192", "256", "1401000", "1328000", "1277000", "400000"),
        "Z1" => match prof {
            "cool" => ("1024", "1024", "256", "256", "320", "1401000", "1663000", "2048000", "701000"),
            "performance" => ("1024", "1024", "384", "384", "448", "1401000", "1836000", "2401000", "848000"),
            _ => ("1024", "1024", "320", "320", "400", "1401000", "1836000", "2188000", "762000"),
        },
        "Z2" => match prof {
            "cool" => ("896", "768", "192", "192", "224", "1328000", "1491000", "1582000", "510000"),
            "performance" => ("1024", "960", "256", "256", "320", "1401000", "1836000", "2048000", "701000"),
            _ => ("1024", "896", "224", "224", "256", "1401000", "1663000", "1826000", "572000"),
        },
        "Z3" => match prof {
            "cool" => ("768", "640", "128", "128", "128", "1098000", "1197000", "1277000", "351000"),
            "performance" => ("960", "832", "160", "160", "192", "1328000", "1491000", "1582000", "510000"),
            _ => ("896", "768", "128", "128", "160", "1197000", "1328000", "1426000", "400000"),
        },
        _ => ("1024", "1024", "512", "512", "615", "1401000", "1836000", "2507000", "848000"),
    };

    write_node("/proc/vendor_sched/groups/ta/uclamp_max", ta);
    write_node("/proc/vendor_sched/groups/fg/uclamp_max", fg);
    write_node("/proc/vendor_sched/groups/bg/uclamp_max", bg);
    write_node("/proc/vendor_sched/groups/sys_bg/uclamp_max", sbg);
    write_node("/proc/vendor_sched/groups/dex2oat/uclamp_max", d2o);
    write_node("/sys/devices/system/cpu/cpufreq/policy0/sched_pixel/limit_frequency", p0);
    write_node("/sys/devices/system/cpu/cpufreq/policy4/sched_pixel/limit_frequency", p4);
    write_node("/sys/devices/system/cpu/cpufreq/policy6/sched_pixel/limit_frequency", p6);
    if !skip_gpu {
        write_node("/sys/devices/platform/1c500000.mali/scaling_max_freq", gpu);
    }

    let gpu_report = if skip_gpu {
        read_trimmed(Path::new("/sys/devices/platform/1c500000.mali/scaling_max_freq"))
            .and_then(|v| v.parse::<u32>().ok())
            .unwrap_or_else(|| gpu.parse().unwrap_or(848000))
    } else {
        gpu.parse().unwrap_or(848000)
    };
    Caps {
        bg: bg.parse().unwrap_or(512),
        p6_mhz: p6.parse::<u32>().unwrap_or(2507000) / 1000,
        gpu_mhz: gpu_report / 1000,
    }
}

fn apply_zone_caps(prof: &str, zone: &str) -> Caps {
    apply_zone_caps_ex(prof, zone, false)
}

fn find_dc_icl_cooling() -> Option<(PathBuf, u32)> {
    let rd = fs::read_dir("/sys/class/thermal").ok()?;
    for ent in rd.flatten() {
        let p = ent.path();
        if let Some(t) = read_trimmed(&p.join("type")) {
            if t == "dc_icl" {
                let max_s = read_trimmed(&p.join("max_state"))
                    .and_then(|s| s.parse::<u32>().ok())
                    .unwrap_or(4);
                return Some((p.join("cur_state"), max_s));
            }
        }
    }
    None
}

fn set_dc_icl_state(node: &Option<(PathBuf, u32)>, state: u32) {
    if dry_run() {
        return;
    }
    if let Some((path, _)) = node {
        let _ = fs::write(path, state.to_string().as_bytes());
    }
}

fn run_proactive_zram_compact(reason: &str, do_writeback: bool) -> u64 {
    let mi = read_meminfo();
    let pct = if mi.swap_total_kb > 0 {
        mi.swap_used_kb().saturating_mul(100) / mi.swap_total_kb
    } else {
        0
    };
    if dry_run() {
        return pct;
    }
    let compact_p = Path::new("/sys/block/zram0/compact");
    if compact_p.exists() {
        let _ = fs::write(compact_p, b"1");
    }
    if do_writeback {
        let bdev = read_trimmed(Path::new("/sys/block/zram0/backing_dev")).unwrap_or_else(|| "none".to_string());
        if !bdev.is_empty() && bdev != "none" {
            let _ = fs::write("/sys/block/zram0/idle", b"all");
            let _ = fs::write("/sys/block/zram0/writeback", b"idle");
        }
    }
    rt_event(&format!("[zram_compact] reason={} swap_pct={}%", reason, pct));
    pct
}

fn ensure_whitelist() {
    let wf = whitelist_file();
    if wf.exists() {
        return;
    }
    let defaults = "# Caventus Smart DeepDoze Whitelist (one package per line)\n\
                    com.whatsapp\n\
                    org.telegram.messenger\n\
                    com.google.android.gm\n\
                    com.google.android.deskclock\n\
                    com.google.android.calendar\n\
                    com.google.android.apps.messaging\n\
                    com.android.deskclock\n";
    let _ = write_atomic(&wf, defaults);
}

fn read_whitelist_lines() -> Vec<String> {
    ensure_whitelist();
    let Ok(s) = fs::read_to_string(whitelist_file()) else {
        return Vec::new();
    };
    s.lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect()
}

fn build_effective_whitelist() -> HashSet<String> {
    let mut set: HashSet<String> = read_whitelist_lines().into_iter().collect();
    if !dry_run() && cmd_exists("cmd") {
        for role in [
            "android.app.role.DIALER",
            "android.app.role.SMS",
            "android.app.role.HOME",
        ] {
            if let Some(out) = run_cmd_output("cmd", &["role", "get-role-holders", role]) {
                let s = String::from_utf8_lossy(&out.stdout);
                for tok in s.split_whitespace() {
                    if valid_pkg_name(tok) {
                        set.insert(tok.to_string());
                    }
                }
            }
        }
    }
    if !dry_run() && cmd_exists("settings") {
        if let Some(out) = run_cmd_output("settings", &["get", "secure", "default_input_method"]) {
            let s = String::from_utf8_lossy(&out.stdout);
            if let Some(pkg) = s.trim().split('/').next() {
                if valid_pkg_name(pkg) {
                    set.insert(pkg.to_string());
                }
            }
        }
    }
    for vpn_pkg in [
        "com.huskydg.magicv2ray",
        "com.v2ray.ang",
        "com.github.kr328.clash",
        "io.nekohasekai.sfa",
        "com.tailscale.ipn",
        "com.wireguard.android",
        "com.cloudflare.onedotonedotonedotone",
        "org.torproject.android",
    ] {
        set.insert(vpn_pkg.to_string());
    }
    if !dry_run() && cmd_exists("dumpsys") {
        if let Some(out) = run_cmd_output("dumpsys", &["connectivity"]) {
            let s = String::from_utf8_lossy(&out.stdout);
            for line in s.lines() {
                if line.contains("Vpn") || line.contains("mPackage=") {
                    if let Some(idx) = line.find("mPackage=") {
                        let rest = &line[idx + 9..];
                        let pkg = rest.split(|c: char| c.is_whitespace() || c == ',' || c == ')').next().unwrap_or("");
                        if valid_pkg_name(pkg) {
                            set.insert(pkg.to_string());
                        }
                    }
                }
            }
        }
    }
    set
}

fn detect_screen_state(sp: &SensorPaths) -> &'static str {
    if let Ok(mock) = env::var("CAVENTUS_GUARD_MOCK_SCREEN") {
        return match mock.as_str() {
            "off" | "chg_off" => "off",
            "on" | "chg" => "on",
            _ => "on",
        };
    }
    if let Some(bp) = &sp.bl_power {
        if let Some(v) = read_trimmed(bp) {
            if v != "0" {
                return "off";
            }
        }
    }
    if let Some(br) = &sp.bl_brightness {
        if let Some(v) = read_trimmed(br) {
            if v == "0" {
                return "off";
            }
            if v.parse::<u32>().map(|n| n > 0).unwrap_or(false) {
                return "on";
            }
        }
    }
    if cmd_exists("dumpsys") {
        if let Some(out) = run_cmd_output("dumpsys", &["power"]) {
            let s = String::from_utf8_lossy(&out.stdout);
            for line in s.lines() {
                if line.contains("mWakefulness=") {
                    if line.contains("Asleep") || line.contains("Dozing") {
                        return "off";
                    }
                    return "on";
                }
            }
        }
    }
    "on"
}

fn is_charging() -> bool {
    if let Ok(mock) = env::var("CAVENTUS_GUARD_MOCK_SCREEN") {
        return mock == "chg";
    }
    if env::var("CAVENTUS_GUARD_MOCK_USB_ONLINE").as_deref() == Ok("1") {
        return true;
    }
    if let Some(st) = read_trimmed(Path::new("/sys/class/power_supply/battery/status")) {
        if matches!(st.as_str(), "Charging" | "Full") {
            return true;
        }
    }
    if let Ok(rd) = fs::read_dir("/sys/class/power_supply") {
        for ent in rd.flatten() {
            let name = ent.file_name();
            let ns = name.to_string_lossy();
            if ns == "battery" {
                continue;
            }
            if read_trimmed(&ent.path().join("online")).as_deref() == Some("1") {
                return true;
            }
        }
    }
    false
}

fn confirm_screen_actually_off(sp: &SensorPaths) -> bool {
    if env::var("CAVENTUS_GUARD_MOCK_SCREEN").is_ok() {
        return true;
    }
    detect_screen_state(sp) == "off"
}

fn is_in_call() -> bool {
    if dry_run() || !cmd_exists("dumpsys") {
        return false;
    }
    if let Some(out) = run_cmd_output("dumpsys", &["telecom"]) {
        let s = String::from_utf8_lossy(&out.stdout);
        return s.contains("isInCall=true") || s.contains("ACTIVE") || s.contains("RINGING");
    }
    false
}

fn read_suspend_count(kind: &str) -> u64 {
    let p = format!("/sys/power/suspend_stats/{}", kind);
    read_trimmed(Path::new(&p))
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(0)
}

fn snapshot_wakeup_sources(dst: &Path) {
    let map = read_wakeup_sources_map();
    let mut buf = String::new();
    for (nm, (wk, tot)) in map {
        buf.push_str(&format!("{}\t{}\t{}\n", nm, wk, tot));
    }
    let _ = write_atomic(dst, &buf);
}

fn read_top_wakeup_source(baseline_path: Option<&Path>) -> String {
    let cur = read_wakeup_sources_map();
    let mut base: HashMap<String, (u64, u64)> = HashMap::new();
    if let Some(bp) = baseline_path {
        if let Ok(s) = fs::read_to_string(bp) {
            for line in s.lines() {
                let mut it = line.split('\t');
                if let (Some(nm), Some(wk), Some(tot)) = (it.next(), it.next(), it.next()) {
                    base.insert(
                        nm.to_string(),
                        (wk.parse().unwrap_or(0), tot.parse().unwrap_or(0)),
                    );
                }
            }
        }
    }
    let mut best_score = 0u64;
    let mut best_str = "none".to_string();
    for (nm, (wk, tot)) in cur {
        let (bwk, btot) = base.get(&nm).copied().unwrap_or((0, 0));
        let dwk = wk.saturating_sub(bwk);
        let dtot = tot.saturating_sub(btot);
        if dtot == 0 && dwk == 0 {
            continue;
        }
        let score = dtot * 1000 + dwk;
        if score > best_score {
            best_score = score;
            let dur_s = dtot / 1000;
            best_str = if dur_s >= 60 {
                format!("{}({}m/wk{})", nm, dur_s / 60, dwk)
            } else {
                format!("{}({}s/wk{})", nm, dur_s, dwk)
            };
        }
    }
    best_str
}

fn list_running_3p_pkgs() -> Vec<String> {
    let mut all = HashSet::new();
    if let Some(out) = run_cmd_output("pm", &["list", "packages", "-3"]) {
        for line in String::from_utf8_lossy(&out.stdout).lines() {
            if let Some(pkg) = line.trim().strip_prefix("package:") {
                if valid_pkg_name(pkg) {
                    all.insert(pkg.to_string());
                }
            }
        }
    }
    if all.is_empty() {
        return Vec::new();
    }
    let mut running = Vec::new();
    if let Ok(rd) = fs::read_dir("/proc") {
        for ent in rd.flatten() {
            if ent.file_name().to_string_lossy().parse::<u32>().is_err() {
                continue;
            }
            if let Ok(raw) = fs::read(ent.path().join("cmdline")) {
                let first = raw.split(|&b| b == 0).next().unwrap_or(&[]);
                if let Ok(s) = std::str::from_utf8(first) {
                    let pkg = s.split(':').next().unwrap_or("");
                    if all.contains(pkg) {
                        running.push(pkg.to_string());
                    }
                }
            }
        }
    }
    if running.is_empty() {
        all.into_iter().collect()
    } else {
        running.sort();
        running.dedup();
        running
    }
}

fn doze_restrict_pkg(
    mode: &str,
    pkg: &str,
    touched: &mut Vec<String>,
    keep: &mut Vec<String>,
    wlkeep: &mut Vec<String>,
    bkkeep: &mut Vec<String>,
) {
    let mut orig_b = "working_set";
    if cmd_exists("am") {
        if let Some(out) = run_cmd_output("am", &["get-standby-bucket", pkg]) {
            orig_b = match String::from_utf8_lossy(&out.stdout).trim() {
                "5" | "10" => "active",
                "20" => "working_set",
                "30" => "frequent",
                "40" => "rare",
                "45" => "restricted",
                _ => "working_set",
            };
        }
    }
    bkkeep.push(format!("{} {}", pkg, orig_b));
    touched.push(pkg.to_string());

    match mode {
        "gentle" => {
            run_cmd_quiet("am", &["set-standby-bucket", pkg, "rare"]);
            run_cmd_quiet("am", &["make-uid-idle", pkg]);
        }
        "balanced" => {
            run_cmd_quiet("am", &["set-standby-bucket", pkg, "restricted"]);
            if cmd_exists("cmd") {
                let already = run_cmd_output("cmd", &["appops", "get", pkg, "RUN_ANY_IN_BACKGROUND"])
                    .map(|o| String::from_utf8_lossy(&o.stdout).to_ascii_lowercase().contains("ignore"))
                    .unwrap_or(false);
                if already {
                    keep.push(pkg.to_string());
                } else {
                    run_cmd_quiet("cmd", &["appops", "set", pkg, "RUN_ANY_IN_BACKGROUND", "ignore"]);
                }
            }
            run_cmd_quiet("am", &["make-uid-idle", pkg]);
        }
        "aggressive" => {
            run_cmd_quiet("am", &["set-standby-bucket", pkg, "restricted"]);
            if cmd_exists("cmd") {
                let already_bg = run_cmd_output("cmd", &["appops", "get", pkg, "RUN_ANY_IN_BACKGROUND"])
                    .map(|o| String::from_utf8_lossy(&o.stdout).to_ascii_lowercase().contains("ignore"))
                    .unwrap_or(false);
                if already_bg {
                    keep.push(pkg.to_string());
                } else {
                    run_cmd_quiet("cmd", &["appops", "set", pkg, "RUN_ANY_IN_BACKGROUND", "ignore"]);
                }
                let already_wl = run_cmd_output("cmd", &["appops", "get", pkg, "WAKE_LOCK"])
                    .map(|o| String::from_utf8_lossy(&o.stdout).to_ascii_lowercase().contains("ignore"))
                    .unwrap_or(false);
                if already_wl {
                    wlkeep.push(pkg.to_string());
                } else {
                    run_cmd_quiet("cmd", &["appops", "set", pkg, "WAKE_LOCK", "ignore"]);
                }
            }
            run_cmd_quiet("am", &["set-inactive", pkg, "true"]);
            run_cmd_quiet("am", &["make-uid-idle", pkg]);
        }
        _ => {}
    }
}

fn doze_enter(mode: &str) -> usize {
    let dir = doze_state_dir();
    let _ = fs::create_dir_all(&dir);
    let touched_p = dir.join("touched.pkgs");
    let keep_p = dir.join("appops_keep.pkgs");
    let wlkeep_p = dir.join("wakelock_keep.pkgs");
    let bkkeep_p = dir.join("buckets.pkgs");

    if dry_run() {
        let _ = write_atomic(&touched_p, "dryrun.sample.pkg\n");
        let _ = write_atomic(&bkkeep_p, "dryrun.sample.pkg working_set\n");
        let _ = write_atomic(&keep_p, "");
        let _ = write_atomic(&wlkeep_p, "");
        return 1;
    }

    snapshot_wakeup_sources(&dir.join("wakeup_enter.tsv"));
    if cmd_exists("dumpsys") {
        run_cmd_quiet("dumpsys", &["deviceidle", "force-idle", "deep"]);
    }

    let ewl = build_effective_whitelist();
    let mut touched = Vec::new();
    let mut keep = Vec::new();
    let mut wlkeep = Vec::new();
    let mut bkkeep = Vec::new();

    if cmd_exists("pm") && cmd_exists("am") {
        for pkg in list_running_3p_pkgs() {
            if ewl.contains(&pkg) {
                continue;
            }
            doze_restrict_pkg(mode, &pkg, &mut touched, &mut keep, &mut wlkeep, &mut bkkeep);
        }
    }

    let cnt = touched.len();
    let _ = write_atomic(&touched_p, &format!("{}\n", touched.join("\n")));
    let _ = write_atomic(&keep_p, &format!("{}\n", keep.join("\n")));
    let _ = write_atomic(&wlkeep_p, &format!("{}\n", wlkeep.join("\n")));
    let _ = write_atomic(&bkkeep_p, &format!("{}\n", bkkeep.join("\n")));
    cnt
}

fn doze_refire(mode: &str, restricted_cnt: &mut usize) {
    if dry_run() {
        return;
    }
    if cmd_exists("dumpsys") {
        if let Some(out) = run_cmd_output("dumpsys", &["deviceidle", "get", "deep"]) {
            if String::from_utf8_lossy(&out.stdout).contains("IDLE") {
                return;
            }
        }
        run_cmd_quiet("dumpsys", &["deviceidle", "force-idle", "deep"]);
    }
    let dir = doze_state_dir();
    let touched_p = dir.join("touched.pkgs");
    let keep_p = dir.join("appops_keep.pkgs");
    let wlkeep_p = dir.join("wakelock_keep.pkgs");
    let bkkeep_p = dir.join("buckets.pkgs");

    let mut touched: Vec<String> = fs::read_to_string(&touched_p)
        .unwrap_or_default()
        .lines()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    let touched_set: HashSet<String> = touched.iter().cloned().collect();
    let mut keep: Vec<String> = fs::read_to_string(&keep_p)
        .unwrap_or_default()
        .lines()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    let mut wlkeep: Vec<String> = fs::read_to_string(&wlkeep_p)
        .unwrap_or_default()
        .lines()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    let mut bkkeep: Vec<String> = fs::read_to_string(&bkkeep_p)
        .unwrap_or_default()
        .lines()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();

    if cmd_exists("pm") && cmd_exists("am") {
        let ewl = build_effective_whitelist();
        for pkg in list_running_3p_pkgs() {
            if ewl.contains(&pkg) || touched_set.contains(&pkg) {
                continue;
            }
            doze_restrict_pkg(mode, &pkg, &mut touched, &mut keep, &mut wlkeep, &mut bkkeep);
            *restricted_cnt += 1;
        }
        let _ = write_atomic(&touched_p, &format!("{}\n", touched.join("\n")));
        let _ = write_atomic(&keep_p, &format!("{}\n", keep.join("\n")));
        let _ = write_atomic(&wlkeep_p, &format!("{}\n", wlkeep.join("\n")));
        let _ = write_atomic(&bkkeep_p, &format!("{}\n", bkkeep.join("\n")));
    }
}

fn doze_exit(mode: &str) -> usize {
    let dir = doze_state_dir();
    let touched_p = dir.join("touched.pkgs");
    let keep_p = dir.join("appops_keep.pkgs");
    let wlkeep_p = dir.join("wakelock_keep.pkgs");
    let bkkeep_p = dir.join("buckets.pkgs");
    let wakeup_p = dir.join("wakeup_enter.tsv");

    let touched: Vec<String> = fs::read_to_string(&touched_p)
        .unwrap_or_default()
        .lines()
        .map(|s| s.trim().to_string())
        .filter(|s| valid_pkg_name(s))
        .collect();

    let mut restored = 0usize;
    if !dry_run() {
        if cmd_exists("dumpsys") {
            run_cmd_quiet("dumpsys", &["deviceidle", "unforce"]);
        }
        if !touched.is_empty() && cmd_exists("am") {
            let mut bmap: HashMap<String, String> = HashMap::new();
            if let Ok(s) = fs::read_to_string(&bkkeep_p) {
                for l in s.lines() {
                    let mut it = l.split_whitespace();
                    if let (Some(p), Some(b)) = (it.next(), it.next()) {
                        bmap.insert(p.to_string(), b.to_string());
                    }
                }
            }
            let keep_set: HashSet<String> = fs::read_to_string(&keep_p)
                .unwrap_or_default()
                .lines()
                .map(|s| s.trim().to_string())
                .collect();
            let wl_set: HashSet<String> = fs::read_to_string(&wlkeep_p)
                .unwrap_or_default()
                .lines()
                .map(|s| s.trim().to_string())
                .collect();

            for pkg in &touched {
                let b = bmap.get(pkg).map(|s| s.as_str()).unwrap_or("working_set");
                run_cmd_quiet("am", &["set-standby-bucket", pkg, b]);
                if matches!(mode, "balanced" | "aggressive") && cmd_exists("cmd") && !keep_set.contains(pkg) {
                    run_cmd_quiet("cmd", &["appops", "set", pkg, "RUN_ANY_IN_BACKGROUND", "allow"]);
                }
                if mode == "aggressive" {
                    if cmd_exists("cmd") && !wl_set.contains(pkg) {
                        run_cmd_quiet("cmd", &["appops", "set", pkg, "WAKE_LOCK", "allow"]);
                    }
                    run_cmd_quiet("am", &["set-inactive", pkg, "false"]);
                }
                restored += 1;
            }
        }
    } else {
        restored = touched.len();
    }

    let _ = fs::remove_file(&touched_p);
    let _ = fs::remove_file(&keep_p);
    let _ = fs::remove_file(&wlkeep_p);
    let _ = fs::remove_file(&bkkeep_p);
    let _ = fs::remove_file(&wakeup_p);
    restored
}

fn guard_heal_sysfs_drift(cfg: &CaventusConfig) {
    if dry_run() {
        return;
    }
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
            rt_event(&format!("[drift_healed] sda_ra: {} -> {}", cur, want));
        }
    }
    if cfg.mglru_enabled == 1 {
        let ttl_p = Path::new("/sys/kernel/mm/lru_gen/min_ttl_ms");
        if let Some(cur) = read_trimmed(ttl_p) {
            let want = cfg.mglru_min_ttl_ms.to_string();
            if cur != want {
                let _ = fs::write(ttl_p, want.as_bytes());
                rt_event(&format!("[drift_healed] mglru_ttl: {} -> {}", cur, want));
            }
        }
    }
    let wm_p = Path::new("/proc/sys/vm/watermark_scale_factor");
    if let Some(cur) = read_trimmed(wm_p) {
        let want = cfg.vm_watermark_scale_factor.to_string();
        if cur != want {
            let _ = fs::write(wm_p, want.as_bytes());
            rt_event(&format!("[drift_healed] vm_wm: {} -> {}", cur, want));
        }
    }
    let sw_p = Path::new("/proc/sys/vm/swappiness");
    if let Some(cur) = read_trimmed(sw_p) {
        let want = cfg.vm_swappiness.to_string();
        if cur != want {
            let _ = fs::write(sw_p, want.as_bytes());
            rt_event(&format!("[drift_healed] vm_swappiness: {} -> {}", cur, want));
        }
    }
}

fn init_tmpfs_status_target() -> PathBuf {
    let gs = guard_status_file();
    if env::var("CAVENTUS_GUARD_STATUS_FILE").is_ok() {
        return gs;
    }
    let tmp_dir = Path::new("/dev/.caventus");
    if fs::create_dir_all(tmp_dir).is_ok() {
        let tmp_f = tmp_dir.join("guard.status");
        if write_atomic(&tmp_f, "").is_ok() {
            let _ = fs::remove_file(&gs);
            let _ = symlink(&tmp_f, &gs);
            return tmp_f;
        }
    }
    gs
}

#[allow(clippy::too_many_arguments)]
fn write_guard_status(
    target: &Path,
    state: &str,
    pid: u32,
    started: &str,
    tprof: &str,
    dmode: &str,
    screen: &str,
    tzone: &str,
    dstate: &str,
    vsk: &str,
    qc: &str,
    big: &str,
    batc: &str,
    bma: i64,
    bpct: u64,
    savg: u64,
    smin: u64,
    smax: u64,
    dcyc: u64,
    rcnt: usize,
    caps: &Caps,
    updated: &str,
    last_evt: &str,
    last_top_wake: &str,
    last_susp_ok: u64,
    last_susp_fail: u64,
) {
    let body = format!(
        "state={}\npid={}\nstarted={}\nthermal_profile={}\ndoze_mode={}\nscreen={}\n\
         thermal_zone={}\ndoze_state={}\nvskin_c={}\nquiet_c={}\nbig_c={}\nbatt_c={}\n\
         batt_ma={}\nbatt_pct={}\nstandby_ma_avg={}\nstandby_ma_min={}\nstandby_ma_max={}\n\
         doze_cycles={}\nrestricted_cnt={}\nbg_uclamp={}\np6_lim_mhz={}\ngpu_max_mhz={}\n\
         updated={}\nlast_event={}\nlast_top_wake={}\nlast_susp_ok={}\nlast_susp_fail={}\n",
        state, pid, started, tprof, dmode, screen, tzone, dstate, vsk, qc, big, batc, bma, bpct,
        savg, smin, smax, dcyc, rcnt, caps.bg, caps.p6_mhz, caps.gpu_mhz, updated, last_evt,
        last_top_wake, last_susp_ok, last_susp_fail
    );
    let _ = write_atomic(target, &body);
}

fn read_status_kv(key: &str, default: &str) -> String {
    if let Ok(s) = fs::read_to_string(guard_status_file()) {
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

fn guard_is_running() -> Option<u32> {
    let pid = read_trimmed(&guard_pid_file())?.parse::<u32>().ok()?;
    if is_pid_matching(pid, &["caventus-bin guard", "caventus-guard"]) {
        Some(pid)
    } else {
        None
    }
}

fn cmd_loop() -> i32 {
    set_daemon_oom_adj();
    let pid_file = guard_pid_file();
    let _ = write_atomic(&pid_file, &format!("{}\n", std::process::id()));

    let mut cfg = CaventusConfig::load(&config_env_file());
    let sp = SensorPaths::discover();
    let status_target = init_tmpfs_status_target();
    ensure_whitelist();

    if doze_state_dir().join("touched.pkgs").exists() {
        let restored = doze_exit(&cfg.deepdoze_mode);
        rt_event(&format!("[guard_recover] cleaned stale deepdoze packages restored={}", restored));
    }
    if render::recover_if_stale() {
        rt_event("[guard_recover] restored stale render snapshot");
    }

    let mut cur_zone = if cfg.thermal_profile == "off" { "OFF" } else { "Z0" }.to_string();
    let mut caps = apply_zone_caps(&cfg.thermal_profile, &cur_zone);
    let mut doze_state = DozeState::Active;
    let mut screen_off_since: i64 = 0;
    let mut doze_entered_epoch: i64 = 0;
    let mut doze_entered_pct: u64 = 0;
    let mut doze_entered_uah: u64 = 0;
    let mut doze_susp_ok: u64 = 0;
    let mut doze_susp_fl: u64 = 0;
    let mut cyc_ma_sum: u64 = 0;
    let mut cyc_ma_cnt: u64 = 0;
    let mut cyc_ma_avg: u64 = 0;
    let mut last_refire_epoch: i64 = 0;
    let mut last_heal_epoch: i64 = now_epoch();
    let mut last_status_epoch: i64 = 0;
    let mut last_status_sig = String::new();
    let mut stby_settled = false;
    let mut big_hot_streak: u32 = 0;
    let mut cool_streak: u32 = 0;
    let mut last_evt = "guard_started".to_string();
    let started_ts = now_ymd_hms();
    let mut stby_sum: u64 = 0;
    let mut stby_cnt: u64 = 0;
    let mut stby_avg: u64 = 0;
    let mut stby_min: u64 = 0;
    let mut stby_max: u64 = 0;
    let mut doze_cycles: u64 = 0;
    let mut restricted_cnt: usize = 0;
    let mut last_top_wake = String::new();
    let mut last_susp_ok: u64 = 0;
    let mut last_susp_fail: u64 = 0;
    let mut last_compact_ep: i64 = 0;
    let dc_icl = find_dc_icl_cooling();
    let mut chg_throttled = false;
    let mut last_render_epoch: i64 = 0;
    let mut render_active = render::is_active();

    let poll_s: u64 = env_or("CAVENTUS_GUARD_POLL_SEC", "2").parse().unwrap_or(2).max(1);
    let doze_poll_s: u64 = env_or("CAVENTUS_GUARD_DOZE_POLL_SEC", "30").parse().unwrap_or(30).max(1);
    let watcher = KernelWatcher::new(&config_env_file(), Some(&whitelist_file()), true);
    let mut pending_ev = EventMask::default();
    let mut prev_chg = is_charging();

    loop {
        let now_ep = now_epoch();
        let now_t = now_hms();

        if pending_ev.config_changed {
            cfg = CaventusConfig::load(&config_env_file());
            rt_event(&format!(
                "[config_reloaded] thermal={} doze={} grace={}s skip_chg={}",
                cfg.thermal_profile, cfg.deepdoze_mode, cfg.deepdoze_grace_sec, cfg.deepdoze_skip_charging
            ));
            if cfg.thermal_profile == "off" && cfg.deepdoze_mode == "off" {
                last_evt = "guard_disabled".to_string();
                break;
            }
        }
        if pending_ev.whitelist_changed {
            rt_event("[whitelist_reloaded] doze-whitelist.txt updated");
        }

        let raw_scr = detect_screen_state(&sp);
        let chg = is_charging();
        if chg != prev_chg {
            rt_event(&format!(
                "[power_uevent] charging={}->{}",
                if prev_chg { 1 } else { 0 },
                if chg { 1 } else { 0 }
            ));
            prev_chg = chg;
        }
        let scr_label = match (chg, raw_scr) {
            (true, "on") => "chg",
            (true, "off") => "chg_off",
            _ => raw_scr,
        };

        let vsk = sp.compute_vskin_c();
        let qc = sp.read_tz_c_or_zero(&sp.quiet);
        let big = env::var("CAVENTUS_GUARD_MOCK_BIG")
            .ok()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| sp.read_tz_c_or_zero(&sp.big));
        let batc = env::var("CAVENTUS_GUARD_MOCK_BATT")
            .ok()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| sp.read_tz_c_or_zero(&sp.batt));
        let bma = read_batt_ma();
        let bpct = read_batt_pct();

        // Render Mode: a render must survive screen-off. DeepDoze entry (which
        // applies the SOFF caps: Mali 400 MHz, p6 1277 MHz) is suppressed while
        // a render is armed; the thermal zone logic below keeps protecting the SoC.
        if cfg.render_enabled == 1 {
            let interval = if render_active { 5 } else { cfg.render_detect_interval_sec as i64 };
            if now_ep - last_render_epoch >= interval {
                last_render_epoch = now_ep;
                let was_active = render_active;
                render_active = render::tick(render::Tick {
                    cfg: &cfg,
                    zone: &cur_zone,
                    batt: &batc,
                    vskin: &vsk,
                    big: &big,
                    charging: chg,
                    screen_off: raw_scr == "off",
                });
                if render_active {
                    last_evt = format!("render_active_{}", cur_zone);
                } else if was_active {
                    // hand the Mali cap back to the zone policy immediately
                    caps = apply_zone_caps(&cfg.thermal_profile, &cur_zone);
                }
            }
        }

        let mut need_finish: Option<&str> = None;
        if render_active {
            if doze_state != DozeState::Active {
                need_finish = Some("render");
            }
        } else if raw_scr == "off" {
            match doze_state {
                DozeState::Active => {
                    if cfg.deepdoze_mode != "off" && (cfg.deepdoze_skip_charging != 1 || !chg) && screen_off_since == 0 {
                        screen_off_since = now_ep;
                        doze_state = DozeState::Grace;
                    }
                }
                DozeState::Grace => {
                    if cfg.deepdoze_mode == "off" || (cfg.deepdoze_skip_charging == 1 && chg) {
                        doze_state = DozeState::Active;
                        screen_off_since = 0;
                    } else if (now_ep - screen_off_since) >= cfg.deepdoze_grace_sec as i64 {
                        if confirm_screen_actually_off(&sp) && !is_in_call() {
                            cur_zone = "SOFF".to_string();
                            caps = apply_zone_caps(&cfg.thermal_profile, "SOFF");
                            restricted_cnt = doze_enter(&cfg.deepdoze_mode);
                            doze_state = DozeState::Deep;
                            doze_entered_epoch = now_ep;
                            doze_entered_pct = bpct;
                            doze_entered_uah = read_batt_uah();
                            cyc_ma_sum = 0;
                            cyc_ma_cnt = 0;
                            cyc_ma_avg = 0;
                            doze_susp_ok = read_suspend_count("success");
                            doze_susp_fl = read_suspend_count("fail");
                            last_refire_epoch = now_ep;
                            stby_settled = false;
                            doze_cycles += 1;
                            last_evt = format!("doze_enter_{}_n{}", cfg.deepdoze_mode, restricted_cnt);
                            rt_event(&format!(
                                "[doze_enter] mode={} restricted={} batt_pct={}% batt_ma={}mA bg={} p6_lim={}MHz",
                                cfg.deepdoze_mode, restricted_cnt, bpct, bma, caps.bg, caps.p6_mhz
                            ));
                            if cfg.zram_auto_compact == 1 && (now_ep - last_compact_ep) >= 600 {
                                let mi = read_meminfo();
                                let spct = if mi.swap_total_kb > 0 { mi.swap_used_kb().saturating_mul(100) / mi.swap_total_kb } else { 0 };
                                if spct >= 75 {
                                    last_compact_ep = now_ep;
                                    run_proactive_zram_compact("doze_enter", true);
                                }
                            }
                        } else {
                            doze_state = DozeState::Active;
                            screen_off_since = 0;
                        }
                    }
                }
                DozeState::Deep => {
                    if cfg.deepdoze_skip_charging == 1 && chg {
                        need_finish = Some("charging");
                    } else {
                        if !stby_settled && (now_ep - doze_entered_epoch) >= 60 && bma <= 0 {
                            stby_settled = true;
                            cyc_ma_sum += bma.unsigned_abs();
                            cyc_ma_cnt += 1;
                            cyc_ma_avg = cyc_ma_sum / cyc_ma_cnt;
                        }
                        if (now_ep - last_refire_epoch) >= 1800 {
                            if bma <= 0 {
                                cyc_ma_sum += bma.unsigned_abs();
                                cyc_ma_cnt += 1;
                                cyc_ma_avg = cyc_ma_sum / cyc_ma_cnt;
                            }
                            last_refire_epoch = now_ep;
                            doze_refire(&cfg.deepdoze_mode, &mut restricted_cnt);
                            let idle_m = (now_ep - doze_entered_epoch).max(0) / 60;
                            last_evt = format!("doze_refire_c{}", doze_cycles);
                            rt_event(&format!(
                                "[doze_refire] cycle={} idle_min={} batt_pct={}% batt_ma={}mA cycle_avg={}mA standby_avg={}mA",
                                doze_cycles, idle_m, bpct, bma, cyc_ma_avg, stby_avg
                            ));
                        }
                    }
                }
            }
        } else {
            match doze_state {
                DozeState::Deep => need_finish = Some(""),
                DozeState::Grace => {
                    doze_state = DozeState::Active;
                    screen_off_since = 0;
                }
                DozeState::Active => {}
            }
        }
        if let Some(reason) = need_finish {
            let dur = (now_ep - doze_entered_epoch).max(0) as u64;
            let drop = doze_entered_pct.saturating_sub(bpct);
            let ds_ok = read_suspend_count("success").saturating_sub(doze_susp_ok);
            let ds_fl = read_suspend_count("fail").saturating_sub(doze_susp_fl);
            let exit_uah = read_batt_uah();
            let cyc_ma = if doze_entered_uah > exit_uah && exit_uah > 0 && dur >= 60 {
                ((doze_entered_uah - exit_uah) * 3600) / (dur * 1000)
            } else {
                cyc_ma_avg
            };
            if cyc_ma > 0 {
                stby_sum += cyc_ma;
                stby_cnt += 1;
                stby_avg = stby_sum / stby_cnt;
                if stby_cnt == 1 || cyc_ma < stby_min {
                    stby_min = cyc_ma;
                }
                if cyc_ma > stby_max {
                    stby_max = cyc_ma;
                }
            }
            let wakeup_p = doze_state_dir().join("wakeup_enter.tsv");
            let top_wk = read_top_wakeup_source(Some(&wakeup_p));
            last_top_wake = top_wk.clone();
            last_susp_ok = ds_ok;
            last_susp_fail = ds_fl;
            let restored = doze_exit(&cfg.deepdoze_mode);
            restricted_cnt = 0;
            cur_zone = decide_thermal_zone(&cfg.thermal_profile, "Z0", &vsk, &big, &batc).to_string();
            caps = apply_zone_caps_ex(&cfg.thermal_profile, &cur_zone, render_active);
            doze_state = DozeState::Active;
            screen_off_since = 0;
            big_hot_streak = 0;
            cool_streak = 0;
            last_evt = format!("doze_exit_{}s_r{}", dur, restored);
            let r_sfx = if reason.is_empty() {
                String::new()
            } else {
                format!(" reason={}", reason)
            };
            rt_event(&format!(
                "[doze_exit] duration={}s mode={} batt_drop={}% standby_ma_avg={}mA cycle_ma_avg={}mA susp_ok=+{} susp_fail=+{} top_wake={} restored={} zone={}{}",
                dur, cfg.deepdoze_mode, drop, stby_avg, cyc_ma, ds_ok, ds_fl, top_wk, restored, cur_zone, r_sfx
            ));
        }

        if doze_state != DozeState::Deep {
            let mut next_zone = decide_thermal_zone(&cfg.thermal_profile, &cur_zone, &vsk, &big, &batc);
            let skin_zone = decide_thermal_zone(&cfg.thermal_profile, &cur_zone, &vsk, "0", &batc);
            let cur_r = zone_rank(&cur_zone);
            let nxt_r = zone_rank(next_zone);
            let skn_r = zone_rank(skin_zone);
            let big_deb: u32 = env_or("CAVENTUS_GUARD_BIG_DEBOUNCE", "3").parse().unwrap_or(3);
            let cool_deb: u32 = env_or("CAVENTUS_GUARD_COOL_DEBOUNCE", "3").parse().unwrap_or(3);
            let emerg_big: i64 = env_or("CAVENTUS_GUARD_EMERG_BIG_DECI", "900").parse().unwrap_or(900);
            let big_deci = to_deci(&big);

            if nxt_r > cur_r && nxt_r > skn_r {
                cool_streak = 0;
                if big_deci >= emerg_big {
                    big_hot_streak = 0;
                } else {
                    big_hot_streak += 1;
                    if big_hot_streak < big_deb {
                        next_zone = if skn_r > cur_r { skin_zone } else { cur_zone.as_str() };
                    }
                }
            } else if nxt_r < cur_r && cur_zone != "OFF" && next_zone != "OFF" {
                big_hot_streak = 0;
                cool_streak += 1;
                if cool_streak < cool_deb {
                    next_zone = cur_zone.as_str();
                }
            } else {
                big_hot_streak = 0;
                cool_streak = 0;
            }

            if next_zone != cur_zone {
                let prev = cur_zone.clone();
                cur_zone = next_zone.to_string();
                big_hot_streak = 0;
                cool_streak = 0;
                caps = apply_zone_caps_ex(&cfg.thermal_profile, &cur_zone, render_active);
                last_evt = format!("tz_{}_{}_v{}", prev, cur_zone, vsk);
                rt_event(&format!(
                    "[thermal_zone] {}->{} profile={} vskin={}C quiet={}C big={}C batt={}C bg={} p6_lim={}MHz gpu_max={}MHz",
                    prev, cur_zone, cfg.thermal_profile, vsk, qc, big, batc, caps.bg, caps.p6_mhz, caps.gpu_mhz
                ));
            }
        }

        if doze_state != DozeState::Deep && (now_ep - last_heal_epoch) >= 300 {
            last_heal_epoch = now_ep;
            guard_heal_sysfs_drift(&cfg);
        }

        if cfg.zram_auto_compact == 1 && doze_state != DozeState::Deep && (now_ep - last_compact_ep) >= 900 {
            let mi = read_meminfo();
            let spct = if mi.swap_total_kb > 0 { mi.swap_used_kb().saturating_mul(100) / mi.swap_total_kb } else { 0 };
            if spct >= 90 {
                last_compact_ep = now_ep;
                run_proactive_zram_compact("high_swap", false);
            }
        }

        if let Some((_, max_s)) = dc_icl {
            let bat_d = to_deci(&batc);
            let vsk_d = to_deci(&vsk);
            if cfg.charging_thermal_guard == 1 && chg && (bat_d >= 415 || vsk_d >= 435) {
                if !chg_throttled {
                    let target_s = max_s.saturating_sub(1).max(1);
                    set_dc_icl_state(&dc_icl, target_s);
                    chg_throttled = true;
                    rt_event(&format!("[chg_thermal] throttled state={} batt={}C vskin={}C", target_s, batc, vsk));
                }
            } else if chg_throttled && (!chg || cfg.charging_thermal_guard == 0 || (bat_d <= 385 && vsk_d <= 405)) {
                set_dc_icl_state(&dc_icl, 0);
                chg_throttled = false;
                rt_event(&format!("[chg_thermal] restored batt={}C vskin={}C chg={}", batc, vsk, chg));
            }
        }

        let sig = format!("{}|{}|{}|{}", scr_label, cur_zone, doze_state.as_str(), last_evt);
        if sig != last_status_sig
            || (doze_state != DozeState::Deep && (now_ep - last_status_epoch) >= 10)
            || (now_ep - last_status_epoch) >= 300
        {
            last_status_epoch = now_ep;
            last_status_sig = sig;
            write_guard_status(
                &status_target,
                "running",
                std::process::id(),
                &started_ts,
                &cfg.thermal_profile,
                &cfg.deepdoze_mode,
                scr_label,
                &cur_zone,
                doze_state.as_str(),
                &vsk,
                &qc,
                &big,
                &batc,
                bma,
                bpct,
                stby_avg,
                stby_min,
                stby_max,
                doze_cycles,
                restricted_cnt,
                &caps,
                &now_t,
                &last_evt,
                &last_top_wake,
                last_susp_ok,
                last_susp_fail,
            );
        }

        let sleep_sec = if doze_state == DozeState::Deep && !dry_run() {
            doze_poll_s
        } else {
            poll_s
        };
        let deadline = std::time::Instant::now() + Duration::from_secs(sleep_sec);
        loop {
            let now = std::time::Instant::now();
            if now >= deadline {
                pending_ev = EventMask::default();
                break;
            }
            let rem_ms = (deadline - now).as_millis().min(i32::MAX as u128) as i32;
            let ev = watcher.wait(rem_ms.max(1));
            if ev.config_changed || ev.whitelist_changed || (ev.power_changed && is_charging() != prev_chg) {
                pending_ev = ev;
                break;
            }
        }
    }

    if render::is_active() {
        let _ = render::stop("guard_stop");
    }
    if chg_throttled {
        set_dc_icl_state(&dc_icl, 0);
    }
    if doze_state == DozeState::Deep || doze_state_dir().join("touched.pkgs").exists() {
        doze_exit(&cfg.deepdoze_mode);
    }
    let off_caps = apply_zone_caps("off", "OFF");
    write_guard_status(
        &status_target,
        "stopped",
        0,
        &started_ts,
        &cfg.thermal_profile,
        &cfg.deepdoze_mode,
        "on",
        "OFF",
        "ACTIVE",
        "0.0",
        "0.0",
        "0.0",
        "0.0",
        0,
        0,
        stby_avg,
        stby_min,
        stby_max,
        doze_cycles,
        0,
        &off_caps,
        &now_hms(),
        &last_evt,
        &last_top_wake,
        last_susp_ok,
        last_susp_fail,
    );
    let _ = fs::remove_file(pid_file);
    0
}

fn cmd_start() -> i32 {
    if let Some(pid) = guard_is_running() {
        println!("ALREADY_RUNNING pid={}", pid);
        return 0;
    }
    let cfg = CaventusConfig::load(&config_env_file());
    if cfg.thermal_profile == "off" && cfg.deepdoze_mode == "off" {
        println!("DISABLED_IN_CONFIG");
        return 0;
    }
    let pid_file = guard_pid_file();
    if let Some(p) = pid_file.parent() {
        let _ = fs::create_dir_all(p);
    }
    let _ = fs::create_dir_all(doze_state_dir());
    let _ = fs::create_dir_all(env_or("CAVENTUS_RT_DIR", "/data/adb/caventus/realtime"));
    let _ = fs::remove_file(&pid_file);

    let exe = match env::current_exe() {
        Ok(e) => e,
        Err(e) => {
            eprintln!("Failed to locate caventus-bin: {}", e);
            return 1;
        }
    };
    let child = match Command::new(&exe)
        .args(["guard", "loop"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(c) => c,
        Err(e) => {
            eprintln!("Failed to spawn guard loop: {}", e);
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

fn cmd_stop() -> i32 {
    let cfg = CaventusConfig::load(&config_env_file());
    if let Some(pid) = guard_is_running() {
        kill_pid(pid, false);
        for _ in 0..15 {
            if !is_pid_alive(pid) {
                break;
            }
            thread::sleep(Duration::from_millis(100));
        }
        if is_pid_alive(pid) {
            kill_pid(pid, true);
        }
    }
    if doze_state_dir().join("touched.pkgs").exists() {
        doze_exit(&cfg.deepdoze_mode);
    }
    let _ = apply_zone_caps("off", "OFF");
    let _ = fs::remove_file(guard_pid_file());
    let off_caps = Caps {
        bg: 512,
        p6_mhz: 2507,
        gpu_mhz: 848,
    };
    let started = read_status_kv("started", "-");
    let savg = read_status_kv("standby_ma_avg", "0").parse().unwrap_or(0);
    let smin = read_status_kv("standby_ma_min", "0").parse().unwrap_or(0);
    let smax = read_status_kv("standby_ma_max", "0").parse().unwrap_or(0);
    let dcyc = read_status_kv("doze_cycles", "0").parse().unwrap_or(0);
    write_guard_status(
        &guard_status_file(),
        "stopped",
        0,
        &started,
        &cfg.thermal_profile,
        &cfg.deepdoze_mode,
        "on",
        "OFF",
        "ACTIVE",
        "0.0",
        "0.0",
        "0.0",
        "0.0",
        0,
        0,
        savg,
        smin,
        smax,
        dcyc,
        0,
        &off_caps,
        &now_hms(),
        "stopped",
        &read_status_kv("last_top_wake", ""),
        read_status_kv("last_susp_ok", "0").parse().unwrap_or(0),
        read_status_kv("last_susp_fail", "0").parse().unwrap_or(0),
    );
    set_dc_icl_state(&find_dc_icl_cooling(), 0);
    println!("STOPPED");
    0
}

pub fn guard_status_line() -> String {
    let cfg = CaventusConfig::load(&config_env_file());
    let (state, pid) = match guard_is_running() {
        Some(p) => ("running", p),
        None => ("stopped", 0),
    };
    let tp = read_status_kv("thermal_profile", &cfg.thermal_profile);
    let dm = read_status_kv("doze_mode", &cfg.deepdoze_mode);
    let scr = read_status_kv("screen", "on");
    let tz = read_status_kv("thermal_zone", "OFF");
    let ds = read_status_kv("doze_state", "ACTIVE");
    let vsk = read_status_kv("vskin_c", "0.0");
    let qc = read_status_kv("quiet_c", "0.0");
    let bma = read_status_kv("batt_ma", "0");
    let bpct = read_status_kv("batt_pct", "0");
    let savg = read_status_kv("standby_ma_avg", "0");
    let smin = read_status_kv("standby_ma_min", "0");
    let smax = read_status_kv("standby_ma_max", "0");
    let dcyc = read_status_kv("doze_cycles", "0");
    let rcnt = read_status_kv("restricted_cnt", "0");
    let bgu = read_status_kv("bg_uclamp", "512");
    let p6l = read_status_kv("p6_lim_mhz", "2507");
    let gpul = read_status_kv("gpu_max_mhz", "848");
    let le = read_status_kv("last_event", "-").replace('|', "/");
    let ltw = read_status_kv("last_top_wake", "").replace('|', "/");
    let lsok = read_status_kv("last_susp_ok", "0");
    let lsfl = read_status_kv("last_susp_fail", "0");
    format!(
        "{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
        state, pid, tp, dm, scr, tz, ds, vsk, qc, bma, bpct, savg, smin, smax, dcyc, rcnt, bgu, p6l, gpul, le, ltw, lsok, lsfl
    )
}

fn cmd_whitelist_list() -> i32 {
    for l in read_whitelist_lines() {
        println!("{}", l);
    }
    0
}

fn cmd_whitelist_add(pkg: &str) -> i32 {
    if !valid_pkg_name(pkg) {
        eprintln!("Invalid package name: {}", pkg);
        return 1;
    }
    ensure_whitelist();
    let wf = whitelist_file();
    let cur = fs::read_to_string(&wf).unwrap_or_default();
    if !cur.lines().any(|l| l.trim() == pkg) {
        append_line(&wf, pkg);
    }
    println!("ADDED {}", pkg);
    0
}

fn cmd_whitelist_remove(pkg: &str) -> i32 {
    if !valid_pkg_name(pkg) {
        eprintln!("Invalid package name: {}", pkg);
        return 1;
    }
    ensure_whitelist();
    let wf = whitelist_file();
    let cur = fs::read_to_string(&wf).unwrap_or_default();
    let filtered: Vec<&str> = cur.lines().filter(|l| l.trim() != pkg).collect();
    let mut out = filtered.join("\n");
    if !out.is_empty() {
        out.push('\n');
    }
    let _ = write_atomic(&wf, &out);
    println!("REMOVED {}", pkg);
    0
}

pub fn main(args: &[String]) -> i32 {
    let cmd = args.first().map(|s| s.as_str()).unwrap_or("status");
    let rest = if args.len() > 1 { &args[1..] } else { &[] };
    match cmd {
        "start" => cmd_start(),
        "stop" | "restore-and-stop" => cmd_stop(),
        "status" => {
            println!("{}", guard_status_line());
            0
        }
        "loop" => cmd_loop(),
        "eval-zone" => {
            let p = rest.first().map(|s| s.as_str()).unwrap_or("balanced");
            let c = rest.get(1).map(|s| s.as_str()).unwrap_or("Z0");
            let v = rest.get(2).map(|s| s.as_str()).unwrap_or("0");
            let b = rest.get(3).map(|s| s.as_str()).unwrap_or("0");
            let t = rest.get(4).map(|s| s.as_str()).unwrap_or("0");
            println!("{}", decide_thermal_zone(p, c, v, b, t));
            0
        }
        "vskin" => {
            let sp = SensorPaths::discover();
            println!("{}", sp.compute_vskin_c());
            0
        }
        "whitelist-list" => cmd_whitelist_list(),
        "whitelist-add" => cmd_whitelist_add(rest.first().map(|s| s.as_str()).unwrap_or("")),
        "whitelist-remove" => cmd_whitelist_remove(rest.first().map(|s| s.as_str()).unwrap_or("")),
        _ => {
            eprintln!("Usage: caventus-bin guard {{start|stop|restore-and-stop|status|loop|eval-zone|vskin|whitelist-list|whitelist-add PKG|whitelist-remove PKG}}");
            1
        }
    }
}
