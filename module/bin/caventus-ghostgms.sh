#!/system/bin/sh
# Caventus GhostGMS Legacy 1.3 (overlay-free) & dedicated logger for Pixel 6 (oriole)

PATH="/system/bin:/system/xbin:/vendor/bin:/data/adb/ksu/bin:$PATH"
export PATH

CONFIG_ENV="${CAVENTUS_CONFIG_ENV:-/data/adb/caventus/config.env}"
GHOSTGMS_LOG="${CAVENTUS_GHOSTGMS_LOG:-/data/adb/caventus/ghostgms.log}"
GHOSTGMS_STATE="${CAVENTUS_GHOSTGMS_STATE:-/data/adb/caventus/ghostgms.state}"
GHOSTGMS_DISABLED_LIST="${CAVENTUS_GHOSTGMS_DISABLED_LIST:-/data/adb/caventus/ghostgms.disabled}"
RT_DIR="${CAVENTUS_RT_DIR:-/data/adb/caventus/realtime}"
RT_EVENTS="$RT_DIR/events.log"
CAVENTUS_GHOSTGMS_DRY_RUN="${CAVENTUS_GHOSTGMS_DRY_RUN:-0}"

is_uint() {
  case "$1" in
    ''|*[!0-9]*) return 1 ;;
    *) return 0 ;;
  esac
}

gg_file_bytes() {
  [ -r "$1" ] || { printf '0'; return 0; }
  _b=$(wc -c < "$1" 2>/dev/null | tr -d ' ')
  is_uint "$_b" && printf '%s' "$_b" || printf '0'
}

gg_rotate_log() {
  _sz=$(gg_file_bytes "$GHOSTGMS_LOG")
  if [ "$_sz" -gt 524288 ]; then
    mv -f "$GHOSTGMS_LOG" "${GHOSTGMS_LOG}.prev" 2>/dev/null || true
    : > "$GHOSTGMS_LOG"
  fi
}

gg_log() {
  mkdir -p "$(dirname "$GHOSTGMS_LOG")" 2>/dev/null || true
  _ts=$(date '+%Y-%m-%d %H:%M:%S' 2>/dev/null || echo "ghostgms")
  printf '[%s] %s\n' "$_ts" "$*" >> "$GHOSTGMS_LOG" 2>/dev/null || true
}

gg_rt_event() {
  mkdir -p "$RT_DIR" 2>/dev/null || true
  _ets=$(date '+%Y-%m-%d %H:%M:%S' 2>/dev/null || echo "unknown")
  printf '[%s] [ghostgms] %s\n' "$_ets" "$*" >> "$RT_EVENTS" 2>/dev/null || true
}

gg_read_state_kv() {
  _k="$1"; _def="$2"
  if [ -r "$GHOSTGMS_STATE" ]; then
    while IFS='=' read -r _sk _sv || [ -n "$_sk" ]; do
      if [ "$_sk" = "$_k" ] && [ -n "$_sv" ]; then
        printf '%s' "$_sv"
        return 0
      fi
    done < "$GHOSTGMS_STATE"
  fi
  printf '%s' "$_def"
}

gg_write_state() {
  mkdir -p "$(dirname "$GHOSTGMS_STATE")" 2>/dev/null || true
  _st_tmp="${GHOSTGMS_STATE}.tmp.$$"
  cat <<EOF > "$_st_tmp"
mode=$1
disabled_cnt=$2
failed_cnt=$3
total_cnt=$4
applied_ts=$5
last_action=$6
elapsed_s=$7
EOF
  mv -f "$_st_tmp" "$GHOSTGMS_STATE" 2>/dev/null || true
}

gg_read_cfg_mode() {
  _m="safe"
  if [ -r "$CONFIG_ENV" ]; then
    while IFS='=' read -r _ck _cv || [ -n "$_ck" ]; do
      if [ "$_ck" = "GHOSTGMS_MODE" ]; then
        case "$_cv" in
          off|safe|aggressive) _m="$_cv" ;;
        esac
      fi
    done < "$CONFIG_ENV"
  fi
  printf '%s' "$_m"
}

