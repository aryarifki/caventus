use crate::util::{env_or, fmt_mc_to_c, read_first_line, read_trimmed};
use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Default, Clone, Debug)]
pub struct SensorPaths {
    pub big: Option<PathBuf>,
    pub mid: Option<PathBuf>,
    pub little: Option<PathBuf>,
    pub g3d: Option<PathBuf>,
    pub batt: Option<PathBuf>,
    pub quiet: Option<PathBuf>,
    pub qi: Option<PathBuf>,
    pub gnss: Option<PathBuf>,
    pub usb2: Option<PathBuf>,
    pub disp: Option<PathBuf>,
    pub cd_cpu0: Option<PathBuf>,
    pub cd_cpu1: Option<PathBuf>,
    pub cd_cpu2: Option<PathBuf>,
    pub cd_gpu0: Option<PathBuf>,
    pub bl_brightness: Option<PathBuf>,
    pub bl_power: Option<PathBuf>,
}

impl SensorPaths {
    pub fn discover() -> Self {
        let mut s = Self::default();
        if let Ok(rd) = fs::read_dir("/sys/class/thermal") {
            for ent in rd.flatten() {
                let p = ent.path();
                let name = ent.file_name();
                let ns = name.to_string_lossy();
                if ns.starts_with("thermal_zone") {
                    if let Some(t) = read_trimmed(&p.join("type")) {
                        let temp = p.join("temp");
                        match t.as_str() {
                            "BIG" => s.big = Some(temp),
                            "MID" => s.mid = Some(temp),
                            "LITTLE" => s.little = Some(temp),
                            "G3D" => s.g3d = Some(temp),
                            "battery" => s.batt = Some(temp),
                            "quiet_therm" => s.quiet = Some(temp),
                            "qi_therm" => s.qi = Some(temp),
                            "gnss_tcxo_therm" => s.gnss = Some(temp),
                            "usb_pwr_therm2" => s.usb2 = Some(temp),
                            "disp_therm" => s.disp = Some(temp),
                            _ => {}
                        }
                    }
                } else if ns.starts_with("cooling_device") {
                    if let Some(t) = read_trimmed(&p.join("type")) {
                        match t.as_str() {
                            "thermal-cpufreq-0" => s.cd_cpu0 = Some(p),
                            "thermal-cpufreq-1" => s.cd_cpu1 = Some(p),
                            "thermal-cpufreq-2" => s.cd_cpu2 = Some(p),
                            "thermal-gpufreq-0" => s.cd_gpu0 = Some(p),
                            _ => {}
                        }
                    }
                }
            }
        }
        if let Ok(rd) = fs::read_dir("/sys/class/backlight") {
            for ent in rd.flatten() {
                let p = ent.path();
                let br = p.join("brightness");
                if br.is_file() {
                    s.bl_brightness = Some(br);
                    let bp = p.join("bl_power");
                    if bp.is_file() {
                        s.bl_power = Some(bp);
                    }
                    break;
                }
            }
        }
        s
    }

    pub fn read_tz_mc(path: &Option<PathBuf>) -> i64 {
        path.as_ref()
            .and_then(|p| read_trimmed(p))
            .and_then(|v| v.parse::<i64>().ok())
            .unwrap_or(0)
    }

    pub fn read_tz_c(&self, path: &Option<PathBuf>) -> String {
        let Some(p) = path.as_ref() else {
            return "N/A".to_string();
        };
        let Some(raw) = read_trimmed(p) else {
            return "N/A".to_string();
        };
        match raw.parse::<i64>() {
            Ok(v) => fmt_mc_to_c(v),
            Err(_) => raw,
        }
    }

    pub fn read_tz_c_or_zero(&self, path: &Option<PathBuf>) -> String {
        let mc = Self::read_tz_mc(path);
        if mc == 0 {
            "0.0".to_string()
        } else {
            fmt_mc_to_c(mc)
        }
    }

    pub fn read_cool_state(cd: &Option<PathBuf>) -> String {
        let Some(p) = cd.as_ref() else {
            return "N/A".to_string();
        };
        let cur = read_trimmed(&p.join("cur_state")).unwrap_or_else(|| "?".to_string());
        let max = read_trimmed(&p.join("max_state")).unwrap_or_else(|| "?".to_string());
        format!("{}/{}", cur, max)
    }

