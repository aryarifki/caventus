use crate::config::CaventusConfig;
use crate::util::{
    append_line, cmd_exists, env_or, file_size_bytes, now_epoch, now_ymd_hms, run_cmd_quiet,
    write_atomic,
};
use std::collections::HashSet;
use std::env;
use std::fs;
use std::path::PathBuf;

pub const SAFE_COMPONENTS: &[&str] = &[
    "com.android.vending/com.google.android.fisnky.instantapps.InstantAppsLoggingService",
    "com.google.android.gms/.instantapps.service.InstantAppsService",
    "com.google.android.gms/com.google.android.finsky.instantapps.InstantAppsLoggingService",
    "com.google.android.apps.work.clouddpc/.base.policy.services.ReportingPartialCollectionJobService",
    "com.google.android.apps.work.clouddpc/.base.policy.services.StatusReportJobService",
    "com.google.android.apps.work.clouddpc/.vanilla.bugreport.jobs.RemoteBugReportJobService",
    "com.google.android.gms/.ads.AdRequestBrokerService",
    "com.google.android.gms/.ads.cache.CacheBrokerService",
    "com.google.android.gms/.ads.config.FlagsReceiver",
    "com.google.android.gms/.ads.identifier.service.AdvertisingIdNotificationService",
    "com.google.android.gms/.ads.identifier.service.AdvertisingIdService",
    "com.google.android.gms/.ads.jams.NegotiationService",
    "com.google.android.gms/.ads.measurement.GmpConversionTrackingBrokerService",
    "com.google.android.gms/.ads.social.GcmSchedulerWakeupService",
    "com.google.android.gms/.adsidentity.service.AdServicesExtDataStorageService",
    "com.google.android.gms/.analytics.AnalyticsReceiver",
    "com.google.android.gms/.analytics.AnalyticsService",
    "com.google.android.gms/.analytics.AnalyticsTaskService",
    "com.google.android.gms/.analytics.internal.PlayLogReportingService",
    "com.google.android.gms/.analytics.service.AnalyticsService",
    "com.google.android.gms/.auth.trustagent.ActiveUnlockTrustAgent",
    "com.google.android.gms/.auth.trustagent.GoogleTrustAgent",
    "com.google.android.gms/.backup.component.FullBackupJobLoggerService",
    "com.google.android.gms/.backup.stats.BackupStatsService",
    "com.google.android.gms/.checkin.EventLogService",
    "com.google.android.gms/.chimera.container.logger.ExternalDebugLoggerService",
    "com.google.android.gms/.common.appdoctor.LocalAppDoctorReceiver",
    "com.google.android.gms/.common.stats.GmsCoreStatsService",
    "com.google.android.gms/.common.stats.StatsUploadService",
    "com.google.android.gms/.feedback.LegacyBugReportService",
    "com.google.android.gms/.feedback.OfflineReportSendTaskService",
    "com.google.android.gms/.googlehelp.metrics.ReportBatchedMetricsGcmTaskService",
    "com.google.android.gms/.location.reporting.service.GcmBroadcastReceiver",
    "com.google.android.gms/.magictether.logging.DailyMetricsLoggerService",
    "com.google.android.gms/.measurement.AppMeasurementJobService",
    "com.google.android.gms/.measurement.AppMeasurementReceiver",
    "com.google.android.gms/.measurement.AppMeasurementService",
    "com.google.android.gms/.measurement.PackageMeasurementReceiver",
    "com.google.android.gms/.romanesco.ContactsLoggerUploadService",
    "com.google.android.gms/.stats.PlatformStatsCollectorService",
    "com.google.android.gms/.stats.eastworld.EastworldService",
    "com.google.android.gms/.stats.service.DropBoxEntryAddedReceiver",
    "com.google.android.gms/.stats.service.DropBoxEntryAddedService",
    "com.google.android.gms/.tron.AlarmReceiver",
    "com.google.android.gms/.tron.CollectionService",
    "com.google.android.gms/.udc.gcm.GcmBroadcastReceiver",
    "com.google.android.gms/.usagereporting.service.UsageReportingIntentService",
    "com.google.android.gms/com.google.android.gms.mdm.receivers.MdmDeviceAdminReceiver",
];