list_safe_components() {
  cat <<'EOF'
com.android.vending/com.google.android.fisnky.instantapps.InstantAppsLoggingService
com.google.android.gms/.instantapps.service.InstantAppsService
com.google.android.gms/com.google.android.finsky.instantapps.InstantAppsLoggingService
com.google.android.apps.work.clouddpc/.base.policy.services.ReportingPartialCollectionJobService
com.google.android.apps.work.clouddpc/.base.policy.services.StatusReportJobService
com.google.android.apps.work.clouddpc/.vanilla.bugreport.jobs.RemoteBugReportJobService
com.google.android.gms/.ads.AdRequestBrokerService
com.google.android.gms/.ads.cache.CacheBrokerService
com.google.android.gms/.ads.config.FlagsReceiver
com.google.android.gms/.ads.identifier.service.AdvertisingIdNotificationService
com.google.android.gms/.ads.identifier.service.AdvertisingIdService
com.google.android.gms/.ads.jams.NegotiationService
com.google.android.gms/.ads.measurement.GmpConversionTrackingBrokerService
com.google.android.gms/.ads.social.GcmSchedulerWakeupService
com.google.android.gms/.adsidentity.service.AdServicesExtDataStorageService
com.google.android.gms/.analytics.AnalyticsReceiver
com.google.android.gms/.analytics.AnalyticsService
com.google.android.gms/.analytics.AnalyticsTaskService
com.google.android.gms/.analytics.internal.PlayLogReportingService
com.google.android.gms/.analytics.service.AnalyticsService
com.google.android.gms/.auth.trustagent.ActiveUnlockTrustAgent
com.google.android.gms/.auth.trustagent.GoogleTrustAgent
com.google.android.gms/.backup.component.FullBackupJobLoggerService
com.google.android.gms/.backup.stats.BackupStatsService
com.google.android.gms/.checkin.EventLogService
com.google.android.gms/.chimera.container.logger.ExternalDebugLoggerService
com.google.android.gms/.common.appdoctor.LocalAppDoctorReceiver
com.google.android.gms/.common.stats.GmsCoreStatsService
com.google.android.gms/.common.stats.StatsUploadService
com.google.android.gms/.feedback.LegacyBugReportService
com.google.android.gms/.feedback.OfflineReportSendTaskService
com.google.android.gms/.googlehelp.metrics.ReportBatchedMetricsGcmTaskService
com.google.android.gms/.location.reporting.service.GcmBroadcastReceiver
com.google.android.gms/.magictether.logging.DailyMetricsLoggerService
com.google.android.gms/.measurement.AppMeasurementJobService
com.google.android.gms/.measurement.AppMeasurementReceiver
com.google.android.gms/.measurement.AppMeasurementService
com.google.android.gms/.measurement.PackageMeasurementReceiver
com.google.android.gms/.romanesco.ContactsLoggerUploadService
com.google.android.gms/.stats.PlatformStatsCollectorService
com.google.android.gms/.stats.eastworld.EastworldService
com.google.android.gms/.stats.service.DropBoxEntryAddedReceiver
com.google.android.gms/.stats.service.DropBoxEntryAddedService
com.google.android.gms/.tron.AlarmReceiver
com.google.android.gms/.tron.CollectionService
com.google.android.gms/.udc.gcm.GcmBroadcastReceiver
com.google.android.gms/.usagereporting.service.UsageReportingIntentService
com.google.android.gms/com.google.android.gms.mdm.receivers.MdmDeviceAdminReceiver
EOF
}

