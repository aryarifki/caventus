// Caventus Render Mode — sustained-throughput profile for video/browser renders
// running inside the Droidspaces container (Remotion, HyperFrames, scena/cpp
// renderers, FFmpeg, three.js/WebGL, Blender).
//
// Design (measured on oriole, 2026-12-15):
//   * Container processes live in vendor_sched group `sys` with uclamp_max
//     1024 — they are NOT capped by the guard's bg/sys_bg uclamp policy.
//   * `sched_pixel/limit_frequency` is written by Caventus but is NOT enforced
//     by the kernel: cores kept running at 2.8 GHz with the node at 851 MHz.
//     Therefore Render Mode never relies on it; the enforced lever is
//     `cpufreq/policyN/scaling_max_freq` plus the mali `scaling_min/max_freq`.
//   * Google's thermal HAL owns the same nodes through cooling devices
//     (thermal-cpufreq-{0,1,2}, thermal-gpufreq-0). Render Mode only ever
//     *narrows* the window: when a HAL cooling state is active it never asks
//     for more than the HAL currently allows, and it always steps down.
//
// Every write is preceded by an exact snapshot (render-state.env) that is
// restored on stop, on hard thermal limits, at guard start (crash recovery),
// and on module uninstall.
use crate::config::CaventusConfig;
use crate::util::{append_line, env_or, now_epoch, now_ymd_hms, read_trimmed, to_deci, write_atomic};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

fn state_file() -> PathBuf {
    PathBuf::from(env_or("CAVENTUS_RENDER_STATE_FILE", "/data/adb/caventus/render-state.env"))
}

fn status_file() -> PathBuf {
    PathBuf::from(env_or("CAVENTUS_RENDER_STATUS_FILE", "/data/adb/caventus/render.status"))
}

fn probe_file() -> PathBuf {
    PathBuf::from(env_or("CAVENTUS_RENDER_PROBE_FILE", "/data/adb/caventus/render-probe.tsv"))
}

fn rt_events_file() -> PathBuf {
    PathBuf::from(env_or("CAVENTUS_RT_DIR", "/data/adb/caventus/realtime")).join("events.log")
}

fn root() -> String {
    env_or("CAVENTUS_RENDER_SYSFS_ROOT", "/")
}

fn dry_run() -> bool {
    env_or("CAVENTUS_RENDER_DRY_RUN", "0") == "1"
}

fn node(rel: &str) -> PathBuf {
    PathBuf::from(format!("{}{}", root().trim_end_matches('/'), rel))
}

pub fn rt_event(msg: &str) {
    append_line(&rt_events_file(), &format!("[{}] {}", now_ymd_hms(), msg));
}

// ---------------------------------------------------------------------------
// Nodes
// ---------------------------------------------------------------------------

pub const N_CPU_MAX: [&str; 3] = [
    "/sys/devices/system/cpu/cpufreq/policy6/scaling_max_freq",
    "/sys/devices/system/cpu/cpufreq/policy4/scaling_max_freq",
    "/sys/devices/system/cpu/cpufreq/policy0/scaling_max_freq",
];
pub const N_GPU_MIN: &str = "/sys/devices/platform/1c500000.mali/scaling_min_freq";
pub const N_GPU_HINT_MIN: &str = "/sys/devices/platform/1c500000.mali/hint_min_freq";
pub const N_GPU_HINT_MAX: &str = "/sys/devices/platform/1c500000.mali/hint_max_freq";
pub const N_GPU_MAX: &str = "/sys/devices/platform/1c500000.mali/scaling_max_freq";
pub const N_SYS_UCLAMP_MIN: &str = "/proc/vendor_sched/groups/sys/uclamp_min";
pub const N_SYS_UCLAMP_MAX: &str = "/proc/vendor_sched/groups/sys/uclamp_max";
pub const N_MEM_LOW: &str = "/sys/fs/cgroup/memory.low";
pub const N_MALI_CUR: &str = "/sys/devices/platform/1c500000.mali/cur_freq";

// cooling device indices on oriole/gs101 (type names verified on device)
const CD_CPU: [(&str, &str); 3] = [
    ("thermal-cpufreq-2", "/sys/class/thermal/cooling_device13/cur_state"),
    ("thermal-cpufreq-1", "/sys/class/thermal/cooling_device12/cur_state"),
    ("thermal-cpufreq-0", "/sys/class/thermal/cooling_device10/cur_state"),
];
const CD_GPU: &str = "/sys/class/thermal/cooling_device22/cur_state";

fn read_khz(rel: &str) -> Option<u64> {
    read_trimmed(&node(rel)).and_then(|s| s.parse::<u64>().ok())
}

fn cooling_active(rel: &str) -> bool {
    read_trimmed(&node(rel)).and_then(|s| s.parse::<u64>().ok()).unwrap_or(0) > 0
}

/// Pick the enforced ceiling for a CPU policy.
///
/// `hal_cur` is the value the node held before Render Mode (owned by the
/// thermal HAL). If the HAL cooling device for that policy is actively
/// throttling we keep its ceiling; otherwise we may use our sustained target,
/// but never above the hardware maximum and never above the HAL window.
pub fn pick_cpu_cap(hal_cur: u64, target: u64, hw_max: u64, hal_throttling: bool) -> u64 {
    if hal_cur == 0 {
        // node unreadable: return 0 = "hands off", the caller skips the write
        return 0;
    }
    let ceiling = if hal_throttling { hal_cur } else { hw_max.min(hal_cur.max(target)) };
    ceiling.min(target).min(hw_max)
}

