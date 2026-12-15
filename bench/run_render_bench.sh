#!/bin/bash
# Caventus render benchmark runner (on-device, Droidspaces container).
#
# Runs the deterministic cpp3d renderer with 1..N workers, samples SoC state
# during the run, verifies per-chunk checksums against a cached reference, and
# appends one row per run to bench/results.tsv.
#
# Usage:
#   bench/run_render_bench.sh --workers 4 --tag before
#   bench/run_render_bench.sh --workers 1,4,6 --tag after --frames 48
#   bench/run_render_bench.sh --workers 4 --tag endurance --frames 480
#
# Conditions (start temp, charging, profile, screen, caps) are recorded with
# every row — a number without its conditions is treated as invalid.
set -u

HERE=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
BUILD_DIR="${CAVENTUS_BENCH_BUILD:-/var/tmp/caventus-render}"
BIN="$BUILD_DIR/cpp3d_render"
RESULTS="$HERE/results.tsv"
REF_CACHE="$BUILD_DIR/checksums.txt"
SRC="$HERE/cpp3d_render.cpp"

FRAMES=48
WIDTH=1024
HEIGHT=576
WORKERS_LIST="1"
TAG="run"
RUN_SECONDS=0

while [ $# -gt 0 ]; do
  case "$1" in
    --workers) WORKERS_LIST="$2"; shift 2 ;;
    --tag) TAG="$2"; shift 2 ;;
    --frames) FRAMES="$2"; shift 2 ;;
    --width) WIDTH="$2"; shift 2 ;;
    --height) HEIGHT="$2"; shift 2 ;;
    --seconds) RUN_SECONDS="$2"; shift 2 ;;
    -h|--help) sed -n '2,20p' "$0"; exit 0 ;;
    *) echo "unknown arg: $1" >&2; exit 2 ;;
  esac
done

mkdir -p "$BUILD_DIR"
if [ ! -x "$BIN" ] || [ "$SRC" -nt "$BIN" ]; then
  echo "[bench] building $BIN"
  ${CXX:-clang++} -O2 -std=c++17 -pthread -o "$BIN" "$SRC" || { echo "[bench] build failed" >&2; exit 1; }
fi

rd() { cat "$1" 2>/dev/null | tr -d '\n'; }
mhz() { local v; v=$(rd "$1"); case "$v" in ''|*[!0-9]*) echo 0 ;; *) echo $((v/1000)) ;; esac; }
tempc() { local v; v=$(rd "$1"); case "$v" in ''|*[!0-9-]*) echo "NA" ;; *) awk -v x="$v" 'BEGIN{printf "%.1f", x/1000}' ;; esac; }

TZ_BIG=/sys/class/thermal/thermal_zone9/temp          # BIG
TZ_G3D=/sys/class/thermal/thermal_zone12/temp         # G3D
TZ_BATT=/sys/class/thermal/thermal_zone20/temp        # battery
TZ_QUIET=/sys/class/thermal/thermal_zone17/temp       # quiet_therm
MALI=/sys/devices/platform/1c500000.mali