    pub fn compute_vskin_from_mc(
        qi: i64,
        gnss: i64,
        quiet: i64,
        batt: i64,
        usb2: i64,
        disp: i64,
    ) -> String {
        let mut maxv: Option<i64> = None;
        let mut push = |v: i64| {
            maxv = Some(match maxv {
                Some(m) if m >= v => m,
                _ => v,
            });
        };
        if qi > 0 || gnss > 0 {
            push((25 * qi + 75 * gnss) / 100 - 4500);
        }
        if qi > 0 || quiet > 0 {
            push((25 * qi + 75 * quiet) / 100);
        }
        if qi > 0 || batt > 0 {
            push((22 * qi + 78 * batt) / 100 - 500);
        }
        if disp > 0 && usb2 > 0 {
            push((16 * usb2 + 84 * disp) / 100 + 1500);
        }
        if quiet > 0 && batt > 0 {
            push((215 * quiet - 115 * batt) / 100 - 2000);
        }
        match maxv {
            Some(v) => fmt_mc_to_c(v),
            None => "0.0".to_string(),
        }
    }

    pub fn compute_vskin_c(&self) -> String {
        if let Ok(mock) = env::var("CAVENTUS_GUARD_MOCK_VSKIN") {
            if !mock.is_empty() {
                return mock;
            }
        }
        Self::compute_vskin_from_mc(
            Self::read_tz_mc(&self.qi),
            Self::read_tz_mc(&self.gnss),
            Self::read_tz_mc(&self.quiet),
            Self::read_tz_mc(&self.batt),
            Self::read_tz_mc(&self.usb2),
            Self::read_tz_mc(&self.disp),
        )
    }
}

#[derive(Default, Clone, Debug)]
pub struct MemInfo {
    pub total_kb: u64,
    pub free_kb: u64,
    pub avail_kb: u64,
    pub cached_kb: u64,
    pub anon_kb: u64,
    pub swap_total_kb: u64,
    pub swap_free_kb: u64,
    pub s_unreclaim_kb: u64,
    pub page_tables_kb: u64,
}

impl MemInfo {
    pub fn swap_used_kb(&self) -> u64 {
        self.swap_total_kb.saturating_sub(self.swap_free_kb)
    }
}

pub fn read_meminfo() -> MemInfo {
    let mut m = MemInfo::default();
    let Ok(s) = fs::read_to_string("/proc/meminfo") else {
        return m;
    };
    for line in s.lines() {
        let mut it = line.split_whitespace();
        let Some(k) = it.next() else { continue };
        let Some(v) = it.next().and_then(|x| x.parse::<u64>().ok()) else {
            continue;
        };
        match k {
            "MemTotal:" => m.total_kb = v,
            "MemFree:" => m.free_kb = v,
            "MemAvailable:" => m.avail_kb = v,
            "Cached:" => m.cached_kb = v,
            "AnonPages:" => m.anon_kb = v,
            "SwapTotal:" => m.swap_total_kb = v,
            "SwapFree:" => m.swap_free_kb = v,
            "SUnreclaim:" => m.s_unreclaim_kb = v,
            "PageTables:" => m.page_tables_kb = v,
            _ => {}
        }
    }
    m
}

#[derive(Default, Clone, Copy, Debug)]
pub struct VmStat {
    pub pswpin: u64,
    pub pswpout: u64,
    pub pgmajfault: u64,
    pub pgsteal_direct: u64,
    pub allocstall: u64,
    pub oom_kill: u64,
}

pub fn read_vmstat() -> VmStat {
    let mut v = VmStat::default();
    let Ok(s) = fs::read_to_string("/proc/vmstat") else {
        return v;
    };
    for line in s.lines() {
        let mut it = line.split_whitespace();
        let Some(k) = it.next() else { continue };
        let Some(val) = it.next().and_then(|x| x.parse::<u64>().ok()) else {
            continue;
        };
        match k {
            "pswpin" => v.pswpin = val,
            "pswpout" => v.pswpout = val,
            "pgmajfault" => v.pgmajfault = val,
            "pgsteal_direct" => v.pgsteal_direct = val,
            "allocstall_normal" | "allocstall_movable" | "allocstall_dma32" => {
                v.allocstall = v.allocstall.saturating_add(val);
            }
            "oom_kill" => v.oom_kill = val,
            _ => {}
        }
    }
    v
}