/// Progressive step-down used when the SoC keeps heating during a render.
pub fn step_down(cur: u64, pct: u32, floor: u64) -> u64 {
    let keep = 100u64.saturating_sub(pct.min(60).max(1) as u64);
    let next = cur.saturating_mul(keep) / 100;
    next.max(floor.min(cur))
}

/// Hard limits: Render Mode must leave before the device gets uncomfortable.
pub fn hard_limit_hit(batt_deci: i64, vskin_deci: i64, big_deci: i64, cfg: &CaventusConfig) -> Option<&'static str> {
    if batt_deci >= cfg.render_hard_batt_c as i64 * 10 {
        return Some("battery_hard");
    }
    if vskin_deci >= cfg.render_hard_vskin_c as i64 * 10 {
        return Some("vskin_hard");
    }
    if big_deci >= cfg.render_hard_big_c as i64 * 10 {
        return Some("big_hard");
    }
    None
}

// ---------------------------------------------------------------------------
// Snapshot / restore
// ---------------------------------------------------------------------------

#[derive(Default, Clone)]
pub struct Snapshot {
    pub nodes: BTreeMap<String, String>,
    pub pids: Vec<(u32, String, String)>, // pid, cpus_allowed_list, oom_score_adj
    pub meta: BTreeMap<String, String>,
}

impl Snapshot {
    pub fn to_string_pub(&self) -> String { self.to_string() }

    pub fn parse_pub(s: &str) -> Self { Self::parse(s) }

    fn to_string(&self) -> String {
        let mut out = String::new();
        for (k, v) in &self.nodes {
            out.push_str(&format!("NODE\t{}\t{}\n", k, v));
        }
        for (pid, mask, adj) in &self.pids {
            out.push_str(&format!("PID\t{}\t{}\t{}\n", pid, mask, adj));
        }
        for (k, v) in &self.meta {
            out.push_str(&format!("META\t{}\t{}\n", k, v));
        }
        out
    }

    fn parse(s: &str) -> Self {
        let mut snap = Snapshot::default();
        for line in s.lines() {
            let mut it = line.split('\t');
            match it.next() {
                Some("NODE") => {
                    if let (Some(k), Some(v)) = (it.next(), it.next()) {
                        snap.nodes.insert(k.to_string(), v.to_string());
                    }
                }
                Some("PID") => {
                    let pid = it.next().and_then(|s| s.parse::<u32>().ok());
                    if let (Some(pid), Some(mask), Some(adj)) = (pid, it.next(), it.next()) {
                        snap.pids.push((pid, mask.to_string(), adj.to_string()));
                    }
                }
                Some("META") => {
                    if let (Some(k), Some(v)) = (it.next(), it.next()) {
                        snap.meta.insert(k.to_string(), v.to_string());
                    }
                }
                _ => {}
            }
        }
        snap
    }
}

fn write_node_checked(rel: &str, val: &str) -> bool {
    if dry_run() {
        return true;
    }
    let p = node(rel);
    if !p.exists() {
        return false;
    }
    match fs::write(&p, val.as_bytes()) {
        Ok(_) => true,
        Err(_) => false,
    }
}

fn snapshot_paths(cfg: &CaventusConfig) -> Vec<String> {
    let mut v: Vec<String> = N_CPU_MAX.iter().map(|s| s.to_string()).collect();
    v.push(N_GPU_MIN.to_string());
    v.push(N_GPU_MAX.to_string());
    v.push(N_GPU_HINT_MIN.to_string());
    v.push(N_GPU_HINT_MAX.to_string());
    v.push(N_SYS_UCLAMP_MIN.to_string());
    v.push(N_SYS_UCLAMP_MAX.to_string());
    v.push(N_MEM_LOW.to_string());
    if cfg.render_memlow_mb == 0 {
        v.retain(|p| p != N_MEM_LOW);
    }
    v
}

fn take_snapshot(cfg: &CaventusConfig, reason: &str, minutes: u64, pids: &[(u32, String)]) -> Snapshot {
    let mut snap = Snapshot::default();
    for rel in snapshot_paths(cfg) {
        if let Some(v) = read_trimmed(&node(&rel)) {
            snap.nodes.insert(rel, v);
        }
    }
    for (pid, name) in pids {
        let allowed = fs::read_to_string(format!("/proc/{}/status", pid))
            .ok()
            .and_then(|s| {
                s.lines()
                    .find(|l| l.starts_with("Cpus_allowed_list:"))
                    .map(|l| l.split(':').nth(1).unwrap_or("").trim().to_string())
            })
            .unwrap_or_default();
        let adj = read_trimmed(Path::new(&format!("/proc/{}/oom_score_adj", pid))).unwrap_or_else(|| "0".to_string());
        snap.pids.push((*pid, allowed, adj));
        let _ = name;
    }
    snap.meta.insert("started".into(), now_epoch().to_string());
    snap.meta.insert("reason".into(), reason.to_string());
    snap.meta.insert("minutes".into(), minutes.to_string());
    snap.meta.insert("zone".into(), "Z0".into());
    snap.meta.insert("p6".into(), "0".into());
    snap.meta.insert("p4".into(), "0".into());
    snap.meta.insert("p0".into(), "0".into());
    snap.meta.insert("gpu_max".into(), "0".into());
    snap.meta.insert("gpu_min".into(), "0".into());
    snap.meta.insert("steps".into(), "0".into());
    snap.meta.insert("charging".into(), "0".into());
    snap
}

fn save_snapshot(snap: &Snapshot) {
    let body = snap.to_string();
    let _ = write_atomic(&state_file(), &body);
}