pub const AGG_EXTRA_COMPONENTS: &[&str] = &[
    "com.google.android.gms/com.google.android.gms.nearby.mediums.nearfieldcommunication.NfcAdvertisingService",
    "com.google.android.gms/com.google.android.gms.checkin.CheckinApiService",
    "com.google.android.gms/com.google.android.gms.checkin.CheckinService",
    "com.google.android.gms/com.google.android.gms.common.config.PhenotypeCheckinService",
    "com.google.android.gms/com.google.android.gms.feedback.FeedbackAsyncService",
    "com.google.android.gms/com.google.android.gms.locationsharingreporter.service.reporting.periodic.PeriodicReporterMonitoringService",
    "com.google.android.gms/com.google.android.location.reporting.service.ReportingAndroidService",
    "com.google.android.gms/com.google.android.location.reporting.service.ReportingSyncService",
    "com.google.android.gms/com.google.android.gms.common.stats.net.NetworkReportService",
    "com.google.android.gms/com.google.android.gms.presencemanager.service.PresenceManagerPresenceReportService",
    "com.google.android.gms/com.google.android.gms.cast.media.CastMediaRoute2ProviderService",
    "com.google.android.gms/com.google.android.gms.cast.media.CastMediaRoute2ProviderService_Isolated",
    "com.google.android.gms/com.google.android.gms.cast.media.CastMediaRoute2ProviderService_Persistent",
    "com.google.android.gms/com.google.android.gms.cast.media.CastMediaRouteProviderService",
    "com.google.android.gms/com.google.android.gms.cast.media.CastMediaRouteProviderService_Isolated",
    "com.google.android.gms/com.google.android.gms.cast.media.CastMediaRouteProviderService_Persistent",
    "com.google.android.gms/com.google.android.gms.cast.media.CastRemoteDisplayProviderService",
    "com.google.android.gms/com.google.android.gms.cast.media.CastRemoteDisplayProviderService_Isolated",
    "com.google.android.gms/com.google.android.gms.cast.media.CastRemoteDisplayProviderService_Persistent",
    "com.google.android.gms/com.google.android.gms.cast.service.CastPersistentService_Persistent",
    "com.google.android.gms/com.google.android.gms.cast.service.CastSocketMultiplexerLifeCycleService",
    "com.google.android.gms/com.google.android.gms.cast.service.CastSocketMultiplexerLifeCycleService_Isolated",
    "com.google.android.gms/com.google.android.gms.cast.service.CastSocketMultiplexerLifeCycleService_Persistent",
    "com.google.android.gms/com.google.android.gms.chimera.CastPersistentBoundBrokerService",
    "com.google.android.gms/com.google.android.gms.nearby.messages.debug.DebugPokeService",
    "com.google.android.gms/com.google.android.gms.clearcut.debug.ClearcutDebugDumpService",
    "com.google.android.gms/com.google.firebase.components.ComponentDiscoveryService",
    "com.google.android.gms/com.google.android.gms.nearby.discovery.service.DiscoveryService",
    "com.google.android.gms/com.google.mlkit.common.internal.MlKitComponentDiscoveryService",
    "com.google.android.gms/com.google.android.gms.geotimezone.GeoTimeZoneService",
    "com.google.android.gms/com.google.android.gms.location.geocode.GeocodeService",
    "com.google.android.gms/com.google.android.gms.chimera.PersistentApiService_AuthAccountIsolated",
    "com.google.android.gms/com.google.android.gms.chimera.PersistentIntentOperationService_AuthAccountIsolated",
    "com.google.android.gms/com.google.android.gms.auth.folsom.service.FolsomPublicKeyUpdateService",
    "com.google.android.gms/com.google.android.gms.fonts.update.UpdateSchedulerService",
    "com.google.android.gms/com.google.android.gms.icing.proxy.IcingInternalCorporaUpdateService",
    "com.google.android.gms/com.google.android.gms.instantapps.routing.DomainFilterUpdateService",
    "com.google.android.gms/com.google.android.gms.mobiledataplan.service.PeriodicUpdaterService",
    "com.google.android.gms/com.google.android.gms.phenotype.service.sync.PackageUpdateTaskService",
    "com.google.android.gms/com.google.android.gms.update.SystemUpdateGcmTaskService",
    "com.google.android.gms/com.google.android.gms.update.SystemUpdateService",
    "com.google.android.gms/com.google.android.gms.update.UpdateFromSdCardService",
    "com.google.android.gms/com.google.android.gms.backup.wear.BackupSettingsListenerService",
    "com.google.android.gms/com.google.android.gms.dck.service.DckWearableListenerService",
    "com.google.android.gms/com.google.android.gms.fitness.service.wearable.WearableSyncAccountService",
    "com.google.android.gms/com.google.android.gms.fitness.service.wearable.WearableSyncConfigService",
    "com.google.android.gms/com.google.android.gms.fitness.service.wearable.WearableSyncConnectionService",
    "com.google.android.gms/com.google.android.gms.fitness.service.wearable.WearableSyncMessageService",
    "com.google.android.gms/com.google.android.gms.fitness.wearables.WearableSyncService",
    "com.google.android.gms/com.google.android.gms.wearable.service.WearableControlService",
    "com.google.android.gms/com.google.android.gms.wearable.service.WearableService",
    "com.google.android.gms/com.google.android.gms.nearby.fastpair.service.WearableDataListenerService",
    "com.google.android.gms/com.google.android.location.wearable.WearableLocationService",
    "com.google.android.gms/com.google.android.location.fused.wearable.GmsWearableListenerService",
    "com.google.android.gms/com.google.android.gms.mdm.services.MdmPhoneWearableListenerService",
    "com.google.android.gms/com.google.android.gms.tapandpay.wear.WearProxyService",
    "com.google.android.gms/com.google.android.gms.trustagent.api.bridge.TrustAgentBridgeService",
    "com.google.android.gms/com.google.android.gms.trustagent.api.state.TrustAgentState",
    "com.google.android.gms/com.google.android.gms.enpromo.PromoInternalPersistentService",
    "com.google.android.gms/com.google.android.gms.enpromo.PromoInternalService",
    "com.google.android.gms/com.google.android.gms.thunderbird.EmergencyLocationService",
    "com.google.android.gms/com.google.android.gms.thunderbird.EmergencyPersistentService",
    "com.google.android.gms/com.google.android.gms.kids.chimera.KidsServiceProxy",
    "com.google.android.gms/com.google.android.gms.personalsafety.service.PersonalSafetyService",
    "com.google.android.gms/com.google.android.gms.fitness.cache.DataUpdateListenerCacheService",
    "com.google.android.gms/com.google.android.gms.fitness.service.ble.FitBleBroker",
    "com.google.android.gms/com.google.android.gms.fitness.service.config.FitConfigBroker",
    "com.google.android.gms/com.google.android.gms.fitness.service.goals.FitGoalsBroker",
    "com.google.android.gms/com.google.android.gms.fitness.service.history.FitHistoryBroker",
    "com.google.android.gms/com.google.android.gms.fitness.service.internal.FitInternalBroker",
    "com.google.android.gms/com.google.android.gms.fitness.service.proxy.FitProxyBroker",
    "com.google.android.gms/com.google.android.gms.fitness.service.recording.FitRecordingBroker",
    "com.google.android.gms/com.google.android.gms.fitness.service.sensors.FitSensorsBroker",
    "com.google.android.gms/com.google.android.gms.fitness.service.sessions.FitSessionsBroker",
    "com.google.android.gms/com.google.android.gms.fitness.sensors.sample.CollectSensorService",
    "com.google.android.gms/com.google.android.gms.fitness.sync.FitnessSyncAdapterService",
    "com.google.android.gms/com.google.android.gms.fitness.sync.SyncGcmTaskService",
    "com.google.android.gms/com.google.android.gms.nearby.bootstrap.service.NearbyBootstrapService",
    "com.google.android.gms/com.google.android.gms.nearby.connection.service.NearbyConnectionsAndroidService",
    "com.google.android.gms/com.google.location.nearby.direct.service.NearbyDirectService",
    "com.google.android.gms/com.google.android.gms.nearby.messages.service.NearbyMessagesService",
    "com.google.android.gms/com.google.android.gms.security.safebrowsing.SafeBrowsingUpdateTaskService",
    "com.google.android.gms/com.google.android.gms.security.verifier.ApkUploadService",
    "com.google.android.gms/com.google.android.gms.security.verifier.InternalApkUploadService",
    "com.google.android.gms/com.google.android.gms.security.snet.SnetIdleTaskService",
    "com.google.android.gms/com.google.android.gms.security.snet.SnetNormalTaskService",
    "com.google.android.gms/com.google.android.gms.security.snet.SnetService",
    "com.google.android.gms/com.google.android.gms.tapandpay.security.StorageKeyCacheService",
    "com.google.android.gms/com.google.android.gms.droidguard.DroidGuardGcmTaskService",
    "com.google.android.gms/com.google.android.gms.pay.security.storagekey.service.StorageKeyCacheService",
    "com.google.android.gms/com.google.android.gms.tapandpay.gcmtask.TapAndPayGcmTaskService",
    "com.google.android.gms/com.google.android.gms.tapandpay.globalactions.QuickAccessWalletService",
    "com.google.android.gms/com.google.android.gms.tapandpay.globalactions.WalletQuickAccessWalletService",
    "com.google.android.gms/com.google.android.gms.pay.gcmtask.PayGcmTaskService",
    "com.google.android.gms/com.google.android.gms.pay.hce.service.PayHceService",
    "com.google.android.gms/com.google.android.gms.pay.notifications.PayNotificationService",
    "com.google.android.gms/com.google.android.gms.wallet.service.PaymentService",
    "com.google.android.gms/com.google.android.gms.wallet.service.WalletGcmTaskService",
    "com.google.android.gms/com.google.android.gms.games.chimera.GamesSignInIntentServiceProxy",
    "com.google.android.gms/com.google.android.gms.games.chimera.GamesSyncServiceNotificationProxy",
    "com.google.android.gms/com.google.android.gms.games.chimera.GamesUploadServiceProxy",
    "com.google.android.gms/com.google.android.gms.gp.gameservice.GameService",
    "com.google.android.gms/com.google.android.gms.gp.gameservice.GameSessionService",
    "com.google.android.gms/com.google.android.gms.chimera.GmsApiServiceNoInstantApps",
    "com.google.android.gms/com.google.android.gms.chimera.PersistentApiServiceNoInstantApps",
    "com.google.android.gms/com.google.android.gms.chimera.UiApiServiceNoInstantApps",
];