pub fn read_zram_mm_stat() -> (u64, u64, u64) {
    let Ok(s) = fs::read_to_string("/sys/block/zram0/mm_stat") else {
        return (0, 0, 0);
    };
    let mut it = s.split_whitespace();
    let orig = it.next().and_then(|x| x.parse::<u64>().ok()).unwrap_or(0);
    let comp = it.next().and_then(|x| x.parse::<u64>().ok()).unwrap_or(0);
    let mem = it.next().and_then(|x| x.parse::<u64>().ok()).unwrap_or(0);
    (orig, comp, mem)
}

pub fn read_zram_bd_count() -> u64 {
    let Ok(s) = fs::read_to_string("/sys/block/zram0/bd_stat") else {
        return 0;
    };
    s.split_whitespace()
        .next()
        .and_then(|x| x.parse::<u64>().ok())
        .unwrap_or(0)
}

pub fn read_psi_avg10(path: &str, kind: &str) -> String {
    let Ok(s) = fs::read_to_string(path) else {
        return if kind == "some" { "N/A".to_string() } else { "0.00".to_string() };
    };
    for line in s.lines() {
        let mut it = line.split_whitespace();
        if it.next() == Some(kind) {
            for tok in it {
                if let Some(val) = tok.strip_prefix("avg10=") {
                    return val.to_string();
                }
            }
        }
    }
    "0.00".to_string()
}

pub fn read_uptime_s() -> u64 {
    read_trimmed(Path::new("/proc/uptime"))
        .and_then(|s| s.split_whitespace().next()?.split('.').next()?.parse::<u64>().ok())
        .unwrap_or(0)
}

pub fn read_policy_mhz(pol: &str) -> u64 {
    let p = format!("/sys/devices/system/cpu/cpufreq/{}/scaling_cur_freq", pol);
    read_trimmed(Path::new(&p))
        .and_then(|s| s.parse::<u64>().ok())
        .map(|khz| khz / 1000)
        .unwrap_or(0)
}

pub fn read_gpu_mhz() -> u64 {
    read_trimmed(Path::new("/sys/devices/platform/1c500000.mali/cur_freq"))
        .and_then(|s| s.parse::<u64>().ok())
        .map(|khz| khz / 1000)
        .unwrap_or(0)
}

pub fn read_batt_ma() -> i64 {
    read_trimmed(Path::new("/sys/class/power_supply/battery/current_now"))
        .and_then(|s| s.parse::<i64>().ok())
        .map(|ua| if ua < 0 { (ua - 500) / 1000 } else { (ua + 500) / 1000 })
        .unwrap_or(0)
}

pub fn read_batt_pct() -> u64 {
    read_trimmed(Path::new("/sys/class/power_supply/battery/capacity"))
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0)
}

pub fn read_batt_uah() -> u64 {
    if let Ok(mock) = env::var("CAVENTUS_GUARD_MOCK_CHARGE_UAH") {
        if let Ok(v) = mock.parse::<u64>() {
            return v;
        }
    }
    read_trimmed(Path::new("/sys/class/power_supply/battery/charge_counter"))
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0)
}

pub fn read_top_rss_procs(limit: usize) -> Vec<(u32, u64, String)> {
    let mut out = Vec::new();
    let Ok(rd) = fs::read_dir("/proc") else {
        return out;
    };
    for ent in rd.flatten() {
        let name = ent.file_name();
        let Ok(pid) = name.to_string_lossy().parse::<u32>() else {
            continue;
        };
        let p = ent.path();
        let Ok(statm) = fs::read_to_string(p.join("statm")) else {
            continue;
        };
        let rss_pages = statm
            .split_whitespace()
            .nth(1)
            .and_then(|x| x.parse::<u64>().ok())
            .unwrap_or(0);
        if rss_pages == 0 {
            continue;
        }
        let comm = read_trimmed(&p.join("comm")).unwrap_or_else(|| "?".to_string());
        out.push((pid, rss_pages * 4, comm));
    }
    out.sort_by(|a, b| b.1.cmp(&a.1));
    out.truncate(limit);
    out
}

