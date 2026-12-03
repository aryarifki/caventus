#!/system/bin/sh
# Caventus GS101 Dynamic Thermal & Smart DeepDoze Guard Daemon for Pixel 6 (oriole)

if [ -n "${CAVENTUS_MODDIR:-}" ]; then
  MODDIR="$CAVENTUS_MODDIR"
else
  MODDIR=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
fi

CONFIG_ENV="${CAVENTUS_CONFIG_ENV:-/data/adb/caventus/config.env}"
LOG_FILE="${CAVENTUS_LOG_FILE:-/data/adb/caventus/caventus.log}"
GUARD_PID_FILE="${CAVENTUS_GUARD_PID_FILE:-/data/adb/caventus/guard.pid}"
GUARD_STATUS_FILE="${CAVENTUS_GUARD_STATUS_FILE:-/data/adb/caventus/guard.status}"
WHITELIST_FILE="${CAVENTUS_WHITELIST_FILE:-/data/adb/caventus/doze-whitelist.txt}"
DOZE_STATE_DIR="${CAVENTUS_DOZE_STATE_DIR:-/data/adb/caventus/doze-state}"
RT_DIR="${CAVENTUS_RT_DIR:-/data/adb/caventus/realtime}"
RT_EVENTS="$RT_DIR/events.log"

is_uint() {
  case "$1" in
    ''|*[!0-9]*) return 1 ;;
    *) return 0 ;;
  esac
}

in_range() {
  is_uint "$1" || return 1
  [ "$1" -ge "$2" ] && [ "$1" -le "$3" ]
}

read_first_line() {
  if [ -r "$1" ]; then
    head -n 1 "$1" 2>/dev/null | tr -d '\r\n'
  fi
}

log_msg() {
  _ts=$(date '+%Y-%m-%d %H:%M:%S' 2>/dev/null || echo "guard")
  _line="[$_ts] $*"
  _ld=$(dirname "$LOG_FILE")
  [ -d "$_ld" ] || mkdir -p "$_ld" 2>/dev/null || true
  echo "$_line" >> "$LOG_FILE" 2>/dev/null || true
}

rt_event() {
  mkdir -p "$RT_DIR" 2>/dev/null || true
  _ets=$(date '+%Y-%m-%d %H:%M:%S' 2>/dev/null || echo "unknown")
  echo "[$_ets] $*" >> "$RT_EVENTS" 2>/dev/null || true
}

write_node() {
  _path="$1"
  _val="$2"
  [ "${CAVENTUS_GUARD_DRY_RUN:-0}" = "1" ] && return 0
  if [ -w "$_path" ]; then
    printf '%s' "$_val" > "$_path" 2>/dev/null || return 1
    return 0
  fi
  return 1
}

guard_load_settings() {
  THERMAL_PROFILE="balanced"
  DEEPDOZE_MODE="balanced"
  DEEPDOZE_GRACE_SEC=45
  DEEPDOZE_SKIP_CHARGING=1
  IO_READ_AHEAD_KB=256
  MGLRU_ENABLED=1
  MGLRU_MIN_TTL_MS=1000
  VM_WATERMARK_SCALE_FACTOR=50
  VM_SWAPPINESS=60

  if [ -r "$CONFIG_ENV" ]; then
    while IFS= read -r _line || [ -n "$_line" ]; do
      case "$_line" in
        ''|'#'*) continue ;;
        THERMAL_PROFILE=*)
          _v=${_line#*=}
          case "$_v" in off|balanced|cool|performance) THERMAL_PROFILE="$_v" ;; esac
          ;;
        DEEPDOZE_MODE=*)
          _v=${_line#*=}
          case "$_v" in off|gentle|balanced|aggressive) DEEPDOZE_MODE="$_v" ;; esac
          ;;
        DEEPDOZE_GRACE_SEC=*)
          _v=${_line#*=}
          in_range "$_v" 10 600 && DEEPDOZE_GRACE_SEC="$_v"
          ;;
        DEEPDOZE_SKIP_CHARGING=*)
          _v=${_line#*=}
          case "$_v" in 0|1) DEEPDOZE_SKIP_CHARGING="$_v" ;; esac
          ;;
        IO_READ_AHEAD_KB=*)
          _v=${_line#*=}
          in_range "$_v" 0 1024 && IO_READ_AHEAD_KB="$_v"
          ;;
        MGLRU_ENABLED=*)
          _v=${_line#*=}
          case "$_v" in 0|1) MGLRU_ENABLED="$_v" ;; esac
          ;;
        MGLRU_MIN_TTL_MS=*)
          _v=${_line#*=}
          in_range "$_v" 0 10000 && MGLRU_MIN_TTL_MS="$_v"
          ;;
        VM_WATERMARK_SCALE_FACTOR=*)
          _v=${_line#*=}
          in_range "$_v" 10 500 && VM_WATERMARK_SCALE_FACTOR="$_v"
          ;;
        VM_SWAPPINESS=*)
          _v=${_line#*=}
          in_range "$_v" 1 200 && VM_SWAPPINESS="$_v"
          ;;
      esac
    done < "$CONFIG_ENV"
  fi
}

guard_is_running() {
  [ -f "$GUARD_PID_FILE" ] || return 1
  _gpid=$(read_first_line "$GUARD_PID_FILE")
  is_uint "$_gpid" || return 1
  kill -0 "$_gpid" 2>/dev/null || return 1
  if [ -r "/proc/$_gpid/cmdline" ]; then
    _cmd=$(tr '\000' ' ' < "/proc/$_gpid/cmdline" 2>/dev/null || true)
    case "$_cmd" in
      *caventus-guard*) return 0 ;;
      *) return 1 ;;
    esac
  fi
  return 0
}

find_tz_temp_path() {
  _want="$1"
  for _tz in /sys/class/thermal/thermal_zone*; do
    [ -r "$_tz/type" ] || continue
    _t=$(read_first_line "$_tz/type")
    if [ "$_t" = "$_want" ] && [ -r "$_tz/temp" ]; then
      printf '%s' "$_tz/temp"
      return 0
    fi
  done
  return 1
}