list_aggressive_extra_components() {
  cat <<'EOF'
com.google.android.gms/com.google.android.gms.nearby.mediums.nearfieldcommunication.NfcAdvertisingService
com.google.android.gms/com.google.android.gms.checkin.CheckinApiService
com.google.android.gms/com.google.android.gms.checkin.CheckinService
com.google.android.gms/com.google.android.gms.common.config.PhenotypeCheckinService
com.google.android.gms/com.google.android.gms.feedback.FeedbackAsyncService
com.google.android.gms/com.google.android.gms.locationsharingreporter.service.reporting.periodic.PeriodicReporterMonitoringService
com.google.android.gms/com.google.android.location.reporting.service.ReportingAndroidService
com.google.android.gms/com.google.android.location.reporting.service.ReportingSyncService
com.google.android.gms/com.google.android.gms.common.stats.net.NetworkReportService
com.google.android.gms/com.google.android.gms.presencemanager.service.PresenceManagerPresenceReportService
com.google.android.gms/com.google.android.gms.cast.media.CastMediaRoute2ProviderService
com.google.android.gms/com.google.android.gms.cast.media.CastMediaRoute2ProviderService_Isolated
com.google.android.gms/com.google.android.gms.cast.media.CastMediaRoute2ProviderService_Persistent
com.google.android.gms/com.google.android.gms.cast.media.CastMediaRouteProviderService
com.google.android.gms/com.google.android.gms.cast.media.CastMediaRouteProviderService_Isolated
com.google.android.gms/com.google.android.gms.cast.media.CastMediaRouteProviderService_Persistent
com.google.android.gms/com.google.android.gms.cast.media.CastRemoteDisplayProviderService
com.google.android.gms/com.google.android.gms.cast.media.CastRemoteDisplayProviderService_Isolated
com.google.android.gms/com.google.android.gms.cast.media.CastRemoteDisplayProviderService_Persistent
com.google.android.gms/com.google.android.gms.cast.service.CastPersistentService_Persistent
com.google.android.gms/com.google.android.gms.cast.service.CastSocketMultiplexerLifeCycleService
com.google.android.gms/com.google.android.gms.cast.service.CastSocketMultiplexerLifeCycleService_Isolated
com.google.android.gms/com.google.android.gms.cast.service.CastSocketMultiplexerLifeCycleService_Persistent
com.google.android.gms/com.google.android.gms.chimera.CastPersistentBoundBrokerService
com.google.android.gms/com.google.android.gms.nearby.messages.debug.DebugPokeService
com.google.android.gms/com.google.android.gms.clearcut.debug.ClearcutDebugDumpService
com.google.android.gms/com.google.firebase.components.ComponentDiscoveryService
com.google.android.gms/com.google.android.gms.nearby.discovery.service.DiscoveryService
com.google.android.gms/com.google.mlkit.common.internal.MlKitComponentDiscoveryService
com.google.android.gms/com.google.android.gms.geotimezone.GeoTimeZoneService
com.google.android.gms/com.google.android.gms.location.geocode.GeocodeService
com.google.android.gms/com.google.android.gms.chimera.PersistentApiService_AuthAccountIsolated
com.google.android.gms/com.google.android.gms.chimera.PersistentIntentOperationService_AuthAccountIsolated
com.google.android.gms/com.google.android.gms.auth.folsom.service.FolsomPublicKeyUpdateService
com.google.android.gms/com.google.android.gms.fonts.update.UpdateSchedulerService
com.google.android.gms/com.google.android.gms.icing.proxy.IcingInternalCorporaUpdateService
com.google.android.gms/com.google.android.gms.instantapps.routing.DomainFilterUpdateService
com.google.android.gms/com.google.android.gms.mobiledataplan.service.PeriodicUpdaterService
com.google.android.gms/com.google.android.gms.phenotype.service.sync.PackageUpdateTaskService
com.google.android.gms/com.google.android.gms.update.SystemUpdateGcmTaskService
com.google.android.gms/com.google.android.gms.update.SystemUpdateService
com.google.android.gms/com.google.android.gms.update.UpdateFromSdCardService
com.google.android.gms/com.google.android.gms.backup.wear.BackupSettingsListenerService
com.google.android.gms/com.google.android.gms.dck.service.DckWearableListenerService
com.google.android.gms/com.google.android.gms.fitness.service.wearable.WearableSyncAccountService
com.google.android.gms/com.google.android.gms.fitness.service.wearable.WearableSyncConfigService
com.google.android.gms/com.google.android.gms.fitness.service.wearable.WearableSyncConnectionService
com.google.android.gms/com.google.android.gms.fitness.service.wearable.WearableSyncMessageService
com.google.android.gms/com.google.android.gms.fitness.wearables.WearableSyncService
com.google.android.gms/com.google.android.gms.wearable.service.WearableControlService
com.google.android.gms/com.google.android.gms.wearable.service.WearableService
com.google.android.gms/com.google.android.gms.nearby.fastpair.service.WearableDataListenerService
com.google.android.gms/com.google.android.location.wearable.WearableLocationService
com.google.android.gms/com.google.android.location.fused.wearable.GmsWearableListenerService
com.google.android.gms/com.google.android.gms.mdm.services.MdmPhoneWearableListenerService
com.google.android.gms/com.google.android.gms.tapandpay.wear.WearProxyService
com.google.android.gms/com.google.android.gms.trustagent.api.bridge.TrustAgentBridgeService
com.google.android.gms/com.google.android.gms.trustagent.api.state.TrustAgentState
com.google.android.gms/com.google.android.gms.enpromo.PromoInternalPersistentService
com.google.android.gms/com.google.android.gms.enpromo.PromoInternalService
com.google.android.gms/com.google.android.gms.thunderbird.EmergencyLocationService
com.google.android.gms/com.google.android.gms.thunderbird.EmergencyPersistentService
com.google.android.gms/com.google.android.gms.kids.chimera.KidsServiceProxy
com.google.android.gms/com.google.android.gms.personalsafety.service.PersonalSafetyService
com.google.android.gms/com.google.android.gms.fitness.cache.DataUpdateListenerCacheService
com.google.android.gms/com.google.android.gms.fitness.service.ble.FitBleBroker
com.google.android.gms/com.google.android.gms.fitness.service.config.FitConfigBroker
com.google.android.gms/com.google.android.gms.fitness.service.goals.FitGoalsBroker
com.google.android.gms/com.google.android.gms.fitness.service.history.FitHistoryBroker
com.google.android.gms/com.google.android.gms.fitness.service.internal.FitInternalBroker
com.google.android.gms/com.google.android.gms.fitness.service.proxy.FitProxyBroker
com.google.android.gms/com.google.android.gms.fitness.service.recording.FitRecordingBroker
com.google.android.gms/com.google.android.gms.fitness.service.sensors.FitSensorsBroker
com.google.android.gms/com.google.android.gms.fitness.service.sessions.FitSessionsBroker
com.google.android.gms/com.google.android.gms.fitness.sensors.sample.CollectSensorService
com.google.android.gms/com.google.android.gms.fitness.sync.FitnessSyncAdapterService
com.google.android.gms/com.google.android.gms.fitness.sync.SyncGcmTaskService
com.google.android.gms/com.google.android.gms.nearby.bootstrap.service.NearbyBootstrapService
com.google.android.gms/com.google.android.gms.nearby.connection.service.NearbyConnectionsAndroidService
com.google.android.gms/com.google.location.nearby.direct.service.NearbyDirectService
com.google.android.gms/com.google.android.gms.nearby.messages.service.NearbyMessagesService
com.google.android.gms/com.google.android.gms.security.safebrowsing.SafeBrowsingUpdateTaskService
com.google.android.gms/com.google.android.gms.security.verifier.ApkUploadService
com.google.android.gms/com.google.android.gms.security.verifier.InternalApkUploadService
com.google.android.gms/com.google.android.gms.security.snet.SnetIdleTaskService
com.google.android.gms/com.google.android.gms.security.snet.SnetNormalTaskService
com.google.android.gms/com.google.android.gms.security.snet.SnetService
com.google.android.gms/com.google.android.gms.tapandpay.security.StorageKeyCacheService
com.google.android.gms/com.google.android.gms.droidguard.DroidGuardGcmTaskService
com.google.android.gms/com.google.android.gms.pay.security.storagekey.service.StorageKeyCacheService
com.google.android.gms/com.google.android.gms.tapandpay.gcmtask.TapAndPayGcmTaskService
com.google.android.gms/com.google.android.gms.tapandpay.globalactions.QuickAccessWalletService
com.google.android.gms/com.google.android.gms.tapandpay.globalactions.WalletQuickAccessWalletService
com.google.android.gms/com.google.android.gms.pay.gcmtask.PayGcmTaskService
com.google.android.gms/com.google.android.gms.pay.hce.service.PayHceService
com.google.android.gms/com.google.android.gms.pay.notifications.PayNotificationService
com.google.android.gms/com.google.android.gms.wallet.service.PaymentService
com.google.android.gms/com.google.android.gms.wallet.service.WalletGcmTaskService
com.google.android.gms/com.google.android.gms.games.chimera.GamesSignInIntentServiceProxy
com.google.android.gms/com.google.android.gms.games.chimera.GamesSyncServiceNotificationProxy
com.google.android.gms/com.google.android.gms.games.chimera.GamesUploadServiceProxy
com.google.android.gms/com.google.android.gms.gp.gameservice.GameService
com.google.android.gms/com.google.android.gms.gp.gameservice.GameSessionService
com.google.android.gms/com.google.android.gms.chimera.GmsApiServiceNoInstantApps
com.google.android.gms/com.google.android.gms.chimera.PersistentApiServiceNoInstantApps
com.google.android.gms/com.google.android.gms.chimera.UiApiServiceNoInstantApps
EOF
}