pub fn read_wakeup_sources_map() -> HashMap<String, (u64, u64)> {
    let mut map = HashMap::new();
    let file = env_or("CAVENTUS_WAKEUP_SOURCES_FILE", "/sys/kernel/debug/wakeup_sources");
    if let Ok(s) = fs::read_to_string(&file) {
        for (idx, line) in s.lines().enumerate() {
            if idx == 0 {
                continue;
            }
            let cols: Vec<&str> = line.split('\t').collect();
            if cols.len() >= 7 {
                let nm = cols[0].trim();
                let wk = cols[3].trim().parse::<u64>().unwrap_or(0);
                let tot = cols[6].trim().parse::<u64>().unwrap_or(0);
                if !nm.is_empty() && (wk > 0 || tot > 0) {
                    map.insert(nm.to_string(), (wk, tot));
                }
            }
        }
        if !map.is_empty() {
            return map;
        }
    }
    if let Ok(rd) = fs::read_dir("/sys/class/wakeup") {
        for ent in rd.flatten() {
            let p = ent.path();
            let Some(nm) = read_trimmed(&p.join("name")) else {
                continue;
            };
            let wk = read_trimmed(&p.join("wakeup_count"))
                .and_then(|v| v.parse::<u64>().ok())
                .unwrap_or(0);
            let tot = read_trimmed(&p.join("total_time_ms"))
                .and_then(|v| v.parse::<u64>().ok())
                .unwrap_or(0);
            if wk > 0 || tot > 0 {
                map.insert(nm, (wk, tot));
            }
        }
    }
    map
}

pub fn read_top_swap_procs(limit: usize) -> Vec<(u64, u64, u32, String)> {
    let mut out = Vec::new();
    let Ok(rd) = fs::read_dir("/proc") else {
        return out;
    };
    for ent in rd.flatten() {
        let fname = ent.file_name();
        let Some(pstr) = fname.to_str() else { continue };
        if !pstr.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let Ok(pid) = pstr.parse::<u32>() else { continue };
        let Ok(st) = fs::read_to_string(ent.path().join("status")) else {
            continue;
        };
        let mut name = String::new();
        let mut rss_kb: u64 = 0;
        let mut swap_kb: u64 = 0;
        for line in st.lines() {
            if let Some(rest) = line.strip_prefix("Name:") {
                name = rest.trim().to_string();
            } else if let Some(rest) = line.strip_prefix("VmRSS:") {
                rss_kb = rest
                    .split_whitespace()
                    .next()
                    .and_then(|x| x.parse::<u64>().ok())
                    .unwrap_or(0);
            } else if let Some(rest) = line.strip_prefix("VmSwap:") {
                swap_kb = rest
                    .split_whitespace()
                    .next()
                    .and_then(|x| x.parse::<u64>().ok())
                    .unwrap_or(0);
            }
        }
        if swap_kb > 0 && !name.is_empty() {
            let cmd = read_trimmed(&ent.path().join("cmdline"))
                .map(|c| c.replace('\0', " "))
                .unwrap_or_default();
            let label = cmd
                .split_whitespace()
                .next()
                .filter(|s| !s.is_empty())
                .map(|s| s.rsplit('/').next().unwrap_or(s).to_string())
                .unwrap_or(name);
            out.push((swap_kb, rss_kb, pid, label));
        }
    }
    out.sort_unstable_by(|a, b| b.0.cmp(&a.0));
    out.truncate(limit);
    out
}

pub fn extract_bracketed(path: &Path) -> String {
    let s = read_first_line(path);
    if let Some(a) = s.find('[') {
        if let Some(b) = s[a + 1..].find(']') {
            return s[a + 1..a + 1 + b].to_string();
        }
    }
    if s.is_empty() {
        "N/A".to_string()
    } else {
        s
    }
}