fn load_snapshot() -> Option<Snapshot> {
    fs::read_to_string(state_file()).ok().map(|s| Snapshot::parse(&s))
}

fn restore_node(rel: &str, val: &str) -> bool {
    write_node_checked(rel, val)
}

/// Restore every node (and per-pid attribute) recorded in the snapshot.
pub fn restore(snap: &Snapshot, why: &str) -> usize {
    let mut restored = 0usize;
    for (rel, val) in &snap.nodes {
        if restore_node(rel, val) {
            restored += 1;
        }
    }
    for (pid, mask, adj) in &snap.pids {
        if !Path::new(&format!("/proc/{}", pid)).exists() {
            continue;
        }
        if !mask.is_empty() {
            let _ = set_affinity_list(*pid, mask);
        }
        if !adj.is_empty() && !dry_run() {
            let _ = fs::write(format!("/proc/{}/oom_score_adj", pid), adj.as_bytes());
        }
        restored += 1;
    }
    let _ = fs::remove_file(state_file());
    let _ = fs::remove_file(probe_file());
    write_status_off(why);
    rt_event(&format!("[render_restore] reason={} nodes={}", why, restored));
    restored
}

/// Crash recovery: a snapshot on disk means Render Mode was active when the
/// daemon died. Restore it before anything else runs.
pub fn recover_if_stale() -> bool {
    if !state_file().exists() {
        return false;
    }
    if let Some(snap) = load_snapshot() {
        let n = restore(&snap, "guard_start");
        rt_event(&format!("[render_recover] restored {} entries from stale snapshot", n));
        return true;
    }
    let _ = fs::remove_file(state_file());
    false
}

// ---------------------------------------------------------------------------
// Affinity / protection
// ---------------------------------------------------------------------------

pub fn parse_cpu_list(spec: &str) -> Vec<u32> {
    let mut out = Vec::new();
    for part in spec.split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        if let Some((a, b)) = part.split_once('-') {
            if let (Ok(a), Ok(b)) = (a.trim().parse::<u32>(), b.trim().parse::<u32>()) {
                for c in a..=b.min(a + 63) {
                    out.push(c);
                }
            }
        } else if let Ok(c) = part.parse::<u32>() {
            out.push(c);
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

pub fn mask_from_cpus(cpus: &[u32]) -> u64 {
    let mut m = 0u64;
    for c in cpus {
        if *c < 64 {
            m |= 1u64 << c;
        }
    }
    m
}

fn apply_affinity_mask(pid: u32, mask: u64) -> bool {
    if dry_run() {
        return true;
    }
    extern "C" {
        fn sched_setaffinity(pid: i32, cpusetsize: usize, mask: *const u64) -> i32;
    }
    let m = mask;
    let rc = unsafe { sched_setaffinity(pid as i32, std::mem::size_of::<u64>(), &m as *const u64) };
    rc == 0
}

fn set_affinity_list(pid: u32, list: &str) -> bool {
    let cpus = parse_cpu_list(list);
    if cpus.is_empty() {
        return false;
    }
    apply_affinity_mask(pid, mask_from_cpus(&cpus))
}

// ---------------------------------------------------------------------------
// Detection
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    pub pid: u32,
    pub name: String,
    pub kind: String,
    pub cpu_jiffies: u64,
}

/// Classify a process by executable name and argv. Pure function so the
/// signature list is unit-testable without touching /proc.
pub fn classify(name: &str, argv: &str, extra: &[String]) -> Option<&'static str> {
    let lower = name.to_ascii_lowercase();
    let args = argv.to_ascii_lowercase();
    if lower.starts_with("chromium") || lower.starts_with("chrome") || lower.contains("headless_shell") {
        return Some("chromium");
    }
    if lower == "ffmpeg" || lower.starts_with("ffmpeg") || lower == "ffprobe" {
        return Some("ffmpeg");
    }
    if lower.starts_with("blender") {
        return Some("blender");
    }
    if lower == "node" || lower.starts_with("node") || lower == "bun" || lower == "deno" {
        if args.contains("remotion") || args.contains("hyperframes") || args.contains("hf render")
            || args.contains("puppeteer") || args.contains("playwright") || args.contains("chromium")
        {
            return Some("node");
        }
        return None;
    }
    for e in extra {
        let e = e.trim().to_ascii_lowercase();
        if e.is_empty() {
            continue;
        }
        if lower.contains(&e) || args.contains(&e) {
            return Some("custom");
        }
    }
    None
}

fn proc_cgroup(pid: u32) -> String {
    fs::read_to_string(format!("/proc/{}/cgroup", pid)).unwrap_or_default()
}

fn self_is_container(cfg: &CaventusConfig) -> bool {
    if let Ok(v) = std::env::var("CAVENTUS_RENDER_ASSUME_INSIDE") {
        return v == "1";
    }
    // On the Android host the guard sees container tasks with a cgroup path that
    // contains the Droidspaces container name, so the filter must stay on.
    if proc_cgroup(std::process::id()).contains(&cfg.render_cgroup_match) {
        return false;
    }
    // Inside the container the cgroup path is namespace-relative (no container
    // name) and PID 1 is the container init (systemd), not Android init.
    let p1 = read_trimmed(Path::new("/proc/1/comm")).unwrap_or_default();
    !p1.trim().eq_ignore_ascii_case("init")
}