list_components_for_mode() {
  case "${1:-safe}" in
    safe)
      list_safe_components
      ;;
    aggressive)
      list_safe_components
      list_aggressive_extra_components
      ;;
    *)
      return 1
      ;;
  esac
}

cmd_list_components() {
  _m="${1:-aggressive}"
  list_components_for_mode "$_m"
}

cmd_restore() {
  _t0=$(date +%s 2>/dev/null || echo 0)
  gg_rotate_log
  _ok=0; _fail=0; _tot=0
  _src_list=""
  if [ -s "$GHOSTGMS_DISABLED_LIST" ]; then
    _src_list=$(cat "$GHOSTGMS_DISABLED_LIST" 2>/dev/null || true)
  else
    _src_list=$(list_components_for_mode aggressive)
  fi

  gg_log "action=restore dry_run=$CAVENTUS_GHOSTGMS_DRY_RUN"
  for _comp in $_src_list; do
    [ -n "$_comp" ] || continue
    _tot=$((_tot + 1))
    if [ "$CAVENTUS_GHOSTGMS_DRY_RUN" = "1" ]; then
      _ok=$((_ok + 1))
    elif command -v pm >/dev/null 2>&1; then
      if pm enable "$_comp" </dev/null >/dev/null 2>&1; then
        _ok=$((_ok + 1))
      else
        _fail=$((_fail + 1))
        gg_log "[fail] enable $_comp"
      fi
    else
      _fail=$((_fail + 1))
    fi
  done

  rm -f "$GHOSTGMS_DISABLED_LIST" 2>/dev/null || true
  _t1=$(date +%s 2>/dev/null || echo 0)
  _el=$((_t1 - _t0)); [ "$_el" -lt 0 ] && _el=0
  _now=$(date '+%Y-%m-%d %H:%M:%S' 2>/dev/null || echo "unknown")
  gg_write_state "off" "0" "$_fail" "$_tot" "$_now" "restore" "$_el"
  gg_log "RESTORED enabled=$_ok failed=$_fail total=$_tot elapsed=${_el}s"
  gg_rt_event "RESTORED enabled=$_ok failed=$_fail total=$_tot elapsed=${_el}s"
  echo "RESTORED enabled=$_ok failed=$_fail total=$_tot elapsed=${_el}s"
}

