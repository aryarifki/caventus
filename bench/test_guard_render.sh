#!/bin/sh
# Guard×Render integration test (dry-run, sandboxed state).
# Proves: with a render armed, the guard never enters DeepDoze/SOFF even when
# the screen is off; without a render it does.
set -u
REPO=/root/caventus
SB=/var/tmp/caventus-render/sandbox
rm -rf "$SB"
mkdir -p "$SB/realtime" "$SB/doze-state" "$SB/export"

# config: short doze grace so the test finishes fast; render auto off (we drive it by hand)
grep -v -E '^(RENDER_|DEEPDOZE_)' /mnt/data/adb/caventus/config.env > "$SB/config.env"
cat >> "$SB/config.env" <<'EOF'
DEEPDOZE_MODE=balanced
DEEPDOZE_GRACE_SEC=10
DEEPDOZE_SKIP_CHARGING=0
RENDER_ENABLED=1
RENDER_AUTO=0
RENDER_DETECT_INTERVAL_SEC=5
EOF

export CAVENTUS_GUARD_DRY_RUN=1
export CAVENTUS_GUARD_MOCK_SCREEN=off
export CAVENTUS_GUARD_POLL_SEC=1
export CAVENTUS_GUARD_PID_FILE="$SB/guard.pid"
export CAVENTUS_GUARD_STATUS_FILE="$SB/guard.status"
export CAVENTUS_DOZE_STATE_DIR="$SB/doze-state"
export CAVENTUS_RT_DIR="$SB/realtime"
export CAVENTUS_WHITELIST_FILE="$SB/doze-whitelist.txt"
export CAVENTUS_LOG_FILE="$SB/caventus.log"
export CAVENTUS_CONFIG_ENV="$SB/config.env"
export CAVENTUS_RENDER_BIN="$REPO/module/bin/caventus-render.sh"
export CAVENTUS_RENDER_STATUS_FILE="$SB/render.status"
export CAVENTUS_RENDER_STATE_FILE="$SB/render-state.env"
export CAVENTUS_RENDER_AUTO_FILE="$SB/render-auto.state"
export CAVENTUS_RENDER_PROBE_FILE="$SB/render-probe.tsv"
export CAVENTUS_NO_RUST=1

write_render_status() { # $1=state
  printf 'STATE=%s\nREASON=itest\nSTARTED=%s\nREMAINING_S=600\nZONE=Z1\nPROCS=2\nNAMES=node\nCPU_TARGET=2802/2253/1803\nGPU=762/510\nUCLAMP_MIN=384\nBATT=40.0\nVSKIN=39.0\nBIG=60.0\nSTEPS=0\nCHARGING=0\n' \
    "$1" "$(date +%s)" > "$SB/render.status"
}

run_case() { # $1=label
  : > "$SB/realtime/events.log"
  rm -f "$SB/guard.pid" "$SB/guard.status"
  : > "$SB/doze-state/touched.pkgs" 2>/dev/null
  : "$SB/doze-state/touched.pkgs"
  setsid sh "$REPO/module/bin/caventus-guard.sh" loop </dev/null >/dev/null 2>&1 &
  GPID=$!
  sleep 25
  ZONE=$(grep -m1 '^thermal_zone=' "$SB/guard.status" 2>/dev/null | cut -d= -f2)
  DOZE=$(grep -m1 '^doze_state=' "$SB/guard.status" 2>/dev/null | cut -d= -f2)
  ENT=$(grep -ac '\[doze_enter\]' "$SB/realtime/events.log" 2>/dev/null || true)
  ARMED=$(grep -ac 'render_armed' "$SB/realtime/events.log" 2>/dev/null || true)
  echo "[$1] zone=$ZONE doze=$DOZE doze_enter_count=${ENT:-0} render_armed_logs=${ARMED:-0}"
  if [ -f "$SB/guard.pid" ]; then
    kill "$(cat "$SB/guard.pid")" 2>/dev/null || true
  fi
  kill "$GPID" 2>/dev/null || true
  sleep 2
}

echo "=== CASE A: screen off, render not armed (expect zone=SOFF, doze=DEEP, doze_enter>=1) ==="
write_render_status off
run_case "A_no_render"

echo "=== CASE B: screen off, render armed (expect zone!=SOFF, doze_state=ACTIVE) ==="
write_render_status active
run_case "B_render_armed"

echo "=== events (B) ==="
grep -aE 'doze_enter|doze_exit|render_' "$SB/realtime/events.log" 2>/dev/null | tail -5 || true