fn proc_jiffies(pid: u32) -> u64 {
    let Ok(s) = fs::read_to_string(format!("/proc/{}/stat", pid)) else {
        return 0;
    };
    // field 14/15 = utime/stime (1-indexed), comm may contain spaces/parens
    let Some(idx) = s.rfind(')') else { return 0 };
    let rest: Vec<&str> = s[idx + 1..].split_whitespace().collect();
    let ut = rest.get(11).and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
    let st = rest.get(12).and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
    ut + st
}

/// Cheap scan of /proc. When the scanner itself runs inside the container the
/// PID namespace already isolates it, so the cgroup filter is skipped.
pub fn scan(cfg: &CaventusConfig) -> Vec<Candidate> {
    let inside = self_is_container(cfg);
    let extra: Vec<String> = cfg
        .render_bin_extra
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    let mut out = Vec::new();
    let Ok(rd) = fs::read_dir("/proc") else { return out };
    for ent in rd.flatten() {
        let name = ent.file_name();
        let Some(pid) = name.to_string_lossy().parse::<u32>().ok() else { continue };
        if pid == std::process::id() {
            continue;
        }
        let comm = read_trimmed(&ent.path().join("comm")).unwrap_or_default();
        let argv = fs::read(ent.path().join("cmdline"))
            .map(|b| {
                String::from_utf8_lossy(&b)
                    .replace('\0', " ")
                    .trim()
                    .to_string()
            })
            .unwrap_or_default();
        if argv.is_empty() && comm.is_empty() {
            continue;
        }
        let exe = argv
            .split_whitespace()
            .next()
            .map(|s| s.rsplit('/').next().unwrap_or(s).to_string())
            .unwrap_or_else(|| comm.clone());
        let Some(kind) = classify(&exe, &argv, &extra) else { continue };
        if !inside && !proc_cgroup(pid).contains(&cfg.render_cgroup_match) {
            continue;
        }
        out.push(Candidate {
            pid,
            name: if comm.is_empty() { exe } else { comm },
            kind: kind.to_string(),
            cpu_jiffies: proc_jiffies(pid),
        });
    }
    out.sort_by_key(|c| c.pid);
    out
}

pub fn hz() -> u64 {
    // USER_HZ is 100 on arm64 Android and on the container kernel alike
    100
}

struct Probe {
    ts: i64,
    jiffies: u64,
}

fn read_probe() -> Option<Probe> {
    let s = fs::read_to_string(probe_file()).ok()?;
    let mut it = s.trim().split('\t');
    let ts = it.next()?.parse().ok()?;
    let jiffies = it.next()?.parse().ok()?;
    Some(Probe { ts, jiffies })
}

fn write_probe(jiffies: u64, ts: i64) {
    let _ = write_atomic(&probe_file(), &format!("{}\t{}\n", ts, jiffies));
}

/// Total CPU% used by the matched processes since the previous probe.
pub fn measured_cpu_pct(prev: Option<(i64, u64)>, now_ts: i64, now_jiffies: u64) -> u64 {
    let Some((pts, pj)) = prev else { return 0 };
    let dt = (now_ts - pts).max(1) as u64;
    let dj = now_jiffies.saturating_sub(pj);
    dj.saturating_mul(100) / (hz().max(1) * dt).max(1)
}

// ---------------------------------------------------------------------------
// Apply / step
// ---------------------------------------------------------------------------

pub struct Applied {
    pub p6_khz: u64,
    pub p4_khz: u64,
    pub p0_khz: u64,
    pub gpu_max_khz: u64,
    pub gpu_min_khz: u64,
    pub uclamp_min: u64,
    pub ok: usize,
    pub tried: usize,
}

pub fn cpu_targets(cfg: &CaventusConfig, steps: u32) -> (u64, u64, u64) {
    let mut t6 = cfg.render_p6_mhz;
    let mut t4 = cfg.render_p4_mhz;
    let mut t0 = cfg.render_p0_mhz;
    for _ in 0..steps {
        t6 = step_down(t6, cfg.render_step_pct, 1000);
        t4 = step_down(t4, cfg.render_step_pct, 800);
        t0 = step_down(t0, cfg.render_step_pct, 600);
    }
    (t6 * 1000, t4 * 1000, t0 * 1000)
}

fn hw_max(rel: &str, fallback: u64) -> u64 {
    let dir = rel.rsplit_once('/').map(|(d, _)| d).unwrap_or("");
    read_trimmed(&node(&format!("{}/cpuinfo_max_freq", dir)))
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(fallback)
}

