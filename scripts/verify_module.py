#!/usr/bin/env python3
"""Verification suite for Caventus Pixel 6 (oriole) KernelSU module + WebUI."""

from __future__ import annotations

import hashlib
import json
import os
from pathlib import Path
import platform
import struct
import subprocess
import sys
import tempfile
import zipfile

ROOT = Path(__file__).resolve().parent.parent
MODULE_DIR = ROOT / "module"
DIST_DIR = ROOT / "dist"

REQUIRED_PROP_KEYS = {"id", "name", "version", "versionCode", "author", "description"}
REQUIRED_SYSTEM_PROPS = {
    "pm.dexopt.install": "speed-profile",
    "pm.dexopt.bg-dexopt": "speed-profile",
    "dalvik.vm.madvise.odexfile.size": "67108864",
    "dalvik.vm.madvise.vdexfile.size": "67108864",
    "ro.lmk.use_psi": "true",
    "ro.lmk.use_minfree_levels": "false",
    "ro.lmk.psi_partial_stall_ms": "70",
    "ro.lmk.psi_complete_stall_ms": "500",
    "ro.lmk.thrashing_limit": "35",
    "ro.lmk.swap_free_low_percentage": "20",
    "ro.lmk.swap_util_max": "90",
    "mmd.zram.enabled": "true",
    "mmd.zram.size": "6442450944",
    "mmd.zram.comp_algorithm": "lz77eh",
    "mmd.zram.writeback.huge_idle.enabled": "true",
    "persist.traced.enable": "0",
    "debug.atrace.tags.enableflags": "0",
    "persist.sys.trace.default": "0",
}


def check_lf_line_endings() -> None:
    for p in sorted(MODULE_DIR.rglob("*")):
        if p.is_file():
            raw = p.read_bytes()
            if raw.startswith(b"\x7fELF"):
                continue
            if b"\r" in raw:
                raise AssertionError(f"CRLF detected in {p.relative_to(ROOT)}")
    print("PASS: line endings (all LF)")


def check_rust_binary() -> None:
    bin_path = MODULE_DIR / "bin" / "caventus-bin"
    assert bin_path.is_file(), f"Missing {bin_path}"
    raw = bin_path.read_bytes()
    assert raw.startswith(b"\x7fELF"), "caventus-bin is not an ELF binary"
    e_machine = struct.unpack_from("<H", raw, 18)[0]
    assert e_machine == 183, f"Expected EM_AARCH64 (183), got {e_machine}"
    if platform.machine() in ("aarch64", "arm64"):
        res = subprocess.run([str(bin_path), "version"], capture_output=True, text=True)
        assert res.returncode == 0, f"caventus-bin version failed: {res.stderr}"
        assert "caventus-bin 2.3.0" in res.stdout, f"Unexpected version: {res.stdout!r}"
        print(f"PASS: rust binary ({bin_path.name}, {len(raw) // 1024} KB, {res.stdout.strip()})")
    else:
        print(f"PASS: rust binary ({bin_path.name}, {len(raw) // 1024} KB, aarch64 ELF verified; host={platform.machine()})")


def check_shell_syntax() -> None:
    scripts = sorted(
        p for p in MODULE_DIR.rglob("*")
        if p.is_file() and (p.suffix == ".sh" or p.name == "update-binary")
    )
    assert scripts, "No shell scripts found"
    for script in scripts:
        res = subprocess.run(["sh", "-n", str(script)], capture_output=True, text=True)
        if res.returncode != 0:
            raise AssertionError(f"sh -n failed for {script}: {res.stderr}")
    print(f"PASS: sh -n syntax ({len(scripts)} scripts)")


def check_js_syntax() -> None:
    js_files = sorted((MODULE_DIR / "webroot" / "js").glob("*.js"))
    assert len(js_files) == 4, f"Expected 4 JS files, found {len(js_files)}"
    for js in js_files:
        res = subprocess.run(
            ["node", "--input-type=module", "--check"],
            input=js.read_text(encoding="utf-8"),
            capture_output=True,
            text=True,
        )
        if res.returncode != 0:
            raise AssertionError(f"node --check failed for {js.name}: {res.stderr}")
    print(f"PASS: JS ES module syntax ({len(js_files)} files)")


def check_module_prop() -> str:
    lines = (MODULE_DIR / "module.prop").read_text(encoding="utf-8").splitlines()
    props = {}
    for line in lines:
        if line.strip() and not line.strip().startswith("#"):
            assert "=" in line, f"Invalid line in module.prop: {line}"
            k, v = line.split("=", 1)
            props[k.strip()] = v.strip()
    missing = REQUIRED_PROP_KEYS - set(props)
    assert not missing, f"Missing module.prop keys: {missing}"
    assert props["id"] == "caventus_oriole_ram"
    assert props["version"] == "v2.3.0"
    assert props["versionCode"] == "230"
    assert props.get("updateJson") == "https://raw.githubusercontent.com/aryarifki/caventus/main/update.json", f"Invalid updateJson: {props.get('updateJson')!r}"
    print(f"PASS: module.prop ({props['id']} {props['version']})")
    return props["version"]


def check_update_json(version: str) -> None:
    upd_path = ROOT / "update.json"
    chg_path = ROOT / "CHANGELOG.md"
    assert upd_path.is_file(), "Missing update.json"
    assert chg_path.is_file(), "Missing CHANGELOG.md"
    data = json.loads(upd_path.read_text(encoding="utf-8"))
    assert data.get("version") == version, f"update.json version mismatch: {data.get('version')!r}"
    assert data.get("versionCode") == 230, f"update.json versionCode mismatch: {data.get('versionCode')!r}"
    assert data.get("zipUrl") == f"https://github.com/aryarifki/caventus/releases/download/{version}/caventus-oriole-{version}.zip"
    assert data.get("changelog") == "https://raw.githubusercontent.com/aryarifki/caventus/main/CHANGELOG.md"
    print(f"PASS: update.json & CHANGELOG.md ({version}, versionCode={data.get('versionCode')})")


def check_system_prop() -> None:
    lines = (MODULE_DIR / "system.prop").read_text(encoding="utf-8").splitlines()
    props = {}
    for idx, raw in enumerate(lines, 1):
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        assert "=" in line, f"Invalid system.prop line {idx}: {raw}"
        k, v = line.split("=", 1)
        props[k.strip()] = v.strip()
    for k, expected in REQUIRED_SYSTEM_PROPS.items():
        actual = props.get(k)
        assert actual == expected, f"system.prop {k}: expected {expected!r}, got {actual!r}"
    sf_keys = [k for k in props if k.startswith("ro.surface_flinger.")]
    assert not sf_keys, f"Default system.prop must be boot-safe without SurfaceFlinger props: {sf_keys}"
    art_boot_keys = [k for k in ("dalvik.vm.dex2oat-filter", "dalvik.vm.image-dex2oat-filter") if k in props]
    assert not art_boot_keys, f"Default system.prop must not trigger odrefresh on boot: {art_boot_keys}"
    print(f"PASS: system.prop ({len(props)} properties, boot-safe & anti-odrefresh)")