charging() {
  local s; s=$(rd /sys/class/power_supply/battery/status)
  case "$s" in Charging|Full) echo 1 ;; *) echo 0 ;; esac
}
screen_state() {
  local b; b=$(rd /sys/class/backlight/*/brightness)
  case "$b" in ''|*[!0-9]*) echo "NA" ;; 0) echo "off" ;; *) echo "on" ;; esac
}
caventus_profile() {
  local f=/mnt/data/adb/caventus/config.env
  [ -r "$f" ] || { echo "NA"; return; }
  grep -m1 '^THERMAL_PROFILE=' "$f" 2>/dev/null | cut -d= -f2 | tr -d '\n'
}
render_state() {
  local f="${CAVENTUS_RENDER_STATUS_FILE:-/mnt/data/adb/caventus/render.status}"
  [ -r "$f" ] || { echo "off"; return; }
  grep -m1 '^STATE=' "$f" 2>/dev/null | cut -d= -f2 | tr -d '\n'
}
oom_kills() { awk '/^oom_kill /{print $2}' /proc/vmstat 2>/dev/null; }
guard_live() {
  # effective vendor_sched caps that the guard currently holds
  echo "sys_umax=$(rd /proc/vendor_sched/groups/sys/uclamp_max),sys_umin=$(rd /proc/vendor_sched/groups/sys/uclamp_min),bg_umax=$(rd /proc/vendor_sched/groups/bg/uclamp_max),gpu_smax=$(mhz $MALI/scaling_max_freq),gpu_smin=$(mhz $MALI/scaling_min_freq)"
}

# Reference checksum: XOR is associative, so XOR of every worker's chunk
# checksum must equal the checksum of one process rendering all frames.
# Any skipped/duplicated frame changes the value -> silent work loss is caught.
ref_checksums() {
  if [ -s "$REF_CACHE" ] && grep -q "^#${WIDTH}x${HEIGHT}f${FRAMES} " "$REF_CACHE" 2>/dev/null; then
    return 0
  fi
  echo "[bench] computing reference checksum (${FRAMES} frames, 1 process/1 thread)"
  local out
  out=$("$BIN" --frames "$FRAMES" --width "$WIDTH" --height "$HEIGHT" --threads 1 --json)
  echo "#${WIDTH}x${HEIGHT}f${FRAMES} $(echo "$out" | sed -n 's/.*"checksum":"\([0-9a-f]*\)".*/\1/p')" > "$REF_CACHE"
  echo "$out"
}

# split FRAMES into W chunks (equal, remainder to the first chunks)
chunk_size() { awk -v f="$FRAMES" -v w="$1" -v i="$2" 'BEGIN{per=int(f/w); rem=f%w; c=per+(i<rem?1:0); printf "%d", c}'; }
chunk_start() { awk -v f="$FRAMES" -v w="$1" -v i="$2" 'BEGIN{per=int(f/w);rem=f%w;c=0;for(j=0;j<i;j++)c+=per+(j<rem?1:0);printf "%d",c}'; }

run_one() {
  local workers="$1"
  local stamp; stamp=$(date +%Y%m%d-%H%M%S)
  local csv="$BUILD_DIR/run-${TAG}-w${workers}-${stamp}.csv"
  local log="$BUILD_DIR/run-${TAG}-w${workers}-${stamp}.log"

  local t_big0; t_big0=$(tempc "$TZ_BIG")
  local t_g3d0; t_g3d0=$(tempc "$TZ_G3D")
  local t_batt0; t_batt0=$(tempc "$TZ_BATT")
  local chg0; chg0=$(charging)
  local scr0; scr0=$(screen_state)
  local prof0; prof0=$(caventus_profile)
  local rstate0; rstate0=$(render_state)
  local caps0; caps0=$(guard_live)
  local oom0; oom0=$(oom_kills)

  echo "ts,batt,big,g3d,quiet,p6,p4,p0,gpu,p6max,p4max,p0max,gpumax,load1" > "$csv"
  (
    while :; do
      printf '%s,%s,%s,%s,%s,%s,%s,%s,%s,%s,%s,%s,%s,%s\n' \
        "$(date +%s)" "$(tempc "$TZ_BATT")" "$(tempc "$TZ_BIG")" "$(tempc "$TZ_G3D")" "$(tempc "$TZ_QUIET")" \
        "$(mhz /sys/devices/system/cpu/cpufreq/policy6/scaling_cur_freq)" \
        "$(mhz /sys/devices/system/cpu/cpufreq/policy4/scaling_cur_freq)" \
        "$(mhz /sys/devices/system/cpu/cpufreq/policy0/scaling_cur_freq)" \
        "$(mhz $MALI/cur_freq)" \
        "$(mhz /sys/devices/system/cpu/cpufreq/policy6/scaling_max_freq)" \
        "$(mhz /sys/devices/system/cpu/cpufreq/policy4/scaling_max_freq)" \
        "$(mhz /sys/devices/system/cpu/cpufreq/policy0/scaling_max_freq)" \
        "$(mhz $MALI/scaling_max_freq)" \
        "$(cut -d' ' -f1 /proc/loadavg)" >> "$csv"
      sleep 1
    done
  ) & SAMPLER=$!

  local t0 t1 wall
  t0=$(date +%s.%N)
  : > "$log"
  if [ "$workers" -le 1 ]; then
    "$BIN" --frames "$FRAMES" --width "$WIDTH" --height "$HEIGHT" --threads 1 --json >> "$log" 2>>"$log"
  else
    local i=0 pids=""
    while [ "$i" -lt "$workers" ]; do
      local s n
      s=$(chunk_start "$workers" "$i"); n=$(chunk_size "$workers" "$i")
      if [ "$n" -gt 0 ]; then
        "$BIN" --frames "$FRAMES" --width "$WIDTH" --height "$HEIGHT" --chunk "$s" "$n" --threads 1 --json >> "$log" 2>>"$log" &
        pids="$pids $!"
      fi
      i=$((i + 1))
    done
    for p in $pids; do wait "$p" || echo "{\"error\":\"worker failed\"}" >> "$log"; done
  fi
  t1=$(date +%s.%N)
  sleep 1
  kill "$SAMPLER" 2>/dev/null; wait "$SAMPLER" 2>/dev/null

  wall=$(awk -v a="$t0" -v b="$t1" 'BEGIN{printf "%.2f", b-a}')
  local cpu_sum sec_sum frames_ok bad_checksum
  cpu_sum=$(grep -o '"cpu_sec":[0-9.]*' "$log" | cut -d: -f2 | awk '{s+=$1} END{printf "%.1f", s}')
  sec_sum=$(grep -o '"sec":[0-9.]*' "$log" | cut -d: -f2 | awk '{s+=$1} END{printf "%.1f", s}')
  frames_ok=$(grep -o '"frames":[0-9]*' "$log" | cut -d: -f2 | awk '{s+=$1} END{printf "%d", s}')

  bad_checksum=0
  if [ -s "$REF_CACHE" ]; then
    local ref got_xor
    ref=$(awk '/^#/{print $2; exit}' "$REF_CACHE")
    got_xor=$(grep -o '"checksum":"[0-9a-f]*"' "$log" | sed 's/.*:"//;s/"//' | \
      python3 -c 'import sys
x = 0
for line in sys.stdin:
    line = line.strip()
    if line:
        x ^= int(line, 16)
sys.stdout.write("%016x" % x)')
    if [ -n "$ref" ] && [ -n "$got_xor" ] && [ "$got_xor" != "$ref" ]; then bad_checksum=1; fi
    if [ -z "$got_xor" ]; then bad_checksum=2; fi
  fi

  local oom1; oom1=$(oom_kills)
  local t_big1 t_g3d1 t_batt1
  t_big1=$(tempc "$TZ_BIG"); t_g3d1=$(tempc "$TZ_G3D"); t_batt1=$(tempc "$TZ_BATT")

  # note: the reference cache is chunked at 8 frames; chunk sizes that differ are
  # reported as "ref-partial" rather than a failure.
  local max_big max_batt max_g3d min_p6 max_p6 min_gpu max_gpu
  max_big=$(awk -F, 'NR>1{if($3+0>m)m=$3+0} END{printf "%.1f", m}' "$csv")
  max_batt=$(awk -F, 'NR>1{if($2+0>m)m=$2+0} END{printf "%.1f", m}' "$csv")
  max_g3d=$(awk -F, 'NR>1{if($4+0>m)m=$4+0} END{printf "%.1f", m}' "$csv")
  min_p6=$(awk -F, 'NR>1&&$6+0>0{if(m==0||$6+0<m)m=$6+0} END{print m+0}' "$csv")
  max_p6=$(awk -F, 'NR>1{if($6+0>m)m=$6+0} END{print m+0}' "$csv")
  min_gpu=$(awk -F, 'NR>1&&$9+0>0{if(m==0||$9+0<m)m=$9+0} END{print m+0}' "$csv")
  max_gpu=$(awk -F, 'NR>1{if($9+0>m)m=$9+0} END{print m+0}' "$csv")

  if [ ! -s "$RESULTS" ]; then
    printf 'tag\tdate\tworkers\tframes\twall_s\tsec_per_frame\tcpu_s\tcpu_per_wall\tframes_ok\tchecksum_bad\toom_delta\tcharg\tscreen\tprofile\trender_state\tt_batt0\tt_batt1\tbig0\tbig_max\tg3d0\tg3d_max\tp6_min\tp6_max\tgpu_min\tgpu_max\tcaps0\tcsv\n' >> "$RESULTS"
  fi
  printf '%s\t%s\t%s\t%s\t%s\t%.3f\t%s\t%.2f\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' \
    "$TAG" "$(date +%Y-%m-%dT%H:%M:%S)" "$workers" "$FRAMES" "$wall" \
    "$(awk -v w="$wall" -v f="$FRAMES" 'BEGIN{printf (f>0? w/f:0)}')" \
    "$cpu_sum" "$(awk -v c="$cpu_sum" -v w="$wall" 'BEGIN{printf (w>0? c/w:0)}')" \
    "$frames_ok" "$bad_checksum" "$(( ${oom1:-0} - ${oom0:-0} ))" \
    "$chg0" "$scr0" "$prof0" "$rstate0" "$t_batt0" "$t_batt1" "$t_big0" "$max_big" "$t_g3d0" "$max_g3d" \
    "$min_p6" "$max_p6" "$min_gpu" "$max_gpu" "$caps0" "$csv" >> "$RESULTS"

  echo "[bench] tag=$TAG workers=$workers wall=${wall}s frames=$frames_ok checksum_bad=$bad_checksum oom_delta=$(( ${oom1:-0} - ${oom0:-0} )) batt=${t_batt0}->${t_batt1} big=${t_big0}->${max_big} p6=${min_p6}-${max_p6}MHz gpu=${min_gpu}-${max_gpu}MHz render=$rstate0"
  echo "[bench] row appended to $RESULTS"
}

ref_checksums

if [ -n "${RUN_SECONDS:-0}" ] && [ "$RUN_SECONDS" -gt 0 ]; then
  end=$(( $(date +%s) + RUN_SECONDS ))
  while [ "$(date +%s)" -lt "$end" ]; do run_one "${WORKERS_LIST%%,*}"; done
else
  IFS=,; for w in $WORKERS_LIST; do IFS=' '; run_one "$w"; done
fi