pub fn apply(cfg: &CaventusConfig, snap: &Snapshot, steps: u32) -> Applied {
    let (t6, t4, t0) = cpu_targets(cfg, steps);
    let targets = [t6, t4, t0];
    let hw = [
        hw_max(N_CPU_MAX[0], 2802000),
        hw_max(N_CPU_MAX[1], 2253000),
        hw_max(N_CPU_MAX[2], 1803000),
    ];
    let mut res = Applied {
        p6_khz: 0,
        p4_khz: 0,
        p0_khz: 0,
        gpu_max_khz: 0,
        gpu_min_khz: 0,
        uclamp_min: 0,
        ok: 0,
        tried: 0,
    };
    let mut caps = [0u64; 3];
    for i in 0..3 {
        let rel = N_CPU_MAX[i];
        let hal_cur = snap
            .nodes
            .get(rel)
            .and_then(|v| v.parse::<u64>().ok())
            .or_else(|| read_khz(rel))
            .unwrap_or(0);
        let thr = cooling_active(CD_CPU[i].1);
        let cap = pick_cpu_cap(hal_cur, targets[i], hw[i], thr);
        if cap == 0 {
            caps[i] = hal_cur;
            continue;
        }
        res.tried += 1;
        if write_node_checked(rel, &cap.to_string()) {
            res.ok += 1;
        }
        caps[i] = cap;
    }
    res.p6_khz = caps[0];
    res.p4_khz = caps[1];
    res.p0_khz = caps[2];

    // GPU: raise a floor so WebGL/SwiftShader uploads and freezes do not peg the
    // GPU at 151-400 MHz mid-frame; ceiling never exceeds the HAL window.
    let gpu_max_hal = snap
        .nodes
        .get(N_GPU_MAX)
        .and_then(|v| v.parse::<u64>().ok())
        .or_else(|| read_khz(N_GPU_MAX))
        .unwrap_or(848000);
    let gpu_thr = cooling_active(CD_GPU);
    let gpu_ceiling = if gpu_thr { gpu_max_hal } else { 848000.min(gpu_max_hal.max(cfg.render_gpu_max)) };
    let gpu_max = gpu_ceiling.min(cfg.render_gpu_max).max(400000);
    res.tried += 1;
    if write_node_checked(N_GPU_MAX, &gpu_max.to_string()) {
        res.ok += 1;
    }
    let gpu_min = cfg.render_gpu_floor.min(gpu_max);
    res.tried += 1;
    if write_node_checked(N_GPU_MIN, &gpu_min.to_string()) {
        res.ok += 1;
    }
    // kbase couples the hint bounds to the scaling bounds; mirror them so the
    // GPU keeps the same floor/ceiling through its power-policy path.
    res.tried += 1;
    if write_node_checked(N_GPU_HINT_MIN, &gpu_min.to_string()) {
        res.ok += 1;
    }
    res.tried += 1;
    if write_node_checked(N_GPU_HINT_MAX, &gpu_max.to_string()) {
        res.ok += 1;
    }
    res.gpu_max_khz = gpu_max;
    res.gpu_min_khz = gpu_min;

    // Scheduler floor for the container's group so workers are not parked at
    // the lowest OPP between frames.
    res.tried += 1;
    if write_node_checked(N_SYS_UCLAMP_MIN, &cfg.render_uclamp_min.to_string()) {
        res.ok += 1;
    }
    res.tried += 1;
    if write_node_checked(N_SYS_UCLAMP_MAX, "1024") {
        res.ok += 1;
    }
    res.uclamp_min = cfg.render_uclamp_min;

    // Protect container pages from host reclaim (soft, bounded).
    if cfg.render_memlow_mb > 0 {
        let bytes = (cfg.render_memlow_mb as u64) * 1024 * 1024;
        res.tried += 1;
        if write_node_checked(N_MEM_LOW, &bytes.to_string()) {
            res.ok += 1;
        }
    }
    res
}

fn set_render_proc_protection(cfg: &CaventusConfig, cpus: &[Candidate]) {
    if dry_run() {
        return;
    }
    let mut first = true;
    for c in cpus {
        let _ = fs::write(format!("/proc/{}/oom_score_adj", c.pid), cfg.render_oom_adj.to_string().as_bytes());
        let list = if first && !cfg.render_affinity_critical.is_empty() {
            &cfg.render_affinity_critical
        } else {
            &cfg.render_affinity
        };
        if !list.is_empty() {
            let _ = set_affinity_list(c.pid, list);
        }
        first = false;
    }
}

// ---------------------------------------------------------------------------
// Status
// ---------------------------------------------------------------------------

fn write_status_off(reason: &str) {
    let body = format!(
        "STATE=off\nREASON={}\nSTARTED=0\nREMAINING_S=0\nZONE=-\nPROCS=0\nNAMES=-\n\
         CPU_TARGET=0/0/0\nGPU=0/0\nUCLAMP_MIN=0\nBATT=0.0\nVSKIN=0.0\nBIG=0.0\nSTEPS=0\n\
         CHARGING=0\nUPDATED={}\n",
        reason,
        now_ymd_hms()
    );
    let _ = write_atomic(&status_file(), &body);
}

struct Status {
    state: String,
    reason: String,
    started: i64,
    remaining_s: i64,
    zone: String,
    procs: usize,
    names: String,
    cpu: String,
    gpu: String,
    uclamp_min: u64,
    batt: String,
    vskin: String,
    big: String,
    steps: u32,
    charging: u8,
}

impl Default for Status {
    fn default() -> Self {
        Status {
            state: "off".into(),
            reason: "-".into(),
            started: 0,
            remaining_s: 0,
            zone: "-".into(),
            procs: 0,
            names: "-".into(),
            cpu: "0/0/0".into(),
            gpu: "0/0".into(),
            uclamp_min: 0,
            batt: "0.0".into(),
            vskin: "0.0".into(),
            big: "0.0".into(),
            steps: 0,
            charging: 0,
        }
    }
}

impl Status {
    fn to_string(&self) -> String {
        format!(
            "STATE={}\nREASON={}\nSTARTED={}\nREMAINING_S={}\nZONE={}\nPROCS={}\nNAMES={}\n\
             CPU_TARGET={}\nGPU={}\nUCLAMP_MIN={}\nBATT={}\nVSKIN={}\nBIG={}\nSTEPS={}\nCHARGING={}\nUPDATED={}\n",
            self.state,
            self.reason,
            self.started,
            self.remaining_s,
            self.zone,
            self.procs,
            self.names,
            self.cpu,
            self.gpu,
            self.uclamp_min,
            self.batt,
            self.vskin,
            self.big,
            self.steps,
            self.charging,
            now_ymd_hms()
        )
    }
}