fn ghostgms_log() -> PathBuf {
    PathBuf::from(env_or("CAVENTUS_GHOSTGMS_LOG", "/data/adb/caventus/ghostgms.log"))
}

fn ghostgms_state() -> PathBuf {
    PathBuf::from(env_or("CAVENTUS_GHOSTGMS_STATE", "/data/adb/caventus/ghostgms.state"))
}

fn ghostgms_disabled_list() -> PathBuf {
    PathBuf::from(env_or("CAVENTUS_GHOSTGMS_DISABLED_LIST", "/data/adb/caventus/ghostgms.disabled"))
}

fn rt_events() -> PathBuf {
    PathBuf::from(env_or("CAVENTUS_RT_DIR", "/data/adb/caventus/realtime")).join("events.log")
}

fn config_env() -> PathBuf {
    PathBuf::from(env_or("CAVENTUS_CONFIG_ENV", "/data/adb/caventus/config.env"))
}

fn dry_run() -> bool {
    env::var("CAVENTUS_GHOSTGMS_DRY_RUN").as_deref() == Ok("1")
}

fn gg_rotate_log() {
    let p = ghostgms_log();
    if file_size_bytes(&p) > 524_288 {
        let prev = p.with_file_name(format!(
            "{}.prev",
            p.file_name().and_then(|n| n.to_str()).unwrap_or("ghostgms.log")
        ));
        let _ = fs::rename(&p, prev);
        let _ = write_atomic(&p, "");
    }
}