cmd_apply() {
  _mode="${1:-}"
  [ -n "$_mode" ] || _mode=$(gg_read_cfg_mode)
  case "$_mode" in
    off)
      cmd_restore
      return $?
      ;;
    safe|aggressive) ;;
    *)
      echo "Invalid GhostGMS mode: $_mode (expected off|safe|aggressive)" >&2
      return 1
      ;;
  esac

  _t0=$(date +%s 2>/dev/null || echo 0)
  gg_rotate_log
  mkdir -p "$(dirname "$GHOSTGMS_DISABLED_LIST")" 2>/dev/null || true

  _target_list=$(list_components_for_mode "$_mode")
  _target_file="${GHOSTGMS_DISABLED_LIST}.target.$$"
  printf '%s\n' "$_target_list" > "$_target_file"

  if [ -s "$GHOSTGMS_DISABLED_LIST" ] && [ "$_mode" = "safe" ]; then
    _re_ok=0
    while IFS= read -r _prev || [ -n "$_prev" ]; do
      [ -n "$_prev" ] || continue
      if ! grep -qxF "$_prev" "$_target_file" 2>/dev/null; then
        if [ "$CAVENTUS_GHOSTGMS_DRY_RUN" != "1" ] && command -v pm >/dev/null 2>&1; then
          pm enable "$_prev" </dev/null >/dev/null 2>&1 || true
        fi
        _re_ok=$((_re_ok + 1))
      fi
    done < "$GHOSTGMS_DISABLED_LIST"
    [ "$_re_ok" -gt 0 ] && gg_log "downgrade_reenabled=$_re_ok (aggressive->safe)"
  fi
  rm -f "$_target_file" 2>/dev/null || true

  gg_log "action=apply mode=$_mode dry_run=$CAVENTUS_GHOSTGMS_DRY_RUN"
  _new_list="${GHOSTGMS_DISABLED_LIST}.tmp.$$"
  : > "$_new_list"
  _ok=0; _fail=0; _tot=0

  for _comp in $_target_list; do
    [ -n "$_comp" ] || continue
    _tot=$((_tot + 1))
    if [ "$CAVENTUS_GHOSTGMS_DRY_RUN" = "1" ]; then
      _ok=$((_ok + 1))
      printf '%s\n' "$_comp" >> "$_new_list"
    elif command -v pm >/dev/null 2>&1; then
      if pm disable "$_comp" </dev/null >/dev/null 2>&1; then
        _ok=$((_ok + 1))
        printf '%s\n' "$_comp" >> "$_new_list"
      else
        _fail=$((_fail + 1))
        gg_log "[fail] disable $_comp"
      fi
    else
      _fail=$((_fail + 1))
    fi
  done

  mv -f "$_new_list" "$GHOSTGMS_DISABLED_LIST" 2>/dev/null || true
  _t1=$(date +%s 2>/dev/null || echo 0)
  _el=$((_t1 - _t0)); [ "$_el" -lt 0 ] && _el=0
  _now=$(date '+%Y-%m-%d %H:%M:%S' 2>/dev/null || echo "unknown")
  gg_write_state "$_mode" "$_ok" "$_fail" "$_tot" "$_now" "apply_$_mode" "$_el"
  gg_log "APPLIED mode=$_mode disabled=$_ok failed=$_fail total=$_tot elapsed=${_el}s"
  gg_rt_event "APPLIED mode=$_mode disabled=$_ok failed=$_fail total=$_tot elapsed=${_el}s"
  echo "APPLIED mode=$_mode disabled=$_ok failed=$_fail total=$_tot elapsed=${_el}s"
}