def check_shell_unit_tests() -> None:
    ctl = MODULE_DIR / "bin" / "caventus-ctl.sh"
    guard = MODULE_DIR / "bin" / "caventus-guard.sh"
    with tempfile.TemporaryDirectory(dir="/var/tmp") as tmpdir:
        sb = Path(tmpdir)
        (sb / "mod").mkdir()
        test_script = f"""
set -eu
cleanup_rt() {{
  sh "{ctl}" diag-daemon-stop >/dev/null 2>&1 || true
  sh "{guard}" stop >/dev/null 2>&1 || true
}}
trap cleanup_rt EXIT INT TERM
export CAVENTUS_SOURCE_ONLY=1
. "{ctl}"

# 1. pick_zram_algo, extract_bracketed_token & token_in_list
[ "$(pick_zram_algo "lz77eh" "zstd lz4 lzo-rle lzo [lz77eh]")" = "lz77eh" ]
[ "$(pick_zram_algo "lz77eh" "zstd lz4 lzo-rle")" = "zstd" ]
[ "$(pick_zram_algo "zstd" "zstd lz4 lzo-rle lzo [lz77eh]")" = "zstd" ]
[ "$(pick_zram_algo "zstd" "lz4 lzo-rle [lzo]")" = "lz4" ]
if pick_zram_algo "zstd" "unknown_algo" >/dev/null 2>&1; then exit 1; fi
[ "$(extract_bracketed_token "coarse_demand [adaptive] always_on")" = "adaptive" ]
[ "$(extract_bracketed_token "[mq-deadline] kyber bfq none")" = "mq-deadline" ]
token_in_list "kyber" "[mq-deadline] kyber bfq none"
token_in_list "mq-deadline" "[mq-deadline] kyber bfq none"
if token_in_list "noop" "[mq-deadline] kyber bfq none" >/dev/null 2>&1; then exit 1; fi

# 2. 64-bit awk byte math & can_safely_swapoff
[ "$(mb_to_bytes 4096)" = "4294967296" ]
[ "$(mb_to_bytes 5120)" = "5368709120" ]
[ "$(mb_to_bytes 6144)" = "6442450944" ]
[ "$(mb_to_bytes 8192)" = "8589934592" ]
[ "$(bytes_to_mb 5368709120)" = "5120" ]
[ "$(bytes_to_mb 6442450944)" = "6144" ]
is_pos_num 6442450944
if is_pos_num 0 >/dev/null 2>&1; then exit 1; fi
can_safely_swapoff 307200 3072000 80
if can_safely_swapoff 2764800 1254016 80; then exit 1; fi

# 3. validate_config_kv whitelist & injection guard (including v1.2.0 GS101 keys)
validate_config_kv ZRAM_SIZE_MB 4096
validate_config_kv ZRAM_ALGO zstd
validate_config_kv MMD_ZRAM_SYNC 1
validate_config_kv ZRAM_RUNTIME_RESIZE 0
validate_config_kv THP_MODE madvise
validate_config_kv SCHED_PROFILE ptune
validate_config_kv CPU_RATE_PROFILE responsive
validate_config_kv IO_SCHEDULER kyber
validate_config_kv IO_READ_AHEAD_KB 0
validate_config_kv IO_NR_REQUESTS 512
validate_config_kv GPU_POWER_POLICY adaptive
validate_config_kv GPU_DVFS_PERIOD_MS 20
validate_config_kv SF_TUNING_MODE ptune
validate_config_kv WATCHDOG_ENABLED 1
validate_config_kv THERMAL_PROFILE cool
validate_config_kv DEEPDOZE_MODE gentle
validate_config_kv DEEPDOZE_GRACE_SEC 45
validate_config_kv DEEPDOZE_SKIP_CHARGING 1
validate_config_kv DISABLE_TRACING 1
validate_config_kv ZRAM_AUTO_COMPACT 1
validate_config_kv CHARGING_THERMAL_GUARD 1
validate_config_kv ART_DEX2OAT_FILTER speed-profile
validate_config_kv ART_BOOT_PROPS 1
validate_config_kv AUTO_BOOT_DIAG 1
validate_config_kv ACTION_MODE both
validate_config_kv ACTION_MODE diag
if validate_config_kv ZRAM_SIZE_MB "4096; id" >/dev/null 2>&1; then exit 1; fi
if validate_config_kv ZRAM_SIZE_MB 99999 >/dev/null 2>&1; then exit 1; fi
if validate_config_kv ZRAM_ALGO badalgo >/dev/null 2>&1; then exit 1; fi
if validate_config_kv ZRAM_RUNTIME_RESIZE 2 >/dev/null 2>&1; then exit 1; fi
if validate_config_kv ART_BOOT_PROPS 2 >/dev/null 2>&1; then exit 1; fi
if validate_config_kv AUTO_BOOT_DIAG 2 >/dev/null 2>&1; then exit 1; fi
if validate_config_kv SCHED_PROFILE invalid >/dev/null 2>&1; then exit 1; fi

# Render Mode keys (schema v8)
validate_config_kv RENDER_ENABLED 1
validate_config_kv RENDER_AUTO 0
validate_config_kv RENDER_DETECT_INTERVAL_SEC 15
validate_config_kv RENDER_DETECT_HITS 2
validate_config_kv RENDER_IDLE_SEC 90
validate_config_kv RENDER_MAX_MIN 120
validate_config_kv RENDER_CPU_THRESHOLD 150
validate_config_kv RENDER_UCLAMP_MIN 384
validate_config_kv RENDER_P6_MHZ 2802
validate_config_kv RENDER_P4_MHZ 2253
validate_config_kv RENDER_P0_MHZ 1803
validate_config_kv RENDER_STEP_PCT 12
validate_config_kv RENDER_GPU_FLOOR 510000
validate_config_kv RENDER_GPU_MAX 762000
validate_config_kv RENDER_WORKERS 4
validate_config_kv RENDER_OOM_ADJ -600
validate_config_kv RENDER_OOM_ADJ 0
validate_config_kv RENDER_MEMLOW_MB 1024
validate_config_kv RENDER_DIAG_INTERVAL_SEC 60
validate_config_kv RENDER_HARD_BATT_C 43
validate_config_kv RENDER_HARD_VSKIN_C 44
validate_config_kv RENDER_HARD_BIG_C 85
validate_config_kv RENDER_CGROUP_MATCH droidspaces
validate_config_kv RENDER_BIN_EXTRA cpp-3d-styles,render_bench
validate_config_kv RENDER_AFFINITY 4-7
validate_config_kv RENDER_AFFINITY ""
validate_config_kv RENDER_AFFINITY_CRITICAL 6,7
validate_config_kv RENDER_AFFINITY_CRITICAL ""
validate_config_kv THERMAL_FREQ_ENFORCE legacy
validate_config_kv THERMAL_FREQ_ENFORCE scaling_max
if validate_config_kv RENDER_ENABLED 2 >/dev/null 2>&1; then exit 1; fi
if validate_config_kv RENDER_P6_MHZ 9000 >/dev/null 2>&1; then exit 1; fi
if validate_config_kv RENDER_OOM_ADJ -2000 >/dev/null 2>&1; then exit 1; fi
if validate_config_kv RENDER_CGROUP_MATCH 'a;b' >/dev/null 2>&1; then exit 1; fi
if validate_config_kv RENDER_AFFINITY '4-7; rm' >/dev/null 2>&1; then exit 1; fi
if validate_config_kv RENDER_BIN_EXTRA 'x;y' >/dev/null 2>&1; then exit 1; fi
if validate_config_kv THERMAL_FREQ_ENFORCE bogus >/dev/null 2>&1; then exit 1; fi
if validate_config_kv IO_READ_AHEAD_KB 2048 >/dev/null 2>&1; then exit 1; fi
if validate_config_kv IO_NR_REQUESTS 16 >/dev/null 2>&1; then exit 1; fi
if validate_config_kv GPU_DVFS_PERIOD_MS 5 >/dev/null 2>&1; then exit 1; fi
if validate_config_kv SF_TUNING_MODE "ptune; rm" >/dev/null 2>&1; then exit 1; fi
if validate_config_kv THERMAL_PROFILE invalid >/dev/null 2>&1; then exit 1; fi
if validate_config_kv DEEPDOZE_MODE invalid >/dev/null 2>&1; then exit 1; fi
if validate_config_kv DEEPDOZE_GRACE_SEC 5 >/dev/null 2>&1; then exit 1; fi
if validate_config_kv UNKNOWN_KEY 1 >/dev/null 2>&1; then exit 1; fi

# 4. Sandbox init-defaults + save-config + sync_system_prop (ptune, off, mmd_sync, art_boot_props)
export CAVENTUS_SOURCE_ONLY=0
export CAVENTUS_MODDIR="{sb}/mod"
export CAVENTUS_CONFIG_ENV="{sb}/config.env"
export CAVENTUS_LOG_FILE="{sb}/caventus.log"
export CAVENTUS_LOCK_FILE="{sb}/recompile.lock"
export CAVENTUS_WATCHDOG_PID_FILE="{sb}/watchdog.pid"
export CAVENTUS_DIAG_DIR="{sb}/diag"
export CAVENTUS_RT_DIR="{sb}/realtime"
export CAVENTUS_RT_PID_FILE="{sb}/diag-daemon.pid"
export CAVENTUS_GUARD_PID_FILE="{sb}/guard.pid"
export CAVENTUS_GUARD_STATUS_FILE="{sb}/guard.status"
export CAVENTUS_WHITELIST_FILE="{sb}/doze-whitelist.txt"
export CAVENTUS_DOZE_STATE_DIR="{sb}/doze-state"
export CAVENTUS_GUARD_DRY_RUN=1
export CAVENTUS_GUARD_POLL_SEC=1
export CAVENTUS_RT_TEST_FAST=1
export CAVENTUS_RT_NO_DRIFT_HEAL=1
export CAVENTUS_EXPORT_DIR="{sb}/export"
export CAVENTUS_PROJECT_EXPORT_DIR="{sb}/proj_export"
export CAVENTUS_NO_WATCHDOG=1
export CAVENTUS_NO_DAEMON=1
export CAVENTUS_GHOSTGMS_LOG="{sb}/ghostgms.log"
export CAVENTUS_GHOSTGMS_STATE="{sb}/ghostgms.state"
export CAVENTUS_GHOSTGMS_DISABLED_LIST="{sb}/ghostgms.disabled"
export CAVENTUS_GHOSTGMS_DRY_RUN=1
mkdir -p "{sb}/proj_export"

sh "{ctl}" init-defaults >/dev/null
grep -q '^CONFIG_SCHEMA_VERSION=8$' "{sb}/config.env"
grep -q '^DIAG_DAEMON_ENABLED=1$' "{sb}/config.env"
grep -q '^DIAG_DAEMON_INTERVAL_SEC=10$' "{sb}/config.env"
grep -q '^DIAG_DAEMON_MAX_MB=15$' "{sb}/config.env"
grep -q '^ZRAM_ALGO=lz77eh$' "{sb}/config.env"
grep -q '^ZRAM_RUNTIME_RESIZE=0$' "{sb}/config.env"
grep -q '^ART_BOOT_PROPS=0$' "{sb}/config.env"
grep -q '^AUTO_BOOT_DIAG=1$' "{sb}/config.env"
grep -q '^SCHED_PROFILE=stock$' "{sb}/config.env"
grep -q '^CPU_RATE_PROFILE=stock$' "{sb}/config.env"
grep -q '^SF_TUNING_MODE=off$' "{sb}/config.env"
grep -q '^VM_SWAPPINESS=60$' "{sb}/config.env"
grep -q '^VM_WATERMARK_SCALE_FACTOR=50$' "{sb}/config.env"
grep -q '^THERMAL_PROFILE=balanced$' "{sb}/config.env"
grep -q '^DEEPDOZE_MODE=balanced$' "{sb}/config.env"
grep -q '^DEEPDOZE_GRACE_SEC=45$' "{sb}/config.env"
grep -q '^DEEPDOZE_SKIP_CHARGING=1$' "{sb}/config.env"
grep -q '^DISABLE_TRACING=1$' "{sb}/config.env"
grep -q '^IO_NR_REQUESTS=128$' "{sb}/config.env"
grep -q '^mmd.zram.comp_algorithm=lz77eh$' "{sb}/mod/system.prop"
grep -q '^mmd.zram.size=6442450944$' "{sb}/mod/system.prop"
grep -q '^mmd.zram.writeback.huge_idle.enabled=true$' "{sb}/mod/system.prop"
grep -q '^persist.traced.enable=0$' "{sb}/mod/system.prop"
grep -q '^ro.lmk.psi_complete_stall_ms=500$' "{sb}/mod/system.prop"
grep -q '^ro.lmk.thrashing_limit=35$' "{sb}/mod/system.prop"
grep -q '^ro.lmk.swap_free_low_percentage=20$' "{sb}/mod/system.prop"
grep -q '^ro.lmk.swap_util_max=90$' "{sb}/mod/system.prop"
grep -q '^ZRAM_SIZE_MB=6144$' "{sb}/config.env"
if grep -q '^ro\\.surface_flinger\\.' "{sb}/mod/system.prop"; then exit 1; fi
if grep -q '^dalvik\\.vm\\.dex2oat-filter=' "{sb}/mod/system.prop"; then exit 1; fi
if grep -q '^dalvik\\.vm\\.image-dex2oat-filter=' "{sb}/mod/system.prop"; then exit 1; fi

# 4b. Schema migration tests (v1->v7, v4->v7, v5->v7 thrash auto-heal & v6->v7 custom preservation)
cat <<'EOF' > "{sb}/config.env"
ZRAM_SIZE_MB=4096
ZRAM_ALGO=lz77eh
VM_SWAPPINESS=70
VM_WATERMARK_SCALE_FACTOR=55
LMKD_PSI_COMPLETE_MS=700
LMKD_THRASHING_LIMIT=80
LMKD_SWAP_FREE_LOW_PCT=10
LMKD_SWAP_UTIL_MAX=95
EOF
sh "{ctl}" migrate-config >/dev/null
grep -q '^CONFIG_SCHEMA_VERSION=8$' "{sb}/config.env"
grep -q '^DIAG_DAEMON_ENABLED=1$' "{sb}/config.env"
grep -q '^DIAG_DAEMON_INTERVAL_SEC=10$' "{sb}/config.env"
grep -q '^DIAG_DAEMON_MAX_MB=15$' "{sb}/config.env"
grep -q '^ZRAM_SIZE_MB=6144$' "{sb}/config.env"
grep -q '^VM_SWAPPINESS=60$' "{sb}/config.env"
grep -q '^VM_WATERMARK_SCALE_FACTOR=50$' "{sb}/config.env"
grep -q '^THERMAL_PROFILE=balanced$' "{sb}/config.env"
grep -q '^DEEPDOZE_MODE=balanced$' "{sb}/config.env"
grep -q '^LMKD_PSI_COMPLETE_MS=500$' "{sb}/config.env"
grep -q '^LMKD_THRASHING_LIMIT=35$' "{sb}/config.env"
grep -q '^LMKD_SWAP_FREE_LOW_PCT=20$' "{sb}/config.env"
grep -q '^LMKD_SWAP_UTIL_MAX=90$' "{sb}/config.env"
grep -q '^mmd.zram.size=6442450944$' "{sb}/mod/system.prop"
grep -q '^mmd.zram.writeback.huge_idle.enabled=true$' "{sb}/mod/system.prop"

cat <<'EOF' > "{sb}/config.env"
CONFIG_SCHEMA_VERSION=4
ZRAM_SIZE_MB=6144
ZRAM_ALGO=lz77eh
VM_SWAPPINESS=60
VM_WATERMARK_SCALE_FACTOR=85
EOF
sh "{ctl}" migrate-config >/dev/null
grep -q '^CONFIG_SCHEMA_VERSION=8$' "{sb}/config.env"
grep -q '^VM_WATERMARK_SCALE_FACTOR=50$' "{sb}/config.env"
grep -q '^DEEPDOZE_MODE=balanced$' "{sb}/config.env"

cat <<'EOF' > "{sb}/config.env"
CONFIG_SCHEMA_VERSION=3
ZRAM_SIZE_MB=3072
ZRAM_ALGO=lz77eh
VM_SWAPPINESS=75
VM_WATERMARK_SCALE_FACTOR=95
LMKD_THRASHING_LIMIT=45
EOF
sh "{ctl}" migrate-config >/dev/null
grep -q '^CONFIG_SCHEMA_VERSION=8$' "{sb}/config.env"
grep -q '^DIAG_DAEMON_ENABLED=1$' "{sb}/config.env"
grep -q '^ZRAM_SIZE_MB=3072$' "{sb}/config.env"
grep -q '^VM_SWAPPINESS=75$' "{sb}/config.env"
grep -q '^VM_WATERMARK_SCALE_FACTOR=95$' "{sb}/config.env"
grep -q '^LMKD_THRASHING_LIMIT=45$' "{sb}/config.env"
grep -q '^mmd.zram.size=3221225472$' "{sb}/mod/system.prop"

# v5->v7 thrash auto-heal test
cat <<'EOF' > "{sb}/config.env"
CONFIG_SCHEMA_VERSION=5
ZRAM_SIZE_MB=6144
ZRAM_ALGO=lz77eh
VM_SWAPPINESS=125
VM_VFS_CACHE_PRESSURE=160
IO_READ_AHEAD_KB=384
LMKD_SWAP_FREE_LOW_PCT=30
DEEPDOZE_MODE=gentle
EOF
sh "{ctl}" migrate-config >/dev/null
grep -q '^CONFIG_SCHEMA_VERSION=8$' "{sb}/config.env"
grep -q '^VM_SWAPPINESS=60$' "{sb}/config.env"
grep -q '^VM_VFS_CACHE_PRESSURE=100$' "{sb}/config.env"
grep -q '^IO_READ_AHEAD_KB=256$' "{sb}/config.env"
grep -q '^LMKD_SWAP_FREE_LOW_PCT=20$' "{sb}/config.env"
grep -q '^DEEPDOZE_MODE=balanced$' "{sb}/config.env"

# v6->v7 old defaults migrate to 35/20, custom values preserved
cat <<'EOF' > "{sb}/config.env"
CONFIG_SCHEMA_VERSION=6
ZRAM_SIZE_MB=6144
ZRAM_ALGO=lz77eh
LMKD_THRASHING_LIMIT=50
LMKD_SWAP_FREE_LOW_PCT=15
EOF
sh "{ctl}" migrate-config >/dev/null
grep -q '^CONFIG_SCHEMA_VERSION=8$' "{sb}/config.env"
grep -q '^LMKD_THRASHING_LIMIT=35$' "{sb}/config.env"
grep -q '^LMKD_SWAP_FREE_LOW_PCT=20$' "{sb}/config.env"

cat <<'EOF' > "{sb}/config.env"
CONFIG_SCHEMA_VERSION=6
ZRAM_SIZE_MB=6144
ZRAM_ALGO=lz77eh
VM_SWAPPINESS=75
VM_VFS_CACHE_PRESSURE=95
IO_READ_AHEAD_KB=128
LMKD_THRASHING_LIMIT=42
LMKD_SWAP_FREE_LOW_PCT=18
DEEPDOZE_MODE=aggressive
EOF
sh "{ctl}" migrate-config >/dev/null
grep -q '^CONFIG_SCHEMA_VERSION=8$' "{sb}/config.env"
grep -q '^VM_SWAPPINESS=75$' "{sb}/config.env"
grep -q '^VM_VFS_CACHE_PRESSURE=95$' "{sb}/config.env"
grep -q '^IO_READ_AHEAD_KB=128$' "{sb}/config.env"
grep -q '^LMKD_THRASHING_LIMIT=42$' "{sb}/config.env"
grep -q '^LMKD_SWAP_FREE_LOW_PCT=18$' "{sb}/config.env"
grep -q '^DEEPDOZE_MODE=aggressive$' "{sb}/config.env"

sh "{ctl}" init-defaults >/dev/null

sh "{ctl}" save-config ZRAM_SIZE_MB=5120 ART_DEX2OAT_FILTER=speed ART_BOOT_PROPS=1 LMKD_PSI_PARTIAL_MS=40 SCHED_PROFILE=ptune SF_TUNING_MODE=ptune IO_READ_AHEAD_KB=0 >/dev/null
grep -q '^CONFIG_SCHEMA_VERSION=8$' "{sb}/config.env"
grep -q '^ZRAM_SIZE_MB=5120$' "{sb}/config.env"
grep -q '^SCHED_PROFILE=ptune$' "{sb}/config.env"
grep -q '^dalvik.vm.dex2oat-filter=speed$' "{sb}/mod/system.prop"
grep -q '^dalvik.vm.image-dex2oat-filter=speed$' "{sb}/mod/system.prop"
grep -q '^ro.lmk.psi_partial_stall_ms=40$' "{sb}/mod/system.prop"
grep -q '^mmd.zram.size=5368709120$' "{sb}/mod/system.prop"
grep -q '^ro.surface_flinger.max_frame_buffer_acquired_buffers=6$' "{sb}/mod/system.prop"
grep -q '^ro.surface_flinger.game_default_frame_rate_override=90$' "{sb}/mod/system.prop"

sh "{ctl}" save-config SF_TUNING_MODE=off MMD_ZRAM_SYNC=0 ART_BOOT_PROPS=0 DISABLE_TRACING=0 >/dev/null
if grep -q '^ro\\.surface_flinger\\.' "{sb}/mod/system.prop"; then exit 1; fi
if grep -q '^mmd\\.zram\\.' "{sb}/mod/system.prop"; then exit 1; fi
if grep -q '^dalvik\\.vm\\.dex2oat-filter=' "{sb}/mod/system.prop"; then exit 1; fi
if grep -q '^persist\\.traced\\.enable=' "{sb}/mod/system.prop"; then exit 1; fi

sh "{ctl}" save-config SF_TUNING_MODE=ram_safe MMD_ZRAM_SYNC=1 DISABLE_TRACING=1 >/dev/null
grep -q '^ro.surface_flinger.clear_slots_with_set_layer_buffer=true$' "{sb}/mod/system.prop"
grep -q '^mmd.zram.enabled=true$' "{sb}/mod/system.prop"
grep -q '^persist.traced.enable=0$' "{sb}/mod/system.prop"

# 5. status-json emits valid JSON with all v1.4.0 sections
sh "{ctl}" status-json > "{sb}/status.json"

# 6. Sandbox diagnostic capture, boot-snapshot, list, read, path-traversal guard
sh "{ctl}" diag-boot-snapshot pre
sh "{ctl}" diag-boot-snapshot post
grep -q 'BOOT SNAPSHOT (pre)' "{sb}/diag/last-boot.log"
grep -q 'BOOT SNAPSHOT (post)' "{sb}/diag/last-boot.log"
sh "{ctl}" diag-capture --duration=0 --export=1 --tag=ci > "{sb}/diag_out.txt"
grep -q '^SAVED_INTERNAL=' "{sb}/diag_out.txt"
grep -q '^SAVED_EXPORT=' "{sb}/diag_out.txt"
grep -q '^VERDICT=' "{sb}/diag_out.txt"
test -s "{sb}/export/latest-caventus-diag.log"
test -s "{sb}/proj_export/latest-caventus-diag.log"
for sec in 01 02 03 04 05 06 07 08 09 10 11 12 13; do
  grep -q "SECTION ${{sec}}:" "{sb}/export/latest-caventus-diag.log"
done
for metric in ODREFRESH_HITS LMKD_KILL_HITS SLOW_DISPLAYED_HITS AVC_DENIED_HITS; do
  grep -qE "^${{metric}}=[0-9]+$" "{sb}/export/latest-caventus-diag.log"
done
grep -qE '^\\[dmesg_bin=.* rc=[0-9]+ raw_lines=[0-9]+\\]$' "{sb}/export/latest-caventus-diag.log"
grep -q '^suspend_stats:' "{sb}/export/latest-caventus-diag.log"
grep -q '^\\[top wakeup sources\\]$' "{sb}/export/latest-caventus-diag.log"
if command -v logcat >/dev/null 2>&1 || [ -x /system/bin/logcat ]; then
  grep -qE '^\\[logcat_bin=.* rc=[0-9]+ raw_lines=[0-9]+\\]$' "{sb}/export/latest-caventus-diag.log"
fi
sh "{ctl}" diag-list | grep -q 'caventus-diag-.*-ci\\.log'
sh "{ctl}" diag-read --tail=20 | grep -q 'AUTOMATED DIAGNOSTIC SUMMARY'
if sh "{ctl}" diag-read ../config.env >/dev/null 2>&1; then exit 1; fi
if sh "{ctl}" diag-read /etc/passwd >/dev/null 2>&1; then exit 1; fi

# 7. Sandbox GS101 Guard Daemon hysteresis & lifecycle tests
[ "$(sh "{guard}" eval-zone balanced Z0 37.4 55 34)" = "Z0" ]
[ "$(sh "{guard}" eval-zone balanced Z0 37.6 55 34)" = "Z1" ]
[ "$(sh "{guard}" eval-zone balanced Z1 36.5 55 34)" = "Z1" ]
[ "$(sh "{guard}" eval-zone balanced Z1 35.9 55 34)" = "Z0" ]
[ "$(sh "{guard}" eval-zone balanced Z1 40.1 55 34)" = "Z2" ]
[ "$(sh "{guard}" eval-zone balanced Z2 43.2 55 34)" = "Z3" ]
[ "$(sh "{guard}" eval-zone balanced Z3 40.9 55 34)" = "Z2" ]
[ "$(sh "{guard}" eval-zone off Z0 44.0 90 45)" = "OFF" ]
# 7a2. Regression check: BIG die hysteresis (-8C Z3 / -6C Z2) prevents Z3<->Z0 flapping
[ "$(sh "{guard}" eval-zone balanced Z3 30.0 81.0 30.0)" = "Z3" ]
[ "$(sh "{guard}" eval-zone balanced Z3 30.0 76.0 30.0)" = "Z2" ]
[ "$(sh "{guard}" eval-zone balanced Z2 30.0 73.0 30.0)" = "Z2" ]
[ "$(sh "{guard}" eval-zone balanced Z2 30.0 71.0 30.0)" = "Z1" ]

sh "{ctl}" doze-whitelist-list | grep -q '^com\\.whatsapp$'
sh "{ctl}" doze-whitelist-add com.example.test | grep -q '^ADDED com\\.example\\.test$'
sh "{ctl}" doze-whitelist-list | grep -q '^com\\.example\\.test$'
sh "{ctl}" doze-whitelist-remove com.example.test | grep -q '^REMOVED com\\.example\\.test$'
if sh "{ctl}" doze-whitelist-list | grep -q '^com\\.example\\.test$'; then exit 1; fi

CAVENTUS_GUARD_MOCK_SCREEN=on CAVENTUS_GUARD_MOCK_VSKIN=38.2 CAVENTUS_GUARD_MOCK_BIG=55.0 CAVENTUS_GUARD_MOCK_BATT=34.0 sh "{ctl}" guard-start | grep -qE '^(STARTED|ALREADY_RUNNING) pid=[0-9]+$'
_gw=0
while ! sh "{ctl}" guard-status | grep -qE '^running\\|[0-9]+\\|balanced\\|balanced\\|on\\|Z1\\|' && [ "$_gw" -lt 10 ]; do
  sleep 0.5
  _gw=$((_gw + 1))
done
sh "{ctl}" guard-status | grep -qE '^running\\|[0-9]+\\|balanced\\|balanced\\|on\\|Z1\\|'
sh "{ctl}" guard-stop | grep -q '^STOPPED$'
[ ! -f "{sb}/guard.pid" ]

# 7b. Regression check: read_first_line on procfs /proc/sys/vm/swappiness must not drop characters or return empty
if [ -r /proc/sys/vm/swappiness ]; then
  _rfl_val=$(CAVENTUS_SOURCE_ONLY=1 sh -c '. "{guard}" && read_first_line /proc/sys/vm/swappiness')
  [ -n "$_rfl_val" ]
  [ "$_rfl_val" = "$(cat /proc/sys/vm/swappiness)" ]
fi

# 7c. Regression check: is_charging USB 80% bypass mock & read_top_wakeup_source duration-first scoring
CAVENTUS_SOURCE_ONLY=1 CAVENTUS_GUARD_MOCK_USB_ONLINE=1 sh -c '. "{guard}" && is_charging'
cat <<'EOF' > "{sb}/mock_wakeup_sources"
name		active_count	event_count	wakeup_count	expire_count	active_since	total_time	max_time	last_change	prevent_suspend_time
epollm33:system_server		0	2688701	6182	0	0	9000	3	0	0
fts_tp		0	836516	1891	0	0	19182000	84957	0	0
s5100_wake_lock		0	3166	407	0	0	12792000	1027658	0	0
EOF
_top_wk_test=$(CAVENTUS_SOURCE_ONLY=1 CAVENTUS_WAKEUP_SOURCES_FILE="{sb}/mock_wakeup_sources" CAVENTUS_DOZE_STATE_DIR="{sb}/doze-state" sh -c '. "{guard}" && read_top_wakeup_source')
[ "$_top_wk_test" = "s5100_wake_lock(213m/wk407)" ]

# 7c2. Regression check: delta read_top_wakeup_source ignores unchanged s5100_wake_lock and picks alarmtimer delta
CAVENTUS_SOURCE_ONLY=1 CAVENTUS_WAKEUP_SOURCES_FILE="{sb}/mock_wakeup_sources" CAVENTUS_DOZE_STATE_DIR="{sb}/doze-state" sh -c '. "{guard}" && snapshot_wakeup_sources "{sb}/ws_base.tsv"'
cat <<'EOF' > "{sb}/mock_wakeup_sources_after"
name		active_count	event_count	wakeup_count	expire_count	active_since	total_time	max_time	last_change	prevent_suspend_time
s5100_wake_lock		0	3166	407	0	0	12792000	1027658	0	0
alarmtimer		0	20	12	0	0	24000	2000	0	0
EOF
_delta_wk_test=$(CAVENTUS_SOURCE_ONLY=1 CAVENTUS_WAKEUP_SOURCES_FILE="{sb}/mock_wakeup_sources_after" CAVENTUS_DOZE_STATE_DIR="{sb}/doze-state" sh -c '. "{guard}" && read_top_wakeup_source "{sb}/ws_base.tsv"')
[ "$_delta_wk_test" = "alarmtimer(24s/wk12)" ]

# 7c3. Regression check: calc_cycle_ma_from_uah coulomb math (415000 uAh / 8300s = 180 mA)
_cma_test=$(CAVENTUS_SOURCE_ONLY=1 sh -c '. "{guard}" && calc_cycle_ma_from_uah 415000 8300')
[ "$_cma_test" = "180" ]

# 7d. Regression check: big_c spike debounce keeps cool vskin=36.0 in Z0 on initial big=88.0 spike
CAVENTUS_GUARD_MOCK_SCREEN=on CAVENTUS_GUARD_MOCK_VSKIN=36.0 CAVENTUS_GUARD_MOCK_BIG=88.0 CAVENTUS_GUARD_MOCK_BATT=34.0 CAVENTUS_GUARD_BIG_DEBOUNCE=5 sh "{ctl}" guard-start | grep -qE '^(STARTED|ALREADY_RUNNING) pid=[0-9]+$'
_gdw=0
while ! sh "{ctl}" guard-status | grep -qE '^running\\|[0-9]+\\|balanced\\|balanced\\|on\\|Z0\\|' && [ "$_gdw" -lt 10 ]; do
  sleep 0.5
  _gdw=$((_gdw + 1))
done
sh "{ctl}" guard-status | grep -qE '^running\\|[0-9]+\\|balanced\\|balanced\\|on\\|Z0\\|'
sh "{ctl}" guard-stop | grep -q '^STOPPED$'
[ ! -f "{sb}/guard.pid" ]

# 7e. Regression check: emergency BIG>=90C bypasses debounce and never downgrades
CAVENTUS_GUARD_MOCK_SCREEN=on CAVENTUS_GUARD_MOCK_VSKIN=27.0 CAVENTUS_GUARD_MOCK_BIG=94.0 CAVENTUS_GUARD_MOCK_BATT=22.0 CAVENTUS_GUARD_BIG_DEBOUNCE=5 sh "{ctl}" guard-start | grep -qE '^(STARTED|ALREADY_RUNNING) pid=[0-9]+$'
_gew=0
while ! sh "{ctl}" guard-status | grep -qE '^running\\|[0-9]+\\|balanced\\|balanced\\|on\\|Z3\\|' && [ "$_gew" -lt 10 ]; do
  sleep 0.5
  _gew=$((_gew + 1))
done
sh "{ctl}" guard-status | grep -qE '^running\\|[0-9]+\\|balanced\\|balanced\\|on\\|Z3\\|'
sh "{ctl}" guard-stop | grep -q '^STOPPED$'
[ ! -f "{sb}/guard.pid" ]

# 7f. Regression check: pure-shell compute_vskin_c returns 0.0 when no sensor paths exist
_vsk_zero=$(CAVENTUS_SOURCE_ONLY=1 sh -c '. "{guard}" && TZ_QI=/nonexistent TZ_GNSS=/nonexistent TZ_QUIET=/nonexistent TZ_BATT=/nonexistent TZ_USB2=/nonexistent TZ_DISP=/nonexistent compute_vskin_c')
[ "$_vsk_zero" = "0.0" ]

# 7g. Regression check: GhostGMS Legacy (overlay-free) + dedicated log capture
if sh "{ctl}" ghostgms-apply --invalid 2>/dev/null; then exit 1; fi
sh "{ctl}" ghostgms-apply safe | grep -q '^APPLIED mode=safe '
test -s "{sb}/ghostgms.log"
test -s "{sb}/ghostgms.state"
test -s "{sb}/ghostgms.disabled"
grep -q '^\\[ghostgms\\] APPLIED mode=safe' "{sb}/realtime/events.log" || grep -q '\\[ghostgms\\] APPLIED mode=safe' "{sb}/realtime/events.log"
_gg_stat=$(sh "{ctl}" ghostgms-status)
echo "$_gg_stat" | grep -qE '^safe\\|[0-9]+\\|0\\|[0-9]+\\|'
sh "{ctl}" ghostgms-logs | grep -q 'APPLIED mode=safe'
if sh "{ctl}" ghostgms-apply aggressive >/dev/null 2>&1 && grep -q 'GmsIntentOperationService' "{sb}/ghostgms.disabled"; then exit 1; fi
sh "{ctl}" ghostgms-apply safe >/dev/null
sh "{ctl}" status-json > "{sb}/status_gg.json"
sh "{ctl}" diag-capture --duration=0 --export=0 --tag=gg > "{sb}/diag_gg.txt"
_gg_diag_file=$(grep '^SAVED_INTERNAL=' "{sb}/diag_gg.txt" | cut -d= -f2-)
grep -q '^\\[ghostgms.state\\]$' "$_gg_diag_file"
grep -q '^\\[ghostgms.log (last 60 lines)\\]$' "$_gg_diag_file"
grep -q 'APPLIED mode=safe' "$_gg_diag_file"

# 8. Sandbox Realtime Logger Daemon lifecycle, stale-PID guard, 42-col migration, dmesg reboot reset & multi-hour export tests
mkdir -p "{sb}/realtime"
printf 'ts\\told_col\\n' > "{sb}/realtime/metrics.tsv"
printf '999999.000000\n' > "{sb}/realtime/.last_dmesg_ts"
sleep 15 >/dev/null 2>&1 &
_fake_pid=$!
sh "{ctl}" guard-stop >/dev/null 2>&1 || true
echo "$_fake_pid" > "{sb}/guard.pid"
sh "{ctl}" guard-start | grep -q '^STARTED pid=[0-9]'
echo "$_fake_pid" > "{sb}/diag-daemon.pid"
sh "{ctl}" diag-daemon-start | grep -q '^STARTED pid=[0-9]'
kill "$_fake_pid" >/dev/null 2>&1 || true
_dw=0
while [ "$(awk '!/^(ts|#|$)/ {{c++}} END{{print c+0}}' "{sb}/realtime/metrics.tsv" 2>/dev/null)" -lt 1 ] && [ "$_dw" -lt 10 ]; do
  sleep 0.5
  _dw=$((_dw + 1))
done
test -f "{sb}/realtime/metrics.tsv.v1.prev"
awk -v d="$(cat "{sb}/realtime/.last_dmesg_ts" 2>/dev/null || echo 999999)" 'BEGIN {{ exit !(d + 0 < 999999) }}'
sh "{ctl}" diag-daemon-status | grep -q '^running|'
test -s "{sb}/realtime/session.meta"
test -s "{sb}/realtime/metrics.tsv"
head -n 1 "{sb}/realtime/metrics.tsv" | grep -q 'vskin_c.*batt_ma.*guard_caps.*render.*r_procs.*flags'
[ "$(head -n 1 "{sb}/realtime/metrics.tsv" | awk -F '\\t' '{{print NF}}')" -eq 44 ]
[ "$(wc -l < "{sb}/realtime/metrics.tsv" | tr -d ' ')" -ge 2 ]
grep -vE '^(ts|#|$)' "{sb}/realtime/metrics.tsv" | head -n 1 | awk -F '\\t' '{{if (NF != 44) exit 1}}'
sh "{ctl}" diag-daemon-export > "{sb}/rt_export_out.txt"
grep -q '^SAVED_INTERNAL=' "{sb}/rt_export_out.txt"
grep -q '^SAVED_EXPORT=' "{sb}/rt_export_out.txt"
grep -q '^SUMMARY=SAMPLES=' "{sb}/rt_export_out.txt"
test -s "{sb}/export/latest-caventus-realtime.log"
for sec in 01 02 03 04 05 06; do
  grep -q "SECTION ${{sec}}:" "{sb}/export/latest-caventus-realtime.log"
done
for key in VSKIN_C= THERMAL_ZONES: SCREEN_DOZE: BATTERY_MA: suspend_stats:; do
  grep -q "$key" "{sb}/export/latest-caventus-realtime.log"
done
grep -q '^\\[top wakeup sources\\]$' "{sb}/export/latest-caventus-realtime.log"
grep -q '^\\[ghostgms.state\\]$' "{sb}/export/latest-caventus-realtime.log"
grep -q '^\\[ghostgms.log (last 100 lines)\\]$' "{sb}/export/latest-caventus-realtime.log"
sh "{ctl}" ghostgms-restore | grep -q '^RESTORED '
sh "{ctl}" ghostgms-status | grep -q '^off|0|'
sh "{ctl}" diag-list | grep -q 'caventus-realtime-.*\\.log'
sh "{ctl}" diag-read --tail=20 | grep -q 'REALTIME TIME-SERIES TELEMETRY'
sh "{ctl}" diag-daemon-stop | grep -q '^STOPPED$'
sh "{ctl}" diag-daemon-status | grep -q '^stopped|'
[ ! -f "{sb}/diag-daemon.pid" ]

# 8b. Regression check: avc: granted is excluded while avc: denied is retained
_avc_res=$(printf '[14710.36] type=1400 audit(1:1): avc:  granted  {{ execute }} for comm="App"\n[14711.00] type=1400 audit(1:2): avc:  denied  {{ read }} for comm="Bad"\n' | grep -iE 'avc:[[:space:]]+denied|denied' | grep -ivE 'avc:[[:space:]]+granted' || true)
echo "$_avc_res" | grep -q 'avc:  denied'
if echo "$_avc_res" | grep -q 'avc:  granted'; then exit 1; fi
"""
        test_env = os.environ.copy()
        if platform.machine() not in ("aarch64", "arm64"):
            test_env["CAVENTUS_NO_RUST"] = "1"
        res = subprocess.run(["sh", "-c", test_script], capture_output=True, text=True, env=test_env)
        if res.returncode != 0:
            raise AssertionError(f"Shell unit tests failed:\nSTDOUT:{res.stdout}\nSTDERR:{res.stderr}")

        status_data = json.loads((sb / "status.json").read_text(encoding="utf-8"))
        for key in ("version", "device", "ram", "zram", "vm", "thp", "sched", "cpufreq", "io", "gpu", "sf", "lmkd", "art", "watchdog_running", "diag_daemon", "guard", "ghostgms", "render", "config"):
            assert key in status_data, f"Missing key {key} in status-json"
        assert status_data["config"]["GHOSTGMS_MODE"] == "safe"
        assert status_data["config"]["ZRAM_AUTO_COMPACT"] == 1
        assert status_data["config"]["CHARGING_THERMAL_GUARD"] == 1
        assert status_data["render"]["state"] in ("off", "active")
        assert status_data["config"]["RENDER_ENABLED"] == 1
        assert status_data["config"]["RENDER_AUTO"] == 1
        assert status_data["config"]["RENDER_WORKERS"] == 4
        assert status_data["config"]["RENDER_P6_MHZ"] == 2802
        assert status_data["config"]["RENDER_GPU_FLOOR"] == 510000
        assert status_data["config"]["RENDER_OOM_ADJ"] == -600
        assert status_data["config"]["RENDER_CGROUP_MATCH"] == "droidspaces"
        assert status_data["config"]["THERMAL_FREQ_ENFORCE"] == "legacy"
        assert "top_swap_app" in status_data["zram"]
        gg_data = json.loads((sb / "status_gg.json").read_text(encoding="utf-8"))
        assert gg_data["ghostgms"]["mode"] == "safe"
        assert gg_data["ghostgms"]["disabled_cnt"] >= 35
        assert gg_data["ghostgms"]["failed_cnt"] == 0
        assert status_data["config"]["DIAG_DAEMON_ENABLED"] == 1
        assert status_data["config"]["DIAG_DAEMON_INTERVAL_SEC"] == 10
        assert status_data["config"]["DIAG_DAEMON_MAX_MB"] == 15
        assert status_data["config"]["ZRAM_SIZE_MB"] == 5120
        assert status_data["config"]["ART_DEX2OAT_FILTER"] == "speed"
        assert status_data["config"]["ZRAM_RUNTIME_RESIZE"] == 0
        assert status_data["config"]["ART_BOOT_PROPS"] == 0
        assert status_data["config"]["AUTO_BOOT_DIAG"] == 1
        assert status_data["config"]["SCHED_PROFILE"] == "ptune"
        assert status_data["config"]["IO_READ_AHEAD_KB"] == 0
        assert status_data["config"]["SF_TUNING_MODE"] == "ram_safe"
        assert status_data["config"]["MMD_ZRAM_SYNC"] == 1
        assert status_data["config"]["THERMAL_PROFILE"] == "balanced"
        assert status_data["config"]["DEEPDOZE_MODE"] == "balanced"
        assert status_data["config"]["DEEPDOZE_GRACE_SEC"] == 45
        assert status_data["config"]["DEEPDOZE_SKIP_CHARGING"] == 1
        assert status_data["config"]["DISABLE_TRACING"] == 1

    print("PASS: shell unit tests (zram, swapoff guard, config validator, guard FSM, 44-col diag, status-json)")


