mod config;
mod ctl;
mod diag;
mod events;
mod ghostgms;
mod guard;
mod render;
mod sysfs;
mod util;

use std::env;
use std::process;

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let sub = args.first().map(|s| s.as_str()).unwrap_or("version");
    let rest = if args.len() > 1 { &args[1..] } else { &[] };
    let code = match sub {
        "version" | "--version" | "-V" => {
            println!("caventus-bin {}", env!("CARGO_PKG_VERSION"));
            0
        }
        "guard" => guard::main(rest),
        "diag" => diag::main(rest),
        "ghostgms" => ghostgms::main(rest),
        "ctl" => ctl::main(rest),
        "render" => render::main(rest),
        _ => {
            eprintln!("Usage: caventus-bin {{version|guard|diag|ghostgms|ctl}} ...");
            1
        }
    };
    process::exit(code);
}

#[cfg(test)]
mod tests {
    use super::ghostgms::{components_for_mode, AGG_EXTRA_COMPONENTS, SAFE_COMPONENTS};
    use super::guard::decide_thermal_zone;
    use super::render::{
        classify, cpu_targets, hard_limit_hit, mask_from_cpus, measured_cpu_pct, parse_cpu_list,
        pick_cpu_cap, step_down, Snapshot, Tick,
    };
    use super::sysfs::SensorPaths;
    use super::util::{json_escape, to_deci};

    #[test]
    fn test_to_deci() {
        assert_eq!(to_deci("37.6"), 376);
        assert_eq!(to_deci("80"), 800);
        assert_eq!(to_deci("-15.2"), -152);
        assert_eq!(to_deci("0.0"), 0);
    }

    #[test]
    fn test_decide_thermal_zone_hysteresis() {
        assert_eq!(decide_thermal_zone("balanced", "Z0", "37.4", "55", "34"), "Z0");
        assert_eq!(decide_thermal_zone("balanced", "Z0", "37.6", "55", "34"), "Z1");
        assert_eq!(decide_thermal_zone("balanced", "Z1", "36.5", "55", "34"), "Z1");
        assert_eq!(decide_thermal_zone("balanced", "Z1", "35.9", "55", "34"), "Z0");
        assert_eq!(decide_thermal_zone("balanced", "Z3", "30.0", "81.0", "30.0"), "Z3");
        assert_eq!(decide_thermal_zone("balanced", "Z3", "30.0", "76.0", "30.0"), "Z2");
        assert_eq!(decide_thermal_zone("off", "Z0", "44.0", "90", "45"), "OFF");
    }

    #[test]
    fn test_vskin_formula() {
        assert_eq!(SensorPaths::compute_vskin_from_mc(0, 0, 0, 0, 0, 0), "0.0");
        // qi=40000, quiet=38000 -> v2 = 0.25*40000 + 0.75*38000 = 38500 -> 38.5
        assert_eq!(
            SensorPaths::compute_vskin_from_mc(40000, 0, 38000, 36000, 0, 0),
            "38.5"
        );
    }

    #[test]
    fn test_json_escape() {
        assert_eq!(json_escape("a\"b\\c\n"), "a\\\"b\\\\c\\n");
    }


    // ---- Render Mode ----------------------------------------------------

    #[test]
    fn test_render_pick_cpu_cap_never_fights_hal() {
        // HAL throttling: never ask for more than the HAL currently allows
        assert_eq!(pick_cpu_cap(1582000, 2802000, 2802000, true), 1582000);
        // HAL idle: allowed to use our sustained target
        assert_eq!(pick_cpu_cap(2802000, 2401000, 2802000, false), 2401000);
        // target above hw max is clamped
        assert_eq!(pick_cpu_cap(2802000, 3000000, 2802000, false), 2802000);
        // unreadable node value -> 0 means "hands off" (caller skips the write)
        assert_eq!(pick_cpu_cap(0, 2035000, 2802000, false), 0);
    }

    #[test]
    fn test_render_step_down_monotonic() {
        let a = step_down(2035000, 12, 1000000);
        let b = step_down(a, 12, 1000000);
        assert!(a < 2035000 && b < a);
        assert_eq!(step_down(1000000, 12, 1000000), 1000000);
    }

    #[test]
    fn test_render_cpu_targets_from_config() {
        let cfg = super::config::CaventusConfig::default();
        let (p6, p4, p0) = cpu_targets(&cfg, 0);
        assert_eq!((p6 / 1000, p4 / 1000, p0 / 1000), (2802, 2253, 1803));
        let (s6, _, _) = cpu_targets(&cfg, 1);
        assert!(s6 < p6);
    }