fn kv(s: &str, key: &str) -> String {
    for line in s.lines() {
        if let Some((k, v)) = line.split_once('=') {
            if k == key {
                return v.to_string();
            }
        }
    }
    String::new()
}

pub fn status() -> String {
    fs::read_to_string(status_file()).unwrap_or_default()
}

pub fn is_active() -> bool {
    kv(&status(), "STATE") == "active"
}

pub fn status_json_field() -> String {
    let mut s = status();
    if s.trim().is_empty() {
        s = Status::default().to_string();
    }
    let num = |k: &str, d: &str| {
        let v = kv(&s, k);
        if v.is_empty() {
            d.to_string()
        } else if v.chars().all(|c| c.is_ascii_digit() || c == '-') {
            v
        } else {
            format!("\"{}\"", v.replace('"', ""))
        }
    };
    format!(
        "{{\"state\":\"{}\",\"reason\":\"{}\",\"started\":{},\"remaining_s\":{},\"zone\":\"{}\",\"procs\":{},\"names\":\"{}\",\"cpu_target\":\"{}\",\"gpu\":\"{}\",\"uclamp_min\":{},\"batt_c\":\"{}\",\"vskin_c\":\"{}\",\"big_c\":\"{}\",\"steps\":{},\"charging\":{}}}",
        kv(&s, "STATE"),
        kv(&s, "REASON"),
        num("STARTED", "0"),
        num("REMAINING_S", "0"),
        kv(&s, "ZONE"),
        num("PROCS", "0"),
        kv(&s, "NAMES").replace('|', "/"),
        kv(&s, "CPU_TARGET"),
        kv(&s, "GPU"),
        num("UCLAMP_MIN", "0"),
        kv(&s, "BATT"),
        kv(&s, "VSKIN"),
        kv(&s, "BIG"),
        num("STEPS", "0"),
        num("CHARGING", "0")
    )
}

// ---------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------

pub struct StartArgs<'a> {
    pub cfg: &'a CaventusConfig,
    pub reason: &'a str,
    pub minutes: u64,
    pub candidates: Vec<Candidate>,
    pub zone: &'a str,
    pub batt: &'a str,
    pub vskin: &'a str,
    pub big: &'a str,
    pub charging: bool,
}

pub fn start(a: StartArgs) -> String {
    if state_file().exists() {
        return "ALREADY_ACTIVE".to_string();
    }
    let minutes = if a.minutes == 0 { a.cfg.render_max_min } else { a.minutes };
    let pids: Vec<(u32, String)> = a.candidates.iter().map(|c| (c.pid, c.name.clone())).collect();
    let snap = take_snapshot(a.cfg, a.reason, minutes, &pids);
    save_snapshot(&snap);
    let applied = apply(a.cfg, &snap, 0);
    set_render_proc_protection(a.cfg, &a.candidates);
    let names: Vec<String> = a.candidates.iter().map(|c| c.kind.clone()).collect();
    let mut names = names;
    names.dedup();
    let mut st = Status::default();
    st.state = "active".into();
    st.reason = a.reason.into();
    st.started = now_epoch();
    st.remaining_s = (minutes as i64) * 60;
    st.zone = a.zone.into();
    st.procs = a.candidates.len();
    st.names = if names.is_empty() { "-".to_string() } else { names.join("|") };
    st.cpu = format!(
        "{}/{}/{}",
        read_khz(N_CPU_MAX[0]).unwrap_or(applied.p6_khz) / 1000,
        read_khz(N_CPU_MAX[1]).unwrap_or(applied.p4_khz) / 1000,
        read_khz(N_CPU_MAX[2]).unwrap_or(applied.p0_khz) / 1000
    );
    st.gpu = format!(
        "{}/{}",
        read_khz(N_GPU_MAX).unwrap_or(applied.gpu_max_khz) / 1000,
        read_khz(N_GPU_MIN).unwrap_or(applied.gpu_min_khz) / 1000
    );
    st.uclamp_min = applied.uclamp_min;
    st.batt = a.batt.to_string();
    st.vskin = a.vskin.to_string();
    st.big = a.big.to_string();
    st.charging = if a.charging { 1 } else { 0 };
    let _ = write_atomic(&status_file(), &st.to_string());
    // keep the snapshot in sync with the applied caps (for step-down bookkeeping)
    let mut snap2 = snap.clone();
    snap2.meta.insert("p6".into(), applied.p6_khz.to_string());
    snap2.meta.insert("p4".into(), applied.p4_khz.to_string());
    snap2.meta.insert("p0".into(), applied.p0_khz.to_string());
    snap2.meta.insert("gpu_max".into(), applied.gpu_max_khz.to_string());
    snap2.meta.insert("gpu_min".into(), applied.gpu_min_khz.to_string());
    save_snapshot(&snap2);
    rt_event(&format!(
        "[render_enter] reason={} procs={} names={} zone={} cpu={}/{}/{}kHz gpu={}/{}kHz uclamp_sys_min={} target_min={} charging={} batt={}C vskin={}C big={}C ok={}/{}",
        a.reason,
        a.candidates.len(),
        st.names,
        a.zone,
        applied.p6_khz,
        applied.p4_khz,
        applied.p0_khz,
        applied.gpu_max_khz,
        applied.gpu_min_khz,
        applied.uclamp_min,
        minutes,
        if a.charging { 1 } else { 0 },
        a.batt,
        a.vskin,
        a.big,
        applied.ok,
        applied.tried
    ));
    format!("STARTED reason={} minutes={} cpu={}/{}/{}MHz", a.reason, minutes, applied.p6_khz / 1000, applied.p4_khz / 1000, applied.p0_khz / 1000)
}

