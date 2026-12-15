#!/bin/sh
# Dump every node Render Mode touches (plus the guard's zone caps) as a
# stable, diffable snapshot. Used to prove exact rollback:
#
#   bench/node_state.sh > /var/tmp/caventus-render/before.tsv
#   caventus-bin render start --minutes 5
#   bench/node_state.sh > /var/tmp/caventus-render/active.tsv
#   caventus-bin render stop
#   bench/node_state.sh > /var/tmp/caventus-render/after.tsv
#   diff before.tsv after.tsv      # must be empty
#
# Read-only: never writes any node.
CPU=/sys/devices/system/cpu/cpufreq
MALI=/sys/devices/platform/1c500000.mali
VS=/proc/vendor_sched/groups

rd() { v=$(cat "$1" 2>/dev/null | tr -d '\n'); [ -n "$v" ] && echo "$v" || echo "NA"; }

for p in policy0 policy4 policy6; do
  echo "cpu.$p.scaling_max_freq	$(rd $CPU/$p/scaling_max_freq)"
  echo "cpu.$p.scaling_min_freq	$(rd $CPU/$p/scaling_min_freq)"
  echo "cpu.$p.limit_frequency	$(rd $CPU/$p/sched_pixel/limit_frequency)"
  echo "cpu.$p.cur_freq	$(rd $CPU/$p/scaling_cur_freq)"
done
echo "mali.scaling_max_freq	$(rd $MALI/scaling_max_freq)"
echo "mali.scaling_min_freq	$(rd $MALI/scaling_min_freq)"
echo "mali.hint_min_freq	$(rd $MALI/hint_min_freq)"
echo "mali.hint_max_freq	$(rd $MALI/hint_max_freq)"
echo "mali.cur_freq	$(rd $MALI/cur_freq)"
echo "mali.power_policy	$(rd $MALI/power_policy)"
for g in sys sys_bg bg ta fg dex2oat ota cam sf rt; do
  echo "vs.$g.uclamp_min	$(rd $VS/$g/uclamp_min)"
  echo "vs.$g.uclamp_max	$(rd $VS/$g/uclamp_max)"
done
echo "vs.thermal_cap_margin	$(rd /proc/vendor_sched/thermal_cap_margin)"
echo "vs.latency_ns	$(rd /proc/vendor_sched/latency_ns)"
echo "vm.swappiness	$(rd /proc/sys/vm/swappiness)"
echo "vm.watermark_scale_factor	$(rd /proc/sys/vm/watermark_scale_factor)"
echo "cgroup.memory.low	$(rd /sys/fs/cgroup/memory.low)"
echo "cgroup.memory.max	$(rd /sys/fs/cgroup/memory.max)"
echo "cgroup.memory.swap.max	$(rd /sys/fs/cgroup/memory.swap.max)"
echo "diag.interval_env	$(grep -m1 '^DIAG_DAEMON_INTERVAL_SEC=' /mnt/data/adb/caventus/config.env 2>/dev/null | cut -d= -f2 || echo NA)"
RS="${CAVENTUS_RENDER_STATUS_FILE:-/mnt/data/adb/caventus/render.status}"
echo "render.state	$(grep -m1 '^STATE=' "$RS" 2>/dev/null | cut -d= -f2 || echo off)"
echo "thermal.zone	$(for z in /sys/class/thermal/thermal_zone9 /sys/class/thermal/thermal_zone12 /sys/class/thermal/thermal_zone20; do printf '%s ' "$(rd $z/temp)"; done)"
echo "cool.cpu2	$(rd /sys/class/thermal/cooling_device13/cur_state)"
echo "cool.gpu	$(rd /sys/class/thermal/cooling_device22/cur_state)"