init_sensor_paths() {
  TZ_QI=$(find_tz_temp_path "qi_therm" || true)
  TZ_GNSS=$(find_tz_temp_path "gnss_tcxo_therm" || true)
  TZ_QUIET=$(find_tz_temp_path "quiet_therm" || true)
  TZ_BATT=$(find_tz_temp_path "battery" || true)
  TZ_USB2=$(find_tz_temp_path "usb_pwr_therm2" || true)
  TZ_DISP=$(find_tz_temp_path "disp_therm" || true)
  TZ_BIG=$(find_tz_temp_path "BIG" || true)

  BL_BRIGHTNESS=""
  BL_POWER=""
  for _bdir in /sys/class/backlight/*; do
    [ -d "$_bdir" ] || continue
    if [ -r "$_bdir/brightness" ]; then
      BL_BRIGHTNESS="$_bdir/brightness"
      [ -r "$_bdir/bl_power" ] && BL_POWER="$_bdir/bl_power"
      break
    fi
  done

  BATT_CURR="/sys/class/power_supply/battery/current_now"
  BATT_CAP="/sys/class/power_supply/battery/capacity"
  BATT_STAT="/sys/class/power_supply/battery/status"
}

read_tz_mc_path() {
  _p="$1"
  if [ -n "$_p" ] && [ -r "$_p" ]; then
    _raw=$(read_first_line "$_p")
    case "$_raw" in
      -*|[0-9]*)
        if awk -v x="$_raw" 'BEGIN { exit !(x ~ /^-?[0-9]+$/) }' 2>/dev/null; then
          printf '%s' "$_raw"
          return 0
        fi
        ;;
    esac
  fi
  printf '0'
}

read_tz_c_from_path() {
  _mc=$(read_tz_mc_path "$1")
  if [ "$_mc" = "0" ]; then
    printf '0.0'
    return 0
  fi
  awk -v t="$_mc" 'BEGIN { if (t > 200 || t < -200) printf "%.1f", t / 1000.0; else printf "%.1f", t + 0 }'
}

# Replicates /vendor/etc/thermal_info_config.json VIRTUAL-SKIN formula
compute_vskin_c() {
  if [ -n "${CAVENTUS_GUARD_MOCK_VSKIN:-}" ]; then
    printf '%s' "$CAVENTUS_GUARD_MOCK_VSKIN"
    return 0
  fi
  _qi=$(read_tz_mc_path "$TZ_QI")
  _gnss=$(read_tz_mc_path "$TZ_GNSS")
  _quiet=$(read_tz_mc_path "$TZ_QUIET")
  _batt=$(read_tz_mc_path "$TZ_BATT")
  _usb2=$(read_tz_mc_path "$TZ_USB2")
  _disp=$(read_tz_mc_path "$TZ_DISP")

  awk -v qi="$_qi" -v gnss="$_gnss" -v quiet="$_quiet" \
      -v batt="$_batt" -v usb2="$_usb2" -v disp="$_disp" '
    BEGIN {
      has = 0; maxv = -9999999;
      if (qi > 0 || gnss > 0) {
        v1 = 0.25 * qi + 0.75 * gnss - 4500.0;
        if (!has || v1 > maxv) { maxv = v1; has = 1; }
      }
      if (qi > 0 || quiet > 0) {
        v2 = 0.25 * qi + 0.75 * quiet;
        if (!has || v2 > maxv) { maxv = v2; has = 1; }
      }
      if (qi > 0 || batt > 0) {
        v3 = 0.22 * qi + 0.78 * batt - 500.0;
        if (!has || v3 > maxv) { maxv = v3; has = 1; }
      }
      if (disp > 0 && usb2 > 0) {
        v4 = 0.16 * usb2 + 0.84 * disp + 1500.0;
        if (!has || v4 > maxv) { maxv = v4; has = 1; }
      }
      if (quiet > 0 && batt > 0) {
        v5 = 2.15 * quiet - 1.15 * batt - 2000.0;
        if (!has || v5 > maxv) { maxv = v5; has = 1; }
      }
      if (!has) { printf "0.0"; exit; }
      printf "%.1f", maxv / 1000.0;
    }'
}

read_batt_ma() {
  if [ -r "$BATT_CURR" ]; then
    _raw=$(read_first_line "$BATT_CURR")
    awk -v c="${_raw:-0}" 'BEGIN { if (c ~ /^-?[0-9]+$/) printf "%.0f", c / 1000.0; else printf "0" }'
  else
    printf '0'
  fi
}

read_batt_pct() {
  if [ -r "$BATT_CAP" ]; then
    _cap=$(read_first_line "$BATT_CAP")
    is_uint "$_cap" && { printf '%s' "$_cap"; return 0; }
  fi
  printf '0'
}

is_charging() {
  if [ -n "${CAVENTUS_GUARD_MOCK_SCREEN:-}" ]; then
    [ "$CAVENTUS_GUARD_MOCK_SCREEN" = "chg" ]
    return $?
  fi
  if [ "${CAVENTUS_GUARD_MOCK_USB_ONLINE:-0}" = "1" ]; then
    return 0
  fi
  if [ -r "$BATT_STAT" ]; then
    _st=$(read_first_line "$BATT_STAT")
    case "$_st" in
      Charging|Full) return 0 ;;
    esac
  fi
  for _psy in /sys/class/power_supply/usb/online /sys/class/power_supply/wireless/online /sys/class/power_supply/tcpm-source-psy-i2c-max77759tcpc/online; do
    if [ -r "$_psy" ] && [ "$(read_first_line "$_psy")" = "1" ]; then
      return 0
    fi
  done
  return 1
}

detect_screen_state() {
  if [ -n "${CAVENTUS_GUARD_MOCK_SCREEN:-}" ]; then
    case "$CAVENTUS_GUARD_MOCK_SCREEN" in
      off) printf 'off' ;;
      chg) printf 'on' ;;
      *)   printf 'on' ;;
    esac
    return 0
  fi
  if [ -n "$BL_BRIGHTNESS" ] && [ -r "$BL_BRIGHTNESS" ]; then
    _bl=$(read_first_line "$BL_BRIGHTNESS")
    if is_uint "$_bl"; then
      if [ "$_bl" -gt 0 ]; then
        printf 'on'
      else
        printf 'off'
      fi
      return 0
    fi
  fi
  if [ -n "$BL_POWER" ] && [ -r "$BL_POWER" ]; then
    _bp=$(read_first_line "$BL_POWER")
    if [ "$_bp" = "0" ]; then
      printf 'on'
    else
      printf 'off'
    fi
    return 0
  fi
  printf 'on'
}

confirm_screen_actually_off() {
  [ -n "${CAVENTUS_GUARD_MOCK_SCREEN:-}" ] && {
    [ "$CAVENTUS_GUARD_MOCK_SCREEN" = "off" ]
    return $?
  }
  if command -v dumpsys >/dev/null 2>&1; then
    _pw=$(dumpsys power 2>/dev/null | grep -m1 -E 'mWakefulness=|Display Power: state=' || true)
    case "$_pw" in
      *mWakefulness=Awake*|*state=ON*) return 1 ;;
    esac
  fi
  return 0
}

is_in_call() {
  [ "${CAVENTUS_GUARD_DRY_RUN:-0}" = "1" ] && return 1
  if command -v dumpsys >/dev/null 2>&1; then
    if dumpsys telephony.registry 2>/dev/null | grep -qE 'mCallState=(1|2)'; then
      return 0
    fi
  fi
  return 1
}

valid_pkg_name() {
  case "$1" in
    ''|*[!A-Za-z0-9_.-]*|*..*|.*|*.) return 1 ;;
    *.*) return 0 ;;
    *) return 1 ;;
  esac
}

ensure_whitelist() {
  _wdir=$(dirname "$WHITELIST_FILE")
  mkdir -p "$_wdir" 2>/dev/null || true
  if [ ! -s "$WHITELIST_FILE" ]; then
    cat <<'EOF' > "$WHITELIST_FILE"
# Caventus DeepDoze Whitelist (one package name per line)
# System defaults (dialer, SMS, launcher, active IME, GMS) are auto-protected.
com.whatsapp
com.whatsapp.w4b
org.telegram.messenger
com.google.android.gm
com.google.android.deskclock
com.google.android.dialer
com.google.android.apps.messaging
com.google.android.gms
com.google.android.gsf
me.weishu.kernelsu
com.rifsxd.ksunext
com.droidspaces.app
com.pittvandewitt.viperfx
EOF
  fi
}

cmd_whitelist_list() {
  ensure_whitelist
  grep -vE '^[[:space:]]*(#|$)' "$WHITELIST_FILE" 2>/dev/null || true
}

cmd_whitelist_add() {
  _pkg="${1:-}"
  if ! valid_pkg_name "$_pkg"; then
    echo "Invalid package name: $_pkg" >&2
    return 1
  fi
  ensure_whitelist
  if ! grep -qxF "$_pkg" "$WHITELIST_FILE" 2>/dev/null; then
    echo "$_pkg" >> "$WHITELIST_FILE"
  fi
  echo "ADDED $_pkg"
}

cmd_whitelist_remove() {
  _pkg="${1:-}"
  if ! valid_pkg_name "$_pkg"; then
    echo "Invalid package name: $_pkg" >&2
    return 1
  fi
  ensure_whitelist
  _wt="${WHITELIST_FILE}.tmp.$$"
  grep -vxF "$_pkg" "$WHITELIST_FILE" > "$_wt" 2>/dev/null || true
  mv -f "$_wt" "$WHITELIST_FILE"
  echo "REMOVED $_pkg"
}

build_effective_whitelist() {
  ensure_whitelist
  _ewl_out="$1"
  grep -vE '^[[:space:]]*(#|$)' "$WHITELIST_FILE" 2>/dev/null > "$_ewl_out" || : > "$_ewl_out"
  if [ "${CAVENTUS_GUARD_DRY_RUN:-0}" != "1" ]; then
    if command -v cmd >/dev/null 2>&1; then
      for _role in android.app.role.DIALER android.app.role.SMS android.app.role.HOME; do
        cmd role get-role-holders "$_role" 2>/dev/null | tr ' ' '\n' >> "$_ewl_out" || true
      done
    fi
    if command -v settings >/dev/null 2>&1; then
      _ime=$(settings get secure default_input_method 2>/dev/null | cut -d/ -f1 || true)
      valid_pkg_name "$_ime" && echo "$_ime" >> "$_ewl_out"
    fi
  fi
}

zone_rank() {
  case "${1:-Z0}" in
    Z1) printf '1' ;;
    Z2) printf '2' ;;
    Z3) printf '3' ;;
    *)  printf '0' ;;
  esac
}

# Pure deterministic thermal zone evaluator with hysteresis (-1.5C Z1/Z2, -2.0C Z3)
decide_thermal_zone() {
  _prof="${1:-balanced}"
  _cur="${2:-Z0}"
  _vsk="${3:-0}"
  _big="${4:-0}"
  _bat="${5:-0}"

  if [ "$_prof" = "off" ]; then
    printf 'OFF'
    return 0
  fi

  _cz=0
  case "$_cur" in
    Z1) _cz=1 ;;
    Z2) _cz=2 ;;
    Z3) _cz=3 ;;
  esac

  case "$_prof" in
    cool)
      _e1v="35.5"; _e1b="68.0"; _e1t="37.0"
      _e2v="38.0"; _e2b="74.0"; _e2t="39.5"
      _e3v="41.0"; _e3b="80.0"; _e3t="42.0"
      ;;
    performance)
      _e1v="39.5"; _e1b="76.0"; _e1t="40.0"
      _e2v="42.0"; _e2b="82.0"; _e2t="42.5"
      _e3v="44.5"; _e3b="88.0"; _e3t="45.0"
      ;;
    *)
      _e1v="37.5"; _e1b="72.0"; _e1t="38.5"
      _e2v="40.0"; _e2b="78.0"; _e2t="41.0"
      _e3v="43.0"; _e3b="85.0"; _e3t="43.5"
      ;;
  esac

  awk -v cz="$_cz" -v vsk="$_vsk" -v big="$_big" -v bat="$_bat" \
      -v e1v="$_e1v" -v e1b="$_e1b" -v e1t="$_e1t" \
      -v e2v="$_e2v" -v e2b="$_e2b" -v e2t="$_e2t" \
      -v e3v="$_e3v" -v e3b="$_e3b" -v e3t="$_e3t" '
    BEGIN {
      v = vsk + 0; b = big + 0; t = bat + 0;
      hot3 = (v >= e3v || b >= e3b || t >= e3t);
      hot2 = (v >= e2v || b >= e2b || t >= e2t);
      hot1 = (v >= e1v || b >= e1b || t >= e1t);
      stay3 = (v >= (e3v - 2.0) || b >= (e3b - 2.0) || t >= (e3t - 2.0));
      stay2 = (v >= (e2v - 1.5) || b >= (e2b - 1.5) || t >= (e2t - 1.5));
      stay1 = (v >= (e1v - 1.5) || b >= (e1b - 1.5) || t >= (e1t - 1.5));
      if (hot3 || (cz >= 3 && stay3)) printf "Z3";
      else if (hot2 || (cz >= 2 && stay2)) printf "Z2";
      else if (hot1 || (cz >= 1 && stay1)) printf "Z1";
      else printf "Z0";
    }'
}

apply_zone_caps() {
  _prof="${1:-balanced}"
  _zone="${2:-Z0}"

  _ta=1024; _fg=1024; _bg=512; _sbg=512; _d2o=615
  _p0=1401000; _p4=1836000; _p6=2507000; _gpu=848000

  case "$_zone" in
    SOFF)
      _ta=512; _fg=512; _bg=192; _sbg=192; _d2o=256
      _p0=1401000; _p4=1328000; _p6=1277000; _gpu=400000
      ;;
    Z1)
      case "$_prof" in
        cool)        _ta=1024; _fg=1024; _bg=256; _sbg=256; _d2o=320; _p0=1401000; _p4=1663000; _p6=2048000; _gpu=701000 ;;
        performance) _ta=1024; _fg=1024; _bg=384; _sbg=384; _d2o=448; _p0=1401000; _p4=1836000; _p6=2401000; _gpu=848000 ;;
        *)           _ta=1024; _fg=1024; _bg=320; _sbg=320; _d2o=400; _p0=1401000; _p4=1836000; _p6=2188000; _gpu=762000 ;;
      esac
      ;;
    Z2)
      case "$_prof" in
        cool)        _ta=896;  _fg=768;  _bg=192; _sbg=192; _d2o=224; _p0=1328000; _p4=1491000; _p6=1582000; _gpu=510000 ;;
        performance) _ta=1024; _fg=960;  _bg=256; _sbg=256; _d2o=320; _p0=1401000; _p4=1836000; _p6=2048000; _gpu=701000 ;;
        *)           _ta=1024; _fg=896;  _bg=224; _sbg=224; _d2o=256; _p0=1401000; _p4=1663000; _p6=1826000; _gpu=572000 ;;
      esac
      ;;
    Z3)
      case "$_prof" in
        cool)        _ta=768;  _fg=640;  _bg=128; _sbg=128; _d2o=128; _p0=1098000; _p4=1197000; _p6=1277000; _gpu=351000 ;;
        performance) _ta=960;  _fg=832;  _bg=160; _sbg=160; _d2o=192; _p0=1328000; _p4=1491000; _p6=1582000; _gpu=510000 ;;
        *)           _ta=896;  _fg=768;  _bg=128; _sbg=128; _d2o=160; _p0=1197000; _p4=1328000; _p6=1426000; _gpu=400000 ;;
      esac
      ;;
  esac

  write_node /proc/vendor_sched/groups/ta/uclamp_max "$_ta" || true
  write_node /proc/vendor_sched/groups/fg/uclamp_max "$_fg" || true
  write_node /proc/vendor_sched/groups/bg/uclamp_max "$_bg" || true
  write_node /proc/vendor_sched/groups/sys_bg/uclamp_max "$_sbg" || true
  write_node /proc/vendor_sched/groups/dex2oat/uclamp_max "$_d2o" || true
  write_node /sys/devices/system/cpu/cpufreq/policy0/sched_pixel/limit_frequency "$_p0" || true
  write_node /sys/devices/system/cpu/cpufreq/policy4/sched_pixel/limit_frequency "$_p4" || true
  write_node /sys/devices/system/cpu/cpufreq/policy6/sched_pixel/limit_frequency "$_p6" || true
  write_node /sys/devices/platform/1c500000.mali/scaling_max_freq "$_gpu" || true

  CUR_BG_UCLAMP="$_bg"
  CUR_P6_LIM_MHZ=$(( _p6 / 1000 ))
  CUR_GPU_MAX_MHZ=$(( _gpu / 1000 ))
}

read_suspend_count() {
  _sc_val=$(read_first_line "/sys/power/suspend_stats/$1")
  is_uint "$_sc_val" && { printf '%s' "$_sc_val"; return 0; }
  printf '0'
}

read_top_wakeup_source() {
  _tws=""
  _ws_file="${CAVENTUS_WAKEUP_SOURCES_FILE:-/sys/kernel/debug/wakeup_sources}"
  if [ -r "$_ws_file" ]; then
    _tws=$(tr -s '\t' '\t' < "$_ws_file" 2>/dev/null | awk -F'\t' '
      NR == 1 { next }
      NF >= 7 {
        nm = $1; gsub(/^[ \t]+|[ \t]+$/, "", nm);
        wk = $4 + 0; tot = $7 + 0;
        if (nm == "" || nm == "deleted" || nm == "epollm33:system_server" || nm == "fts_tp") next;
        score = tot + wk * 1000;
        if (score > best_score) {
          best_score = score; best_nm = nm; best_wk = wk; best_tot = tot;
        }
      }
      END {
        if (best_nm != "") {
          if (best_tot >= 60000) printf "%s(%dm/wk%d)", best_nm, int(best_tot / 60000), best_wk;
          else printf "%s(%ds/wk%d)", best_nm, int(best_tot / 1000), best_wk;
        }
      }
    ' 2>/dev/null || true)
  fi
  if [ -z "$_tws" ] && [ -z "${CAVENTUS_WAKEUP_SOURCES_FILE:-}" ] && [ -d /sys/class/wakeup ]; then
    _tws=$(for _wd in /sys/class/wakeup/wakeup*; do
      [ -r "$_wd/name" ] || continue
      _wn=$(read_first_line "$_wd/name")
      _ww=$(read_first_line "$_wd/wakeup_count"); is_uint "$_ww" || _ww=0
      _wt=$(read_first_line "$_wd/total_time_ms"); is_uint "$_wt" || _wt=0
      printf '%s\t%s\t%s\n' "$_wn" "$_ww" "$_wt"
    done 2>/dev/null | awk -F'\t' '
      NF >= 3 {
        nm = $1; wk = $2 + 0; tot = $3 + 0;
        if (nm == "" || nm == "deleted" || nm == "epollm33:system_server" || nm == "fts_tp") next;
        score = tot + wk * 1000;
        if (score > best_score) {
          best_score = score; best_nm = nm; best_wk = wk; best_tot = tot;
        }
      }
      END {
        if (best_nm != "") {
          if (best_tot >= 60000) printf "%s(%dm/wk%d)", best_nm, int(best_tot / 60000), best_wk;
          else printf "%s(%ds/wk%d)", best_nm, int(best_tot / 1000), best_wk;
        }
      }
    ' 2>/dev/null || true)
  fi
  printf '%s' "${_tws:-none}"
}

list_running_3p_pkgs() {
  _all_3p="$DOZE_STATE_DIR/.all3p.$$"
  _run_p="$DOZE_STATE_DIR/.runp.$$"
  pm list packages -3 2>/dev/null | sed 's/^package://' | sort -u > "$_all_3p" 2>/dev/null || : > "$_all_3p"
  if ps -A -o NAME >/dev/null 2>&1; then
    ps -A -o NAME 2>/dev/null | awk -F: 'NR>1 && NF>=1 {print $1}' | sort -u > "$_run_p" 2>/dev/null || : > "$_run_p"
  else
    ps -eo comm 2>/dev/null | awk -F: 'NR>1 && NF>=1 {print $1}' | sort -u > "$_run_p" 2>/dev/null || : > "$_run_p"
  fi
  _matched=$(awk 'NR==FNR{a[$1]=1; next} a[$1]{print $1}' "$_all_3p" "$_run_p" 2>/dev/null || true)
  if [ -n "$_matched" ]; then
    printf '%s\n' "$_matched"
  else
    cat "$_all_3p" 2>/dev/null || true
  fi
  rm -f "$_all_3p" "$_run_p" 2>/dev/null || true
}

doze_restrict_pkg() {
  _dr_mode="$1"
  _dr_pkg="$2"
  _dr_touched="$3"
  _dr_keep="$4"
  _dr_wlkeep="$5"

  echo "$_dr_pkg" >> "$_dr_touched"
  case "$_dr_mode" in
    gentle)
      am set-standby-bucket "$_dr_pkg" rare >/dev/null 2>&1 || true
      am make-uid-idle "$_dr_pkg" >/dev/null 2>&1 || true
      ;;
    balanced)
      am set-standby-bucket "$_dr_pkg" restricted >/dev/null 2>&1 || true
      if command -v cmd >/dev/null 2>&1; then
        if cmd appops get "$_dr_pkg" RUN_ANY_IN_BACKGROUND 2>/dev/null | grep -qi 'ignore'; then
          echo "$_dr_pkg" >> "$_dr_keep"
        else
          cmd appops set "$_dr_pkg" RUN_ANY_IN_BACKGROUND ignore >/dev/null 2>&1 || true
        fi
      fi
      am make-uid-idle "$_dr_pkg" >/dev/null 2>&1 || true
      ;;
    aggressive)
      am set-standby-bucket "$_dr_pkg" restricted >/dev/null 2>&1 || true
      if command -v cmd >/dev/null 2>&1; then
        if cmd appops get "$_dr_pkg" RUN_ANY_IN_BACKGROUND 2>/dev/null | grep -qi 'ignore'; then
          echo "$_dr_pkg" >> "$_dr_keep"
        else
          cmd appops set "$_dr_pkg" RUN_ANY_IN_BACKGROUND ignore >/dev/null 2>&1 || true
        fi
        if cmd appops get "$_dr_pkg" WAKE_LOCK 2>/dev/null | grep -qi 'ignore'; then
          echo "$_dr_pkg" >> "$_dr_wlkeep"
        else
          cmd appops set "$_dr_pkg" WAKE_LOCK ignore >/dev/null 2>&1 || true
        fi
      fi
      am set-inactive "$_dr_pkg" true >/dev/null 2>&1 || true
      am make-uid-idle "$_dr_pkg" >/dev/null 2>&1 || true
      ;;
  esac
}

doze_enter() {
  _dmode="$1"
  mkdir -p "$DOZE_STATE_DIR" 2>/dev/null || true
  _touched="$DOZE_STATE_DIR/touched.pkgs"
  _keep="$DOZE_STATE_DIR/appops_keep.pkgs"
  _wlkeep="$DOZE_STATE_DIR/wakelock_keep.pkgs"
  : > "$_touched"
  : > "$_keep"
  : > "$_wlkeep"

  _rcnt=0
  if [ "${CAVENTUS_GUARD_DRY_RUN:-0}" = "1" ]; then
    echo "dryrun.sample.pkg" > "$_touched"
    _rcnt=1
    DOZE_RESTRICTED_CNT="$_rcnt"
    return 0
  fi

  if command -v dumpsys >/dev/null 2>&1; then
    dumpsys deviceidle force-idle deep >/dev/null 2>&1 || true
  fi

  _ewl="$DOZE_STATE_DIR/.ewl.$$"
  build_effective_whitelist "$_ewl"

  if command -v pm >/dev/null 2>&1 && command -v am >/dev/null 2>&1; then
    for _pkg in $(list_running_3p_pkgs); do
      valid_pkg_name "$_pkg" || continue
      if grep -qxF "$_pkg" "$_ewl" 2>/dev/null; then
        continue
      fi
      doze_restrict_pkg "$_dmode" "$_pkg" "$_touched" "$_keep" "$_wlkeep"
      _rcnt=$((_rcnt + 1))
    done
  fi
  rm -f "$_ewl" 2>/dev/null || true
  DOZE_RESTRICTED_CNT="$_rcnt"
}

doze_refire() {
  _dmode="$1"
  [ "${CAVENTUS_GUARD_DRY_RUN:-0}" = "1" ] && return 0
  if command -v dumpsys >/dev/null 2>&1; then
    _cur_idle=$(dumpsys deviceidle get deep 2>/dev/null || echo "")
    case "$_cur_idle" in
      *IDLE*) ;;
      *) dumpsys deviceidle force-idle deep >/dev/null 2>&1 || true ;;
    esac
  fi
  _touched="$DOZE_STATE_DIR/touched.pkgs"
  _keep="$DOZE_STATE_DIR/appops_keep.pkgs"
  _wlkeep="$DOZE_STATE_DIR/wakelock_keep.pkgs"
  if command -v pm >/dev/null 2>&1 && command -v am >/dev/null 2>&1; then
    _ewl="$DOZE_STATE_DIR/.ewl.$$"
    build_effective_whitelist "$_ewl"
    for _pkg in $(list_running_3p_pkgs); do
      valid_pkg_name "$_pkg" || continue
      grep -qxF "$_pkg" "$_ewl" 2>/dev/null && continue
      grep -qxF "$_pkg" "$_touched" 2>/dev/null && continue
      doze_restrict_pkg "$_dmode" "$_pkg" "$_touched" "$_keep" "$_wlkeep"
      DOZE_RESTRICTED_CNT=$((DOZE_RESTRICTED_CNT + 1))
    done
    rm -f "$_ewl" 2>/dev/null || true
  fi
}

doze_exit() {
  _dmode="${1:-balanced}"
  _touched="$DOZE_STATE_DIR/touched.pkgs"
  _keep="$DOZE_STATE_DIR/appops_keep.pkgs"
  _wlkeep="$DOZE_STATE_DIR/wakelock_keep.pkgs"
  _restored=0

  if [ "${CAVENTUS_GUARD_DRY_RUN:-0}" != "1" ]; then
    if command -v dumpsys >/dev/null 2>&1; then
      dumpsys deviceidle unforce >/dev/null 2>&1 || true
    fi
    if [ -r "$_touched" ] && command -v am >/dev/null 2>&1; then
      while IFS= read -r _pkg || [ -n "$_pkg" ]; do
        valid_pkg_name "$_pkg" || continue
        am set-standby-bucket "$_pkg" active >/dev/null 2>&1 || true
        case "$_dmode" in
          balanced|aggressive)
            if command -v cmd >/dev/null 2>&1; then
              if ! grep -qxF "$_pkg" "$_keep" 2>/dev/null; then
                cmd appops set "$_pkg" RUN_ANY_IN_BACKGROUND allow >/dev/null 2>&1 || true
              fi
            fi
            ;;
        esac
        if [ "$_dmode" = "aggressive" ]; then
          if command -v cmd >/dev/null 2>&1; then
            if ! grep -qxF "$_pkg" "$_wlkeep" 2>/dev/null; then
              cmd appops set "$_pkg" WAKE_LOCK allow >/dev/null 2>&1 || true
            fi
          fi
          am set-inactive "$_pkg" false >/dev/null 2>&1 || true
        fi
        _restored=$((_restored + 1))
      done < "$_touched"
    fi
  elif [ -r "$_touched" ]; then
    _restored=$(wc -l < "$_touched" 2>/dev/null | tr -d ' ' || echo 0)
  fi

  rm -f "$_touched" "$_keep" "$_wlkeep" 2>/dev/null || true
  DOZE_RESTORED_CNT="$_restored"
  DOZE_RESTRICTED_CNT=0
}

guard_heal_sysfs_drift() {
  [ "${CAVENTUS_GUARD_DRY_RUN:-0}" = "1" ] && return 0
  if [ -r /sys/block/sda/queue/read_ahead_kb ] && [ -w /sys/block/sda/queue/read_ahead_kb ]; then
    _cur_ra=$(read_first_line /sys/block/sda/queue/read_ahead_kb)
    if [ -n "$_cur_ra" ] && [ "$_cur_ra" != "$IO_READ_AHEAD_KB" ]; then
      for _blk in /sys/block/sd*; do
        [ -w "$_blk/queue/read_ahead_kb" ] && printf '%s' "$IO_READ_AHEAD_KB" > "$_blk/queue/read_ahead_kb" 2>/dev/null || true
      done
      rt_event "[drift_healed] sda_ra: $_cur_ra -> $IO_READ_AHEAD_KB"
    fi
  fi
  if [ "$MGLRU_ENABLED" = "1" ] && [ -r /sys/kernel/mm/lru_gen/min_ttl_ms ] && [ -w /sys/kernel/mm/lru_gen/min_ttl_ms ]; then
    _cur_ttl=$(read_first_line /sys/kernel/mm/lru_gen/min_ttl_ms)
    if [ -n "$_cur_ttl" ] && [ "$_cur_ttl" != "$MGLRU_MIN_TTL_MS" ]; then
      printf '%s' "$MGLRU_MIN_TTL_MS" > /sys/kernel/mm/lru_gen/min_ttl_ms 2>/dev/null || true
      rt_event "[drift_healed] mglru_ttl: $_cur_ttl -> $MGLRU_MIN_TTL_MS"
    fi
  fi
  if [ -r /proc/sys/vm/watermark_scale_factor ] && [ -w /proc/sys/vm/watermark_scale_factor ]; then
    _cur_wm=$(read_first_line /proc/sys/vm/watermark_scale_factor)
    if [ -n "$_cur_wm" ] && [ "$_cur_wm" != "$VM_WATERMARK_SCALE_FACTOR" ]; then
      printf '%s' "$VM_WATERMARK_SCALE_FACTOR" > /proc/sys/vm/watermark_scale_factor 2>/dev/null || true
      rt_event "[drift_healed] vm_wm: $_cur_wm -> $VM_WATERMARK_SCALE_FACTOR"
    fi
  fi
  if [ -r /proc/sys/vm/swappiness ] && [ -w /proc/sys/vm/swappiness ]; then
    _cur_sw=$(read_first_line /proc/sys/vm/swappiness)
    if [ -n "$_cur_sw" ] && [ "$_cur_sw" != "$VM_SWAPPINESS" ]; then
      printf '%s' "$VM_SWAPPINESS" > /proc/sys/vm/swappiness 2>/dev/null || true
      rt_event "[drift_healed] vm_swappiness: $_cur_sw -> $VM_SWAPPINESS"
    fi
  fi
}

write_guard_status() {
  _sdir=$(dirname "$GUARD_STATUS_FILE")
  mkdir -p "$_sdir" 2>/dev/null || true
  _gst="${GUARD_STATUS_FILE}.tmp.$$"
  cat <<EOF > "$_gst"
state=$1
pid=$2
started=$3
thermal_profile=$4
doze_mode=$5
screen=$6
thermal_zone=$7
doze_state=$8
vskin_c=$9
quiet_c=${10}
big_c=${11}
batt_c=${12}
batt_ma=${13}
batt_pct=${14}
standby_ma_avg=${15}
standby_ma_min=${16}
standby_ma_max=${17}
doze_cycles=${18}
restricted_cnt=${19}
bg_uclamp=${20}
p6_lim_mhz=${21}
gpu_max_mhz=${22}
last_ts=${23}
last_event=${24}
EOF
  mv -f "$_gst" "$GUARD_STATUS_FILE" 2>/dev/null || true
}

read_status_kv() {
  _fk="$1"
  _fdef="$2"
  if [ -r "$GUARD_STATUS_FILE" ]; then
    _fv=$(grep -m1 "^${_fk}=" "$GUARD_STATUS_FILE" 2>/dev/null | cut -d= -f2- || true)
    [ -n "$_fv" ] && { printf '%s' "$_fv"; return 0; }
  fi
  printf '%s' "$_fdef"
}

cmd_loop() {
  _gdir=$(dirname "$GUARD_PID_FILE")
  mkdir -p "$_gdir" "$DOZE_STATE_DIR" "$RT_DIR" 2>/dev/null || true
  echo "$$" > "$GUARD_PID_FILE"
  echo -900 > "/proc/$$/oom_score_adj" 2>/dev/null || true
  renice -n 5 "$$" >/dev/null 2>&1 || true

  guard_load_settings
  init_sensor_paths
  ensure_whitelist

  # Crash-safe recovery if previous boot/daemon left DeepDoze state dirty
  if [ -f "$DOZE_STATE_DIR/touched.pkgs" ]; then
    doze_exit "$DEEPDOZE_MODE"
    rt_event "[guard_recover] cleaned stale deepdoze packages restored=$DOZE_RESTORED_CNT"
  fi

  CUR_BG_UCLAMP=512
  CUR_P6_LIM_MHZ=2507
  CUR_GPU_MAX_MHZ=848
  DOZE_RESTRICTED_CNT=0
  DOZE_RESTORED_CNT=0

  _cur_zone="Z0"
  [ "$THERMAL_PROFILE" = "off" ] && _cur_zone="OFF"
  _doze_state="ACTIVE"
  _screen_off_since=0
  _doze_entered_epoch=0
  _doze_entered_pct=0
  _doze_susp_ok=0
  _doze_susp_fl=0
  _last_refire_epoch=0
  _last_cfg_epoch=0
  _last_heal_epoch=$(date +%s 2>/dev/null || echo 0)
  _last_status_epoch=0
  _last_status_sig=""
  _stby_settled=0
  _big_hot_streak=0
  _last_evt="guard_started"
  _started_ts=$(date '+%Y-%m-%d %H:%M:%S' 2>/dev/null || echo "unknown")

  _stby_sum=0
  _stby_cnt=0
  _stby_avg=0
  _stby_min=0
  _stby_max=0
  _doze_cycles=0

  apply_zone_caps "$THERMAL_PROFILE" "$_cur_zone"

  cleanup_guard() {
    if [ "$_doze_state" = "DEEP" ] || [ -f "$DOZE_STATE_DIR/touched.pkgs" ]; then
      doze_exit "$DEEPDOZE_MODE"
    fi
    apply_zone_caps "off" "OFF"
    write_guard_status "stopped" "0" "$_started_ts" "$THERMAL_PROFILE" "$DEEPDOZE_MODE" \
      "on" "OFF" "ACTIVE" "0.0" "0.0" "0.0" "0.0" "0" "0" \
      "$_stby_avg" "$_stby_min" "$_stby_max" "$_doze_cycles" "0" \
      "$CUR_BG_UCLAMP" "$CUR_P6_LIM_MHZ" "$CUR_GPU_MAX_MHZ" \
      "$(date '+%H:%M:%S' 2>/dev/null || echo '-')" "guard_stopped"
    rm -f "$GUARD_PID_FILE" 2>/dev/null || true
    exit 0
  }
  trap cleanup_guard INT TERM

  _poll_s="${CAVENTUS_GUARD_POLL_SEC:-2}"
  is_uint "$_poll_s" || _poll_s=2
  [ "$_poll_s" -lt 1 ] && _poll_s=1

  _doze_poll_s="${CAVENTUS_GUARD_DOZE_POLL_SEC:-10}"
  is_uint "$_doze_poll_s" || _doze_poll_s=10
  [ "$_doze_poll_s" -lt 1 ] && _doze_poll_s=1

  while true; do
    _now_epoch=$(date +%s 2>/dev/null || echo 0)
    _now_ts=$(date '+%H:%M:%S' 2>/dev/null || echo "00:00:00")

    if [ "$_doze_state" != "DEEP" ] && [ $((_now_epoch - _last_cfg_epoch)) -ge 15 ]; then
      _last_cfg_epoch=$_now_epoch
      guard_load_settings
      if [ "$THERMAL_PROFILE" = "off" ] && [ "$DEEPDOZE_MODE" = "off" ]; then
        _last_evt="guard_disabled"
        break
      fi
    fi

    _raw_scr=$(detect_screen_state)
    _chg=0
    if is_charging; then
      _chg=1
    fi
    _scr_label="$_raw_scr"
    [ "$_chg" = "1" ] && [ "$_raw_scr" = "on" ] && _scr_label="chg"
    [ "$_chg" = "1" ] && [ "$_raw_scr" = "off" ] && _scr_label="chg_off"

    _vsk=$(compute_vskin_c)
    _qc=$(read_tz_c_from_path "$TZ_QUIET")
    if [ -n "${CAVENTUS_GUARD_MOCK_BIG:-}" ]; then
      _big="$CAVENTUS_GUARD_MOCK_BIG"
    else
      _big=$(read_tz_c_from_path "$TZ_BIG")
    fi
    if [ -n "${CAVENTUS_GUARD_MOCK_BATT:-}" ]; then
      _batc="$CAVENTUS_GUARD_MOCK_BATT"
    else
      _batc=$(read_tz_c_from_path "$TZ_BATT")
    fi
    _bma=$(read_batt_ma)
    _bpct=$(read_batt_pct)

    # Smart DeepDoze FSM
    if [ "$_raw_scr" = "off" ]; then
      if [ "$_doze_state" = "ACTIVE" ]; then
        if [ "$DEEPDOZE_MODE" != "off" ] && { [ "$DEEPDOZE_SKIP_CHARGING" != "1" ] || [ "$_chg" = "0" ]; }; then
          if [ "$_screen_off_since" -eq 0 ]; then
            _screen_off_since=$_now_epoch
            _doze_state="GRACE"
          fi
        fi
      elif [ "$_doze_state" = "GRACE" ]; then
        if [ "$DEEPDOZE_MODE" = "off" ] || { [ "$DEEPDOZE_SKIP_CHARGING" = "1" ] && [ "$_chg" = "1" ]; }; then
          _doze_state="ACTIVE"
          _screen_off_since=0
        elif [ $((_now_epoch - _screen_off_since)) -ge "$DEEPDOZE_GRACE_SEC" ]; then
          if confirm_screen_actually_off && ! is_in_call; then
            _cur_zone="SOFF"
            apply_zone_caps "$THERMAL_PROFILE" "SOFF"
            doze_enter "$DEEPDOZE_MODE"
            _doze_state="DEEP"
            _doze_entered_epoch=$_now_epoch
            _doze_entered_pct=$_bpct
            _doze_susp_ok=$(read_suspend_count success)
            _doze_susp_fl=$(read_suspend_count fail)
            _last_refire_epoch=$_now_epoch
            _stby_settled=0
            _doze_cycles=$((_doze_cycles + 1))
            _last_evt="doze_enter_${DEEPDOZE_MODE}_n${DOZE_RESTRICTED_CNT}"
            rt_event "[doze_enter] mode=${DEEPDOZE_MODE} restricted=${DOZE_RESTRICTED_CNT} batt_pct=${_bpct}% batt_ma=${_bma}mA bg=${CUR_BG_UCLAMP} p6_lim=${CUR_P6_LIM_MHZ}MHz"
          else
            _doze_state="ACTIVE"
            _screen_off_since=0
          fi
        fi
      elif [ "$_doze_state" = "DEEP" ]; then
        if [ "$_stby_settled" = "0" ] && [ $((_now_epoch - _doze_entered_epoch)) -ge 60 ] && [ "${_bma:-0}" -le 0 ] 2>/dev/null; then
          _stby_settled=1
          _abs_ma=$(awk -v m="$_bma" 'BEGIN { if (m < 0) printf "%.0f", -m; else printf "%.0f", m }')
          _stby_sum=$(awk -v s="$_stby_sum" -v a="$_abs_ma" 'BEGIN { printf "%.0f", s + a }')
          _stby_cnt=$((_stby_cnt + 1))
          _stby_avg=$(awk -v s="$_stby_sum" -v c="$_stby_cnt" 'BEGIN { printf "%.0f", s / c }')
          if [ "$_stby_cnt" -eq 1 ] || [ "$_abs_ma" -lt "$_stby_min" ]; then _stby_min=$_abs_ma; fi
          if [ "$_abs_ma" -gt "$_stby_max" ]; then _stby_max=$_abs_ma; fi
        fi
        if [ $((_now_epoch - _last_refire_epoch)) -ge 900 ]; then
          _last_refire_epoch=$_now_epoch
          doze_refire "$DEEPDOZE_MODE"
          if [ "${_bma:-0}" -le 0 ] 2>/dev/null; then
            _abs_ma=$(awk -v m="$_bma" 'BEGIN { if (m < 0) printf "%.0f", -m; else printf "%.0f", m }')
            _stby_sum=$(awk -v s="$_stby_sum" -v a="$_abs_ma" 'BEGIN { printf "%.0f", s + a }')
            _stby_cnt=$((_stby_cnt + 1))
            _stby_avg=$(awk -v s="$_stby_sum" -v c="$_stby_cnt" 'BEGIN { printf "%.0f", s / c }')
            if [ "$_stby_cnt" -eq 1 ] || [ "$_abs_ma" -lt "$_stby_min" ]; then _stby_min=$_abs_ma; fi
            if [ "$_abs_ma" -gt "$_stby_max" ]; then _stby_max=$_abs_ma; fi
          fi
          _idle_m=$(( (_now_epoch - _doze_entered_epoch) / 60 ))
          _last_evt="doze_refire_c${_doze_cycles}"
          rt_event "[doze_refire] cycle=${_doze_cycles} idle_min=${_idle_m} batt_pct=${_bpct}% batt_ma=${_bma}mA standby_avg=${_stby_avg}mA"
        fi
      fi
    else
      if [ "$_doze_state" = "DEEP" ]; then
        _dur=$((_now_epoch - _doze_entered_epoch))
        _drop=$((_doze_entered_pct - _bpct))
        _ds_ok=$(( $(read_suspend_count success) - _doze_susp_ok ))
        _ds_fl=$(( $(read_suspend_count fail) - _doze_susp_fl ))
        [ "$_ds_ok" -lt 0 ] && _ds_ok=0
        [ "$_ds_fl" -lt 0 ] && _ds_fl=0
        _top_wk=$(read_top_wakeup_source)
        doze_exit "$DEEPDOZE_MODE"
        _cur_zone="Z0"
        _new_zone=$(decide_thermal_zone "$THERMAL_PROFILE" "$_cur_zone" "$_vsk" "$_big" "$_batc")
        _cur_zone="$_new_zone"
        apply_zone_caps "$THERMAL_PROFILE" "$_cur_zone"
        _doze_state="ACTIVE"
        _screen_off_since=0
        _big_hot_streak=0
        _last_evt="doze_exit_${_dur}s_r${DOZE_RESTORED_CNT}"
        rt_event "[doze_exit] duration=${_dur}s mode=${DEEPDOZE_MODE} batt_drop=${_drop}% standby_ma_avg=${_stby_avg}mA susp_ok=+${_ds_ok} susp_fail=+${_ds_fl} top_wake=${_top_wk} restored=${DOZE_RESTORED_CNT} zone=${_cur_zone}"
      elif [ "$_doze_state" = "GRACE" ]; then
        _doze_state="ACTIVE"
        _screen_off_since=0
      fi
    fi

    # Dynamic GS101 Thermal Controller (runs while not locked in SOFF DeepDoze)
    if [ "$_doze_state" != "DEEP" ]; then
      _next_zone=$(decide_thermal_zone "$THERMAL_PROFILE" "$_cur_zone" "$_vsk" "$_big" "$_batc")
      _skin_zone=$(decide_thermal_zone "$THERMAL_PROFILE" "$_cur_zone" "$_vsk" "0" "$_batc")
      _cur_r=$(zone_rank "$_cur_zone")
      _nxt_r=$(zone_rank "$_next_zone")
      _skn_r=$(zone_rank "$_skin_zone")
      _big_deb="${CAVENTUS_GUARD_BIG_DEBOUNCE:-3}"
      is_uint "$_big_deb" || _big_deb=3
      if [ "$_nxt_r" -gt "$_cur_r" ] && [ "$_nxt_r" -gt "$_skn_r" ]; then
        _big_hot_streak=$((_big_hot_streak + 1))
        if [ "$_big_hot_streak" -lt "$_big_deb" ]; then
          _next_zone="$_skin_zone"
        fi
      else
        _big_hot_streak=0
      fi
      if [ "$_next_zone" != "$_cur_zone" ]; then
        _prev_zone="$_cur_zone"
        _cur_zone="$_next_zone"
        _big_hot_streak=0
        apply_zone_caps "$THERMAL_PROFILE" "$_cur_zone"
        _last_evt="tz_${_prev_zone}_${_cur_zone}_v${_vsk}"
        rt_event "[thermal_zone] ${_prev_zone}->${_cur_zone} profile=${THERMAL_PROFILE} vskin=${_vsk}C quiet=${_qc}C big=${_big}C batt=${_batc}C bg=${CUR_BG_UCLAMP} p6_lim=${CUR_P6_LIM_MHZ}MHz gpu_max=${CUR_GPU_MAX_MHZ}MHz"
      fi
    fi

    # 5-minute Sysfs Anti-Drift guard (skip during DEEP sleep to avoid unnecessary wakes)
    if [ "$_doze_state" != "DEEP" ] && [ $((_now_epoch - _last_heal_epoch)) -ge 300 ]; then
      _last_heal_epoch=$_now_epoch
      guard_heal_sysfs_drift
    fi

    _status_sig="${_scr_label}|${_cur_zone}|${_doze_state}|${_last_evt}"
    if [ "$_doze_state" != "DEEP" ] || [ "$_status_sig" != "$_last_status_sig" ] || [ $((_now_epoch - _last_status_epoch)) -ge 300 ]; then
      _last_status_epoch=$_now_epoch
      _last_status_sig="$_status_sig"
      write_guard_status "running" "$$" "$_started_ts" "$THERMAL_PROFILE" "$DEEPDOZE_MODE" \
        "$_scr_label" "$_cur_zone" "$_doze_state" "$_vsk" "$_qc" "$_big" "$_batc" "$_bma" "$_bpct" \
        "$_stby_avg" "$_stby_min" "$_stby_max" "$_doze_cycles" "$DOZE_RESTRICTED_CNT" \
        "$CUR_BG_UCLAMP" "$CUR_P6_LIM_MHZ" "$CUR_GPU_MAX_MHZ" "$_now_ts" "$_last_evt"
    fi

    if [ "$_doze_state" = "DEEP" ] && [ "${CAVENTUS_GUARD_DRY_RUN:-0}" != "1" ]; then
      sleep "$_doze_poll_s"
    else
      sleep "$_poll_s"
    fi
  done

  if [ "$_doze_state" = "DEEP" ] || [ -f "$DOZE_STATE_DIR/touched.pkgs" ]; then
    doze_exit "$DEEPDOZE_MODE"
  fi
  apply_zone_caps "off" "OFF"
  write_guard_status "stopped" "0" "$_started_ts" "$THERMAL_PROFILE" "$DEEPDOZE_MODE" \
    "on" "OFF" "ACTIVE" "0.0" "0.0" "0.0" "0.0" "0" "0" \
    "$_stby_avg" "$_stby_min" "$_stby_max" "$_doze_cycles" "0" \
    "$CUR_BG_UCLAMP" "$CUR_P6_LIM_MHZ" "$CUR_GPU_MAX_MHZ" \
    "$(date '+%H:%M:%S' 2>/dev/null || echo '-')" "${_last_evt:-stopped}"
  rm -f "$GUARD_PID_FILE" 2>/dev/null || true
}

cmd_start() {
  if guard_is_running; then
    _epid=$(read_first_line "$GUARD_PID_FILE")
    echo "ALREADY_RUNNING pid=$_epid"
    return 0
  fi
  guard_load_settings
  if [ "$THERMAL_PROFILE" = "off" ] && [ "$DEEPDOZE_MODE" = "off" ]; then
    echo "DISABLED_IN_CONFIG"
    return 0
  fi
  mkdir -p "$(dirname "$GUARD_PID_FILE")" "$DOZE_STATE_DIR" "$RT_DIR" 2>/dev/null || true
  rm -f "$GUARD_PID_FILE" 2>/dev/null || true
  if command -v setsid >/dev/null 2>&1; then
    setsid sh "$0" loop </dev/null >/dev/null 2>&1 &
  elif command -v nohup >/dev/null 2>&1; then
    nohup sh "$0" loop </dev/null >/dev/null 2>&1 &
  else
    sh "$0" loop </dev/null >/dev/null 2>&1 &
  fi
  _w=0
  while [ ! -s "$GUARD_PID_FILE" ] && [ "$_w" -lt 20 ]; do
    sleep 0.1 2>/dev/null || sleep 1
    _w=$((_w + 1))
  done
  _npid=$(read_first_line "$GUARD_PID_FILE")
  [ -z "$_npid" ] && _npid="$!"
  echo "STARTED pid=$_npid"
}

cmd_stop() {
  guard_load_settings
  if guard_is_running; then
    _spid=$(read_first_line "$GUARD_PID_FILE")
    kill "$_spid" 2>/dev/null || true
    _w=0
    while kill -0 "$_spid" 2>/dev/null && [ "$_w" -lt 15 ]; do
      sleep 0.1 2>/dev/null || sleep 1
      _w=$((_w + 1))
    done
    if kill -0 "$_spid" 2>/dev/null; then
      kill -9 "$_spid" 2>/dev/null || true
    fi
  fi
  if [ -f "$DOZE_STATE_DIR/touched.pkgs" ]; then
    doze_exit "$DEEPDOZE_MODE"
  fi
  apply_zone_caps "off" "OFF"
  rm -f "$GUARD_PID_FILE" 2>/dev/null || true
  write_guard_status "stopped" "0" "$(read_status_kv started '-')" "$THERMAL_PROFILE" "$DEEPDOZE_MODE" \
    "on" "OFF" "ACTIVE" "0.0" "0.0" "0.0" "0.0" "0" "0" \
    "$(read_status_kv standby_ma_avg 0)" "$(read_status_kv standby_ma_min 0)" "$(read_status_kv standby_ma_max 0)" \
    "$(read_status_kv doze_cycles 0)" "0" "512" "2507" "848" \
    "$(date '+%H:%M:%S' 2>/dev/null || echo '-')" "stopped"
  echo "STOPPED"
}

cmd_status() {
  guard_load_settings
  _state="stopped"
  _pid=0
  if guard_is_running; then
    _state="running"
    _pid=$(read_first_line "$GUARD_PID_FILE")
    is_uint "$_pid" || _pid=0
  fi
  _tp=$(read_status_kv thermal_profile "$THERMAL_PROFILE")
  _dm=$(read_status_kv doze_mode "$DEEPDOZE_MODE")
  _scr=$(read_status_kv screen "on")
  _tz=$(read_status_kv thermal_zone "OFF")
  _ds=$(read_status_kv doze_state "ACTIVE")
  _vsk=$(read_status_kv vskin_c "0.0")
  _qc=$(read_status_kv quiet_c "0.0")
  _bma=$(read_status_kv batt_ma "0")
  _bpct=$(read_status_kv batt_pct "0")
  _savg=$(read_status_kv standby_ma_avg "0")
  _smin=$(read_status_kv standby_ma_min "0")
  _smax=$(read_status_kv standby_ma_max "0")
  _dcyc=$(read_status_kv doze_cycles "0")
  _rcnt=$(read_status_kv restricted_cnt "0")
  _bgu=$(read_status_kv bg_uclamp "512")
  _p6l=$(read_status_kv p6_lim_mhz "2507")
  _gpul=$(read_status_kv gpu_max_mhz "848")
  _le=$(read_status_kv last_event "-" | tr '|' '/')
  printf '%s|%s|%s|%s|%s|%s|%s|%s|%s|%s|%s|%s|%s|%s|%s|%s|%s|%s|%s|%s\n' \
    "$_state" "$_pid" "$_tp" "$_dm" "$_scr" "$_tz" "$_ds" "$_vsk" "$_qc" \
    "$_bma" "$_bpct" "$_savg" "$_smin" "$_smax" "$_dcyc" "$_rcnt" "$_bgu" "$_p6l" "$_gpul" "$_le"
}

if [ "${CAVENTUS_SOURCE_ONLY:-0}" = "1" ]; then
  return 0 2>/dev/null || exit 0
fi

cmd="${1:-status}"
[ "$#" -gt 0 ] && shift

case "$cmd" in
  start)            cmd_start ;;
  stop|restore-and-stop) cmd_stop ;;
  status)           cmd_status ;;
  loop)             cmd_loop ;;
  eval-zone)        decide_thermal_zone "$@" ; echo "" ;;
  whitelist-list)   cmd_whitelist_list ;;
  whitelist-add)    cmd_whitelist_add "$@" ;;
  whitelist-remove) cmd_whitelist_remove "$@" ;;
  *)
    echo "Usage: $0 {start|stop|restore-and-stop|status|loop|eval-zone|whitelist-list|whitelist-add PKG|whitelist-remove PKG}" >&2
    exit 1
    ;;
esac