    #[test]
    fn test_render_hard_limits() {
        let cfg = super::config::CaventusConfig::default();
        assert_eq!(hard_limit_hit(410, 400, 700, &cfg), None);
        assert_eq!(hard_limit_hit(430, 400, 700, &cfg), Some("battery_hard"));
        assert_eq!(hard_limit_hit(410, 440, 700, &cfg), Some("vskin_hard"));
        assert_eq!(hard_limit_hit(410, 400, 850, &cfg), Some("big_hard"));
    }

    #[test]
    fn test_render_classify_signatures() {
        let extra: Vec<String> = vec!["cpp-3d-styles".to_string(), "render_bench".to_string()];
        assert_eq!(classify("chromium", "--headless --screenshot", &extra), Some("chromium"));
        assert_eq!(classify("chrome-headless-shell", "--dump-dom", &extra), Some("chromium"));
        assert_eq!(classify("node", "node /usr/lib/remotion/cli render", &extra), Some("node"));
        assert_eq!(
            classify("node", "node ./node_modules/hyperframes/bin render", &extra),
            Some("node")
        );
        assert_eq!(classify("ffmpeg", "-i in.mp4 out.mp4", &extra), Some("ffmpeg"));
        assert_eq!(classify("blender", "-b scene.blend -f 1", &extra), Some("blender"));
        assert_eq!(classify("cpp-3d-styles", "--frames 0 8", &extra), Some("custom"));
        // daily use must not look like a render
        assert_eq!(classify("node", "node --version", &extra), None);
        assert_eq!(classify("code", "code --status", &extra), None);
        assert_eq!(classify("python3", "python3 tools/state_snapshot.py", &extra), None);
    }

    #[test]
    fn test_render_measured_cpu_pct() {
        // 200 jiffies over 2s at USER_HZ=100 -> 100% of one core
        assert_eq!(measured_cpu_pct(Some((1000, 500)), 1002, 700), 100);
        // no previous sample -> 0 (never auto-enters on the first tick)
        assert_eq!(measured_cpu_pct(None, 1000, 100), 0);
        // clock jump backwards must not explode
        assert_eq!(measured_cpu_pct(Some((2000, 900)), 1990, 950), 50);
    }

    #[test]
    fn test_render_cpu_list_and_mask() {
        assert_eq!(parse_cpu_list("4-7"), vec![4, 5, 6, 7]);
        assert_eq!(parse_cpu_list("6,7"), vec![6, 7]);
        assert_eq!(parse_cpu_list(" 2 , 4-5 "), vec![2, 4, 5]);
        assert_eq!(mask_from_cpus(&[0, 7]), 0b1000_0001);
        assert_eq!(mask_from_cpus(&[]), 0);
    }

    #[test]
    fn test_render_snapshot_roundtrip() {
        let mut snap = Snapshot::default();
        snap.nodes.insert("A".into(), "1".into());
        snap.nodes.insert("B".into(), "2".into());
        snap.pids.push((4242, "0-7".into(), "-600".into()));
        snap.meta.insert("minutes".into(), "120".into());
        let text = snap.to_string_pub();
        let back = Snapshot::parse_pub(&text);
        assert_eq!(back.nodes.get("A").map(|s| s.as_str()), Some("1"));
        assert_eq!(back.pids.len(), 1);
        assert_eq!(back.pids[0].0, 4242);
        assert_eq!(back.meta.get("minutes").map(|s| s.as_str()), Some("120"));
    }

    #[test]
    fn test_render_tick_is_struct() {
        // compile-time guard: Tick must stay cheap to build per poll
        let cfg = super::config::CaventusConfig::default();
        let t = Tick { cfg: &cfg, zone: "Z2", batt: "40.0", vskin: "39.0", big: "60.0", charging: true, screen_off: false };
        assert_eq!(t.zone, "Z2");
    }

    #[test]
    fn test_ghostgms_excludes_core_ipc() {
        assert_eq!(SAFE_COMPONENTS.len(), 36);
        assert_eq!(AGG_EXTRA_COMPONENTS.len(), 106);
        let all = components_for_mode("aggressive").unwrap();
        assert!(!all.iter().any(|c| c.contains("GmsIntentOperationService")));
    }

    #[test]
    fn test_inotify_atomic_config_reload() {
        let mut dir = std::env::temp_dir();
        dir.push(format!("caventus_ino_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let cfg = dir.join("config.env");
        let tmp = dir.join("config.env.tmp");
        let watcher = super::events::KernelWatcher::new(&cfg, None, false);
        std::fs::write(&tmp, "THERMAL_PROFILE=cool\n").unwrap();
        std::fs::rename(&tmp, &cfg).unwrap();
        let ev = watcher.wait(500);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(ev.config_changed, "expected inotify config_changed=true after atomic rename");
    }
}