fn gg_log(msg: &str) {
    append_line(&ghostgms_log(), &format!("[{}] {}", now_ymd_hms(), msg));
}

fn gg_rt_event(msg: &str) {
    append_line(&rt_events(), &format!("[{}] [ghostgms] {}", now_ymd_hms(), msg));
}

fn gg_read_state_kv(key: &str, default: &str) -> String {
    if let Ok(s) = fs::read_to_string(ghostgms_state()) {
        for line in s.lines() {
            if let Some((k, v)) = line.split_once('=') {
                if k == key && !v.is_empty() {
                    return v.to_string();
                }
            }
        }
    }
    default.to_string()
}

fn gg_write_state(mode: &str, dis: usize, fail: usize, tot: usize, ts: &str, act: &str, el: i64) {
    let body = format!(
        "mode={}\ndisabled_cnt={}\nfailed_cnt={}\ntotal_cnt={}\napplied_ts={}\nlast_action={}\nelapsed_s={}\n",
        mode, dis, fail, tot, ts, act, el
    );
    let _ = write_atomic(&ghostgms_state(), &body);
}

pub fn components_for_mode(mode: &str) -> Option<Vec<&'static str>> {
    match mode {
        "safe" => Some(SAFE_COMPONENTS.to_vec()),
        "aggressive" => {
            let mut v = SAFE_COMPONENTS.to_vec();
            v.extend_from_slice(AGG_EXTRA_COMPONENTS);
            Some(v)
        }
        _ => None,
    }
}