pub fn stop(reason: &str) -> String {
    match load_snapshot() {
        Some(snap) => {
            let n = restore(&snap, reason);
            format!("STOPPED reason={} restored={}", reason, n)
        }
        None => {
            write_status_off(reason);
            "STOPPED reason=none".to_string()
        }
    }
}

/// One detect/decision tick. Cheap: `/proc` scan + at most a few sysfs writes.
pub struct Tick<'a> {
    pub cfg: &'a CaventusConfig,
    pub zone: &'a str,
    pub batt: &'a str,
    pub vskin: &'a str,
    pub big: &'a str,
    pub charging: bool,
    pub screen_off: bool,
}

pub fn tick(t: Tick) -> bool {
    let active = is_active();
    let cands = scan(t.cfg);
    let now = now_epoch();
    let total_jiffies: u64 = cands.iter().map(|c| c.cpu_jiffies).sum();
    let prev = read_probe();
    let cpu_pct = measured_cpu_pct(prev.map(|p| (p.ts, p.jiffies)), now, total_jiffies);
    write_probe(total_jiffies, now);

    let mut auto = read_auto_state();
    let busy = !cands.is_empty() && cpu_pct >= t.cfg.render_cpu_threshold;
    if busy {
        auto.last_busy = now;
    }

    if let Some(hit) = hard_limit_hit(to_deci(t.batt), to_deci(t.vskin), to_deci(t.big), t.cfg) {
        if active {
            rt_event(&format!(
                "[render_exit] reason={} batt={}C vskin={}C big={}C",
                hit, t.batt, t.vskin, t.big
            ));
            let _ = stop(hit);
        }
        write_auto_state(0, now, 0);
        return false;
    }

    if !active {
        let fresh = now - auto.last_ts <= (t.cfg.render_detect_interval_sec as i64 * 3).max(30);
        let hits = if busy {
            if fresh { auto.hits + 1 } else { 1 }
        } else {
            0
        };
        write_auto_state(hits, now, auto.last_busy);
        if t.cfg.render_auto == 1 && hits >= t.cfg.render_detect_hits.max(1) {
            let out = start(StartArgs {
                cfg: t.cfg,
                reason: "auto",
                minutes: 0,
                candidates: cands,
                zone: t.zone,
                batt: t.batt,
                vskin: t.vskin,
                big: t.big,
                charging: t.charging,
            });
            rt_event(&format!(
                "[render_auto] {} cpu_pct={} screen_off={}",
                out, cpu_pct, if t.screen_off { 1 } else { 0 }
            ));
            write_auto_state(0, now, now);
            return true;
        }
        return false;
    }

    // ---- active ----
    let snap = load_snapshot().unwrap_or_default();
    let started = snap.meta.get("started").and_then(|s| s.parse::<i64>().ok()).unwrap_or(now);
    let minutes = snap.meta.get("minutes").and_then(|s| s.parse::<u64>().ok()).unwrap_or(t.cfg.render_max_min);
    let steps = snap.meta.get("steps").and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);
    let remaining = (started + (minutes as i64) * 60) - now;
    write_auto_state(0, now, auto.last_busy);

    if remaining <= 0 {
        rt_event(&format!("[render_exit] reason=max_duration duration_s={}", now - started));
        let _ = stop("max_duration");
        return false;
    }
    if cands.is_empty() && auto.last_busy > 0 && now - auto.last_busy >= t.cfg.render_idle_sec as i64 {
        rt_event(&format!("[render_exit] reason=idle idle_s={}", now - auto.last_busy));
        let _ = stop("idle");
        return false;
    }

    // Thermal step-down: keep lowering the sustained ceiling while hot, so the
    // render converges instead of oscillating Z1 -> Z3.
    let hot = to_deci(t.vskin) >= (t.cfg.render_hard_vskin_c as i64 - 3) * 10
        || to_deci(t.batt) >= (t.cfg.render_hard_batt_c as i64 - 3) * 10
        || to_deci(t.big) >= (t.cfg.render_hard_big_c as i64 - 6) * 10;
    let mut new_steps = steps;
    if hot && now - started > 60 && steps < 4 {
        new_steps = steps + 1;
        let mut snap2 = snap.clone();
        snap2.meta.insert("steps".into(), new_steps.to_string());
        save_snapshot(&snap2);
        let a = apply(t.cfg, &snap, new_steps);
        rt_event(&format!(
            "[render_step] steps={} reason=thermal zone={} batt={}C vskin={}C big={}C cpu={}/{}/{}kHz gpu={}kHz",
            new_steps, t.zone, t.batt, t.vskin, t.big,
            a.p6_khz, a.p4_khz, a.p0_khz, a.gpu_max_khz
        ));
    }

    // Keep new workers protected (render pools grow/shrink during a job).
    set_render_proc_protection(t.cfg, &cands);

    let mut st = Status::default();
    st.state = "active".into();
    st.reason = snap.meta.get("reason").cloned().unwrap_or_else(|| "-".into());
    st.started = started;
    st.remaining_s = remaining;
    st.zone = t.zone.into();
    st.procs = cands.len();
    let mut kinds: Vec<String> = cands.iter().map(|c| c.kind.clone()).collect();
    kinds.sort();
    kinds.dedup();
    st.names = if kinds.is_empty() { "-".into() } else { kinds.join("|") };
    st.cpu = format!(
        "{}/{}/{}",
        read_khz(N_CPU_MAX[0]).unwrap_or(0) / 1000,
        read_khz(N_CPU_MAX[1]).unwrap_or(0) / 1000,
        read_khz(N_CPU_MAX[2]).unwrap_or(0) / 1000
    );
    st.gpu = format!(
        "{}/{}",
        read_khz(N_GPU_MAX).unwrap_or(0) / 1000,
        read_khz(N_GPU_MIN).unwrap_or(0) / 1000
    );
    st.uclamp_min = read_khz(N_SYS_UCLAMP_MIN).unwrap_or(t.cfg.render_uclamp_min);
    st.batt = t.batt.into();
    st.vskin = t.vskin.into();
    st.big = t.big.into();
    st.steps = new_steps;
    st.charging = if t.charging { 1 } else { 0 };
    let _ = write_atomic(&status_file(), &st.to_string());
    true
}