cmd_toggle() {
  _cur=$(gg_read_state_kv mode off)
  case "$_cur" in
    safe)       cmd_apply aggressive ;;
    aggressive) cmd_apply safe ;;
    *)          cmd_apply safe ;;
  esac
}

cmd_status() {
  _m=$(gg_read_state_kv mode off)
  _d=$(gg_read_state_kv disabled_cnt 0)
  _f=$(gg_read_state_kv failed_cnt 0)
  _t=$(gg_read_state_kv total_cnt 0)
  _ts=$(gg_read_state_kv applied_ts never)
  _la=$(gg_read_state_kv last_action none)
  printf '%s|%s|%s|%s|%s|%s\n' "$_m" "$_d" "$_f" "$_t" "$_ts" "$_la"
}

cmd_logs() {
  _n="${1:-100}"
  is_uint "$_n" || _n=100
  if [ -f "$GHOSTGMS_LOG" ]; then
    tail -n "$_n" "$GHOSTGMS_LOG"
  else
    echo "No GhostGMS logs yet at $GHOSTGMS_LOG"
  fi
}

cmd_clear_logs() {
  mkdir -p "$(dirname "$GHOSTGMS_LOG")" 2>/dev/null || true
  : > "$GHOSTGMS_LOG"
  rm -f "${GHOSTGMS_LOG}.prev" 2>/dev/null || true
  gg_log "GhostGMS logs cleared."
  echo "GhostGMS logs cleared."
}