def check_zip_artifact(version: str) -> None:
    zip_path = DIST_DIR / f"caventus-oriole-{version}.zip"
    sha_path = DIST_DIR / f"caventus-oriole-{version}.zip.sha256"
    assert zip_path.is_file(), f"Missing {zip_path}"
    assert sha_path.is_file(), f"Missing {sha_path}"

    expected_entries = {
        p.relative_to(MODULE_DIR).as_posix()
        for p in MODULE_DIR.rglob("*")
        if p.is_file()
    }
    required_webui = {
        "webroot/index.html",
        "webroot/css/app.css",
        "webroot/js/presets.js",
        "webroot/js/theme.js",
        "webroot/js/bridge.js",
        "webroot/js/app.js",
    }
    assert required_webui.issubset(expected_entries), "Missing webroot files"

    with zipfile.ZipFile(zip_path, "r") as zf:
        names = set(zf.namelist())
        assert names == expected_entries, f"Zip mismatch: extra={names - expected_entries}, missing={expected_entries - names}"
        assert not any(n.startswith("module/") for n in names), "Zip must not nest under module/"
        assert not any(n.startswith("system/") or n.startswith("vendor/") for n in names), "Module must remain overlay-free"
        for info in zf.infolist():
            mode = (info.external_attr >> 16) & 0o777
            if info.filename.endswith(".sh") or info.filename == "bin/caventus-bin" or info.filename.endswith("update-binary"):
                assert mode == 0o755, f"Expected 0755 for {info.filename}, got {oct(mode)}"

    expected_hash = sha_path.read_text(encoding="utf-8").split()[0]
    actual_hash = hashlib.sha256(zip_path.read_bytes()).hexdigest()
    assert actual_hash == expected_hash, f"SHA256 mismatch: {actual_hash} != {expected_hash}"
    print(f"PASS: zip artifact ({zip_path.name}, {len(expected_entries)} entries, sha256 verified)")


def main() -> int:
    check_lf_line_endings()
    check_shell_syntax()
    check_js_syntax()
    check_rust_binary()
    version = check_module_prop()
    check_update_json(version)
    check_system_prop()
    check_shell_unit_tests()
    check_zip_artifact(version)
    print("ALL CHECKS PASSED")
    return 0


if __name__ == "__main__":
    sys.exit(main())