fn cmd_restore() -> i32 {
    let t0 = now_epoch();
    gg_rotate_log();
    let dl = ghostgms_disabled_list();
    let src_list: Vec<String> = if file_size_bytes(&dl) > 0 {
        fs::read_to_string(&dl)
            .unwrap_or_default()
            .lines()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect()
    } else {
        components_for_mode("aggressive")
            .unwrap_or_default()
            .into_iter()
            .map(|s| s.to_string())
            .collect()
    };

    let dr = dry_run();
    gg_log(&format!("action=restore dry_run={}", if dr { 1 } else { 0 }));
    let has_pm = cmd_exists("pm");
    let mut ok = 0usize;
    let mut fail = 0usize;
    let tot = src_list.len();

    for comp in &src_list {
        if dr {
            ok += 1;
        } else if has_pm && run_cmd_quiet("pm", &["enable", comp]) {
            ok += 1;
        } else {
            fail += 1;
            if has_pm {
                gg_log(&format!("[fail] enable {}", comp));
            }
        }
    }

    let _ = fs::remove_file(&dl);
    let el = (now_epoch() - t0).max(0);
    let now = now_ymd_hms();
    gg_write_state("off", 0, fail, tot, &now, "restore", el);
    let summary = format!("RESTORED enabled={} failed={} total={} elapsed={}s", ok, fail, tot, el);
    gg_log(&summary);
    gg_rt_event(&summary);
    println!("{}", summary);
    0
}

fn cmd_apply(mode_arg: Option<&str>) -> i32 {
    let mode = match mode_arg {
        Some(m) if !m.is_empty() => m.to_string(),
        _ => CaventusConfig::load(&config_env()).ghostgms_mode,
    };
    if mode == "off" {
        return cmd_restore();
    }
    let Some(target) = components_for_mode(&mode) else {
        eprintln!("Invalid GhostGMS mode: {} (expected off|safe|aggressive)", mode);
        return 1;
    };

    let t0 = now_epoch();
    gg_rotate_log();
    let dl = ghostgms_disabled_list();
    let dr = dry_run();
    let has_pm = cmd_exists("pm");

    if mode == "safe" && file_size_bytes(&dl) > 0 {
        let tset: HashSet<&str> = target.iter().copied().collect();
        let mut re_ok = 0usize;
        if let Ok(prev) = fs::read_to_string(&dl) {
            for line in prev.lines() {
                let comp = line.trim();
                if !comp.is_empty() && !tset.contains(comp) {
                    if !dr && has_pm {
                        run_cmd_quiet("pm", &["enable", comp]);
                    }
                    re_ok += 1;
                }
            }
        }
        if re_ok > 0 {
            gg_log(&format!("downgrade_reenabled={} (aggressive->safe)", re_ok));
        }
    }

    gg_log(&format!("action=apply mode={} dry_run={}", mode, if dr { 1 } else { 0 }));
    let mut ok = 0usize;
    let mut fail = 0usize;
    let tot = target.len();
    let mut new_list = String::new();

    for comp in &target {
        if dr {
            ok += 1;
            new_list.push_str(comp);
            new_list.push('\n');
        } else if has_pm && run_cmd_quiet("pm", &["disable", comp]) {
            ok += 1;
            new_list.push_str(comp);
            new_list.push('\n');
        } else {
            fail += 1;
            if has_pm {
                gg_log(&format!("[fail] disable {}", comp));
            }
        }
    }

    let _ = write_atomic(&dl, &new_list);
    let el = (now_epoch() - t0).max(0);
    let now = now_ymd_hms();
    gg_write_state(&mode, ok, fail, tot, &now, &format!("apply_{}", mode), el);
    let summary = format!("APPLIED mode={} disabled={} failed={} total={} elapsed={}s", mode, ok, fail, tot, el);
    gg_log(&summary);
    gg_rt_event(&summary);
    println!("{}", summary);
    0
}

