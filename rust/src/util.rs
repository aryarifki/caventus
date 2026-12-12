use std::env;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

static TZ_OFFSET_SECS: OnceLock<i64> = OnceLock::new();

pub fn env_or(key: &str, default: &str) -> String {
    match env::var(key) {
        Ok(v) if !v.is_empty() => v,
        _ => default.to_string(),
    }
}

pub fn moddir() -> PathBuf {
    if let Ok(v) = env::var("CAVENTUS_MODDIR") {
        if !v.is_empty() {
            return PathBuf::from(v);
        }
    }
    if let Ok(exe) = env::current_exe() {
        if let Some(bin_dir) = exe.parent() {
            if let Some(mod_dir) = bin_dir.parent() {
                return mod_dir.to_path_buf();
            }
        }
    }
    PathBuf::from("/data/adb/modules/caventus_oriole_ram")
}

pub fn read_trimmed(path: &Path) -> Option<String> {
    let s = fs::read_to_string(path).ok()?;
    let t = s.trim();
    if t.is_empty() {
        None
    } else {
        Some(t.to_string())
    }
}

pub fn read_first_line(path: &Path) -> String {
    match fs::read_to_string(path) {
        Ok(s) => s
            .lines()
            .next()
            .unwrap_or("")
            .trim_end_matches('\r')
            .to_string(),
        Err(_) => "N/A".to_string(),
    }
}

pub fn ensure_parent_dir(path: &Path) {
    if let Some(p) = path.parent() {
        let _ = fs::create_dir_all(p);
    }
}

pub fn write_atomic(path: &Path, content: &str) -> io::Result<()> {
    ensure_parent_dir(path);
    let pid = std::process::id();
    let tmp = path.with_file_name(format!(
        "{}.tmp.{}",
        path.file_name().and_then(|n| n.to_str()).unwrap_or("tmp"),
        pid
    ));
    fs::write(&tmp, content.as_bytes())?;
    fs::rename(&tmp, path)
}

pub fn append_line(path: &Path, line: &str) {
    ensure_parent_dir(path);
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{}", line);
    }
}

pub fn file_size_bytes(path: &Path) -> u64 {
    fs::metadata(path).map(|m| m.len()).unwrap_or(0)
}

pub fn dir_size_kb(dir: &Path) -> u64 {
    let mut total: u64 = 0;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        if let Ok(rd) = fs::read_dir(&d) {
            for ent in rd.flatten() {
                let p = ent.path();
                if let Ok(meta) = ent.metadata() {
                    if meta.is_dir() {
                        stack.push(p);
                    } else {
                        total = total.saturating_add(meta.len());
                    }
                }
            }
        }
    }
    (total + 1023) / 1024
}

fn tz_offset_secs() -> i64 {
    *TZ_OFFSET_SECS.get_or_init(|| {
        if let Ok(out) = Command::new("date")
            .arg("+%z")
            .stdin(Stdio::null())
            .output()
        {
            if out.status.success() {
                let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if s.len() == 5 {
                    let sign = if s.starts_with('-') { -1i64 } else { 1i64 };
                    if let (Ok(hh), Ok(mm)) = (s[1..3].parse::<i64>(), s[3..5].parse::<i64>()) {
                        return sign * (hh * 3600 + mm * 60);
                    }
                }
            }
        }
        0
    })
}

pub fn now_epoch() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

// Howard Hinnant civil_from_days
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = y + if m <= 2 { 1 } else { 0 };
    (y, m as u32, d as u32)
}

fn format_epoch(epoch: i64) -> (i64, u32, u32, u32, u32, u32) {
    let local = epoch + tz_offset_secs();
    let days = local.div_euclid(86400);
    let sod = local.rem_euclid(86400) as u32;
    let (y, m, d) = civil_from_days(days);
    let hh = sod / 3600;
    let mm = (sod % 3600) / 60;
    let ss = sod % 60;
    (y, m, d, hh, mm, ss)
}

pub fn now_hms() -> String {
    let (_, _, _, hh, mm, ss) = format_epoch(now_epoch());
    format!("{:02}:{:02}:{:02}", hh, mm, ss)
}

pub fn now_ymd_hms() -> String {
    let (y, m, d, hh, mm, ss) = format_epoch(now_epoch());
    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", y, m, d, hh, mm, ss)
}

pub fn to_deci(s: &str) -> i64 {
    let s = s.trim();
    let (neg, rest) = if let Some(r) = s.strip_prefix('-') {
        (true, r)
    } else {
        (false, s)
    };
    let (int_p, frac_d) = match rest.split_once('.') {
        Some((i, f)) => {
            let d = f.bytes().next().and_then(|b| {
                if b.is_ascii_digit() {
                    Some((b - b'0') as i64)
                } else {
                    None
                }
            });
            (i, d.unwrap_or(0))
        }
        None => (rest, 0),
    };
    let int_v = if int_p.is_empty() {
        0
    } else {
        int_p.parse::<i64>().unwrap_or(0)
    };
    let val = int_v * 10 + frac_d;
    if neg {
        -val
    } else {
        val
    }
}

pub fn fmt_mc_to_c(raw: i64) -> String {
    let sign = if raw < 0 { "-" } else { "" };
    let abs = raw.abs();
    if abs >= 1000 {
        let round = (abs + 50) / 100;
        format!("{}{}.{}", sign, round / 10, round % 10)
    } else {
        format!("{}{}.0", sign, abs)
    }
}

pub fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\r' => {}
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {}
            c => out.push(c),
        }
    }
    out
}

pub fn valid_pkg_name(s: &str) -> bool {
    if !s.contains('.') {
        return false;
    }
    let mut bytes = s.bytes();
    match bytes.next() {
        Some(b) if b.is_ascii_alphanumeric() => {}
        _ => return false,
    }
    bytes.all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'.')
}

pub fn is_pid_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    Path::new(&format!("/proc/{}", pid)).exists()
}

pub fn is_pid_matching(pid: u32, must_contain_any: &[&str]) -> bool {
    if !is_pid_alive(pid) {
        return false;
    }
    if must_contain_any.is_empty() {
        return true;
    }
    if let Ok(raw) = fs::read(format!("/proc/{}/cmdline", pid)) {
        if !raw.is_empty() {
            let cmd = String::from_utf8_lossy(
                &raw.iter().map(|&b| if b == 0 { b' ' } else { b }).collect::<Vec<u8>>(),
            )
            .into_owned();
            return must_contain_any.iter().any(|pat| {
                pat.split_whitespace().all(|tok| cmd.contains(tok))
            });
        }
    }
    true
}

pub fn kill_pid(pid: u32, force: bool) {
    if pid == 0 {
        return;
    }
    let sig = if force { "-9" } else { "-15" };
    let _ = Command::new("kill")
        .arg(sig)
        .arg(pid.to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

pub fn set_daemon_oom_adj() {
    let _ = fs::write("/proc/self/oom_score_adj", "-900");
    let pid = std::process::id().to_string();
    let _ = Command::new("renice")
        .args(["-n", "5", &pid])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

pub fn run_cmd_quiet(prog: &str, args: &[&str]) -> bool {
    Command::new(prog)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

pub fn run_cmd_output(prog: &str, args: &[&str]) -> Option<Output> {
    Command::new(prog)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .ok()
}

pub fn cmd_exists(prog: &str) -> bool {
    if prog.starts_with('/') {
        return Path::new(prog).is_file();
    }
    if let Ok(path) = env::var("PATH") {
        for dir in path.split(':') {
            if Path::new(dir).join(prog).is_file() {
                return true;
            }
        }
    }
    false
}