cmd_clean() {
  _t0=$(date +%s 2>/dev/null || echo 0)
  gg_rotate_log
  _anr_cnt=0; _thm_cnt=0
  if [ "$CAVENTUS_GHOSTGMS_DRY_RUN" != "1" ]; then
    if [ -d /data/anr ]; then
      _anr_cnt=$(find /data/anr -mindepth 1 -maxdepth 1 2>/dev/null | wc -l | tr -d ' ')
      rm -rf /data/anr/* 2>/dev/null || true
    fi
    for _td in /data/media/0/DCIM/.thumbnails /data/media/0/Pictures/.thumbnails /data/media/0/Music/.thumbnails /data/media/0/Movies/.thumbnails; do
      if [ -d "$_td" ]; then
        _thm_cnt=$((_thm_cnt + 1))
        rm -rf "$_td"/* 2>/dev/null || true
      fi
    done
    command -v fstrim >/dev/null 2>&1 && {
      fstrim -v /data >/dev/null 2>&1 || true
      fstrim -v /cache >/dev/null 2>&1 || true
    }
  fi
  _t1=$(date +%s 2>/dev/null || echo 0)
  _el=$((_t1 - _t0)); [ "$_el" -lt 0 ] && _el=0
  gg_log "CLEANED anr=$_anr_cnt thumb_dirs=$_thm_cnt dry_run=$CAVENTUS_GHOSTGMS_DRY_RUN elapsed=${_el}s"
  gg_rt_event "CLEANED anr=$_anr_cnt thumb_dirs=$_thm_cnt elapsed=${_el}s"
  echo "CLEANED anr=$_anr_cnt thumb_dirs=$_thm_cnt elapsed=${_el}s"
}

_GG_BIN_DIR=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
_RUST_BIN="$_GG_BIN_DIR/caventus-bin"
if [ "${CAVENTUS_NO_RUST:-0}" != "1" ] && [ -x "$_RUST_BIN" ]; then
  exec "$_RUST_BIN" ghostgms "$@"
fi

cmd="${1:-status}"
[ "$#" -gt 0 ] && shift

case "$cmd" in
  apply)           cmd_apply "$@" ;;
  restore)         cmd_restore ;;
  toggle)          cmd_toggle ;;
  status)          cmd_status ;;
  logs)            cmd_logs "$@" ;;
  clear-logs)      cmd_clear_logs ;;
  clean)           cmd_clean ;;
  list-components) cmd_list_components "$@" ;;
  help|-h|--help)
    echo "Usage: $0 {apply [safe|aggressive|off]|restore|toggle|status|logs [N]|clear-logs|clean|list-components [safe|aggressive]}"
    ;;
  *)
    echo "Unknown GhostGMS command: $cmd" >&2
    exit 1
    ;;
esac
