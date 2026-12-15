#!/system/bin/sh
# Caventus cleanup script on module removal

MODDIR=${0%/*}
if [ -f "$MODDIR/bin/caventus-render.sh" ]; then
  sh "$MODDIR/bin/caventus-render.sh" stop --reason uninstall >/dev/null 2>&1 || true
fi
if [ -f "$MODDIR/bin/caventus-guard.sh" ]; then
  sh "$MODDIR/bin/caventus-guard.sh" restore-and-stop >/dev/null 2>&1 || true
fi
if [ -f "$MODDIR/bin/caventus-ghostgms.sh" ]; then
  sh "$MODDIR/bin/caventus-ghostgms.sh" restore >/dev/null 2>&1 || true
fi

PID_FILE="/data/adb/caventus/watchdog.pid"
DIAG_PID_FILE="/data/adb/caventus/diag-daemon.pid"
GUARD_PID_FILE="/data/adb/caventus/guard.pid"
for _pf in "$PID_FILE" "$DIAG_PID_FILE" "$GUARD_PID_FILE"; do
  if [ -f "$_pf" ]; then
    _pid=$(cat "$_pf" 2>/dev/null || true)
    case "$_pid" in
      ''|*[!0-9]*) ;;
      *) kill "$_pid" 2>/dev/null || true ;;
    esac
  fi
done

if command -v dumpsys >/dev/null 2>&1; then
  dumpsys deviceidle unforce >/dev/null 2>&1 || true
fi

rm -rf /data/adb/caventus