pub fn ghostgms_status_line() -> String {
    format!(
        "{}|{}|{}|{}|{}|{}",
        gg_read_state_kv("mode", "off"),
        gg_read_state_kv("disabled_cnt", "0"),
        gg_read_state_kv("failed_cnt", "0"),
        gg_read_state_kv("total_cnt", "0"),
        gg_read_state_kv("applied_ts", "never"),
        gg_read_state_kv("last_action", "none")
    )
}

fn cmd_logs(n: usize) -> i32 {
    let p = ghostgms_log();
    match fs::read_to_string(&p) {
        Ok(s) => {
            let lines: Vec<&str> = s.lines().collect();
            let start = lines.len().saturating_sub(n);
            for l in &lines[start..] {
                println!("{}", l);
            }
        }
        Err(_) => println!("No GhostGMS logs yet at {}", p.display()),
    }
    0
}

fn cmd_clear_logs() -> i32 {
    let p = ghostgms_log();
    let _ = write_atomic(&p, "");
    let prev = p.with_file_name(format!(
        "{}.prev",
        p.file_name().and_then(|n| n.to_str()).unwrap_or("ghostgms.log")
    ));
    let _ = fs::remove_file(prev);
    gg_log("GhostGMS logs cleared.");
    println!("GhostGMS logs cleared.");
    0
}

fn cmd_clean() -> i32 {
    let t0 = now_epoch();
    gg_rotate_log();
    let dr = dry_run();
    let mut anr_cnt = 0usize;
    let mut thm_cnt = 0usize;
    if !dr {
        if let Ok(rd) = fs::read_dir("/data/anr") {
            for ent in rd.flatten() {
                anr_cnt += 1;
                let p = ent.path();
                if p.is_dir() {
                    let _ = fs::remove_dir_all(p);
                } else {
                    let _ = fs::remove_file(p);
                }
            }
        }
        for td in [
            "/data/media/0/DCIM/.thumbnails",
            "/data/media/0/Pictures/.thumbnails",
            "/data/media/0/Music/.thumbnails",
            "/data/media/0/Movies/.thumbnails",
        ] {
            let p = std::path::Path::new(td);
            if p.is_dir() {
                thm_cnt += 1;
                if let Ok(rd) = fs::read_dir(p) {
                    for ent in rd.flatten() {
                        let ep = ent.path();
                        if ep.is_dir() {
                            let _ = fs::remove_dir_all(ep);
                        } else {
                            let _ = fs::remove_file(ep);
                        }
                    }
                }
            }
        }
        if cmd_exists("fstrim") {
            run_cmd_quiet("fstrim", &["-v", "/data"]);
            run_cmd_quiet("fstrim", &["-v", "/cache"]);
        }
    }
    let el = (now_epoch() - t0).max(0);
    gg_log(&format!("CLEANED anr={} thumb_dirs={} dry_run={} elapsed={}s", anr_cnt, thm_cnt, if dr { 1 } else { 0 }, el));
    gg_rt_event(&format!("CLEANED anr={} thumb_dirs={} elapsed={}s", anr_cnt, thm_cnt, el));
    println!("CLEANED anr={} thumb_dirs={} elapsed={}s", anr_cnt, thm_cnt, el);
    0
}

pub fn main(args: &[String]) -> i32 {
    let cmd = args.first().map(|s| s.as_str()).unwrap_or("status");
    let rest = if args.len() > 1 { &args[1..] } else { &[] };
    match cmd {
        "apply" => cmd_apply(rest.first().map(|s| s.as_str())),
        "restore" => cmd_restore(),
        "toggle" => {
            let cur = gg_read_state_kv("mode", "off");
            if cur == "safe" { cmd_apply(Some("aggressive")) } else { cmd_apply(Some("safe")) }
        }
        "status" => {
            println!("{}", ghostgms_status_line());
            0
        }
        "logs" => cmd_logs(rest.first().and_then(|s| s.parse().ok()).unwrap_or(100)),
        "clear-logs" => cmd_clear_logs(),
        "clean" => cmd_clean(),
        "list-components" => {
            let m = rest.first().map(|s| s.as_str()).unwrap_or("aggressive");
            match components_for_mode(m) {
                Some(list) => {
                    for c in list { println!("{}", c); }
                    0
                }
                None => 1,
            }
        }
        _ => {
            eprintln!("Unknown GhostGMS command: {}", cmd);
            1
        }
    }
}