// auto-detect hysteresis state
fn auto_state_file() -> PathBuf {
    PathBuf::from(env_or("CAVENTUS_RENDER_AUTO_FILE", "/data/adb/caventus/render-auto.state"))
}

struct AutoState {
    hits: u32,
    last_ts: i64,
    last_busy: i64,
}

fn read_auto_state() -> AutoState {
    let s = fs::read_to_string(auto_state_file()).unwrap_or_default();
    let mut it = s.trim().split('\t');
    let hits = it.next().and_then(|v| v.parse::<u32>().ok()).unwrap_or(0);
    let last_ts = it.next().and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
    let last_busy = it.next().and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
    AutoState { hits, last_ts, last_busy }
}

fn write_auto_state(hits: u32, ts: i64, last_busy: i64) {
    let _ = write_atomic(&auto_state_file(), &format!("{}\t{}\t{}\n", hits, ts, last_busy));
}

// ---------------------------------------------------------------------------
// CLI
// ---------------------------------------------------------------------------

fn print_usage() {
    println!(
        "Usage: caventus-bin render <start|stop|status|status-json|eval|detect|recover|apply-tick>\n\
         \x20 start [--minutes N] [--reason R]\n\
         \x20 stop [--reason R]\n\
         \x20 status | status-json | detect | recover\n\
         \x20 eval --zone Z --batt C --vskin C --big C [--charging 0|1] [--screen off]\n"
    );
}

fn cfg_from_env() -> CaventusConfig {
    CaventusConfig::load(&PathBuf::from(env_or("CAVENTUS_CONFIG_ENV", "/data/adb/caventus/config.env")))
}

pub fn main(args: &[String]) -> i32 {
    let cmd = args.first().map(|s| s.as_str()).unwrap_or("status");
    let rest = if args.len() > 1 { &args[1..] } else { &[] };
    let cfg = cfg_from_env();
    match cmd {
        "start" => {
            if cfg.render_enabled == 0 {
                println!("RENDER_DISABLED_IN_CONFIG");
                return 0;
            }
            let mut minutes = 0u64;
            let mut reason = "manual".to_string();
            let mut i = 0;
            while i < rest.len() {
                match rest[i].as_str() {
                    "--minutes" => {
                        minutes = rest.get(i + 1).and_then(|v| v.parse().ok()).unwrap_or(0);
                        i += 2;
                    }
                    "--reason" => {
                        reason = rest.get(i + 1).cloned().unwrap_or_else(|| reason.clone());
                        i += 2;
                    }
                    _ => i += 1,
                }
            }
            let cands = scan(&cfg);
            println!(
                "{}",
                start(StartArgs {
                    cfg: &cfg,
                    reason: &reason,
                    minutes,
                    candidates: cands,
                    zone: "manual",
                    batt: "0.0",
                    vskin: "0.0",
                    big: "0.0",
                    charging: false,
                })
            );
            0
        }
        "stop" => {
            let mut reason = "manual".to_string();
            if let Some(v) = rest.first() {
                if v == "--reason" {
                    reason = rest.get(1).cloned().unwrap_or(reason);
                } else {
                    reason = v.clone();
                }
            }
            println!("{}", stop(&reason));
            0
        }
        "status" => {
            let s = status();
            if s.is_empty() {
                print!("{}", Status::default().to_string());
            } else {
                print!("{}", s);
            }
            0
        }
        "status-json" => {
            println!("{}", status_json_field());
            0
        }
        "detect" => {
            let cands = scan(&cfg);
            if cands.is_empty() {
                println!("none");
            } else {
                for c in cands {
                    println!("{} {} {} jiffies={}", c.pid, c.name, c.kind, c.cpu_jiffies);
                }
            }
            0
        }
        "recover" => {
            let restored = recover_if_stale();
            println!("RECOVERED={}", if restored { 1 } else { 0 });
            0
        }
        "eval" => {
            let mut zone = "Z0".to_string();
            let mut batt = "0.0".to_string();
            let mut vskin = "0.0".to_string();
            let mut big = "0.0".to_string();
            let mut charging = false;
            let mut screen_off = false;
            let mut i = 0;
            while i < rest.len() {
                let val = rest.get(i + 1).cloned().unwrap_or_default();
                match rest[i].as_str() {
                    "--zone" => zone = val,
                    "--batt" => batt = val,
                    "--vskin" => vskin = val,
                    "--big" => big = val,
                    "--charging" => charging = val == "1",
                    "--screen" => screen_off = val == "off",
                    _ => {}
                }
                i += 2;
            }
            let active = tick(Tick {
                cfg: &cfg,
                zone: &zone,
                batt: &batt,
                vskin: &vskin,
                big: &big,
                charging,
                screen_off,
            });
            println!("ACTIVE={}", if active { 1 } else { 0 });
            0
        }
        _ => {
            print_usage();
            1
        }
    }
}