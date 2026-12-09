mod config;
mod ctl;
mod diag;
mod events;
mod ghostgms;
mod guard;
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
