//! Bridge to the native Android shell.
//!
//! The web build has no `StellariumHost` object and every function here then
//! behaves as a no-op. In the APK, `RootBridge` exposes the AZenith daemon
//! config and profile commands through this object.

use js_sys::{Function, Reflect};
use serde_json::Value;
use wasm_bindgen::{JsCast, JsValue};

fn host() -> Option<JsValue> {
    let window = web_sys::window()?;
    let host = Reflect::get(&window, &JsValue::from_str("StellariumHost")).ok()?;
    if host.is_null() || host.is_undefined() {
        None
    } else {
        Some(host)
    }
}

fn call0(name: &str) -> Option<JsValue> {
    let host = host()?;
    let function = Reflect::get(&host, &JsValue::from_str(name))
        .ok()?
        .dyn_into::<Function>()
        .ok()?;
    function.call0(&host).ok()
}

fn call1(name: &str, a: &JsValue) -> Option<JsValue> {
    let host = host()?;
    let function = Reflect::get(&host, &JsValue::from_str(name))
        .ok()?
        .dyn_into::<Function>()
        .ok()?;
    function.call1(&host, a).ok()
}

fn call2(name: &str, a: &JsValue, b: &JsValue) -> Option<JsValue> {
    let host = host()?;
    let function = Reflect::get(&host, &JsValue::from_str(name))
        .ok()?
        .dyn_into::<Function>()
        .ok()?;
    function.call2(&host, a, b).ok()
}

pub fn present() -> bool {
    host().is_some()
}

/// Runs the native root probe. In the browser this is always `false`.
pub fn available() -> bool {
    call0("available")
        .and_then(|value| value.as_bool())
        .unwrap_or(false)
}

/// Clears the cached root denial and probes again, triggering the root prompt.
pub fn retry_root() -> bool {
    call0("retryRoot")
        .and_then(|value| value.as_bool())
        .unwrap_or(false)
}

/// Opens KernelSU / Magisk / APatch so the user can allow this app.
pub fn open_root_manager() -> bool {
    call0("openRootManager")
        .and_then(|value| value.as_bool())
        .unwrap_or(false)
}

/// Reads the current native cache size, including any files recreated after clearing.
pub fn cache_size() -> Option<String> {
    call0("cacheSize").and_then(|value| value.as_string()).filter(|value| !value.trim().is_empty())
}

/// Deletes the WebView/app cache directory and reports whether it succeeded.
pub fn clear_cache() -> bool {
    call0("clearCache")
        .and_then(|value| value.as_bool())
        .unwrap_or(false)
}

pub fn launcher_visible() -> bool {
    call0("launcherVisible")
        .and_then(|value| value.as_bool())
        .unwrap_or(true)
}

pub fn set_launcher_icon(enabled: bool) -> bool {
    call1("setLauncherIcon", &JsValue::from_bool(enabled))
        .and_then(|value| value.as_bool())
        .unwrap_or(false)
}

/// Launcher icon as a PNG data URI, or an empty string in the browser build.
pub fn app_icon(pkg: &str) -> String {
    call1("appIcon", &JsValue::from_str(pkg))
        .and_then(|value| value.as_string())
        .unwrap_or_default()
}

/// Writes the kernel FPSGO force node directly. Used because some MediaTek
/// kernels expose the node under a vendor path the daemon binary cannot see.
pub fn set_fpsgo(enabled: bool) -> bool {
    call1("setFpsgo", &JsValue::from_bool(enabled))
        .and_then(|value| value.as_bool())
        .unwrap_or(false)
}

/// Opens an https link in the native browser. The web build falls back to a
/// new tab in `onboard::open_external`.
pub fn open_url(url: &str) -> bool {
    call1("openUrl", &JsValue::from_str(url))
        .and_then(|value| value.as_bool())
        .unwrap_or(false)
}

pub fn snapshot() -> Option<Value> {
    let raw = call0("snapshot")?.as_string()?;
    serde_json::from_str(&raw).ok()
}

pub fn telemetry() -> Option<Value> {
    let raw = call0("telemetry")?.as_string()?;
    serde_json::from_str(&raw).ok()
}

fn has_function(name: &str) -> bool {
    let Some(host) = host() else {
        return false;
    };
    Reflect::get(&host, &JsValue::from_str(name))
        .ok()
        .and_then(|value| value.dyn_into::<Function>().ok())
        .is_some()
}

/// True when the native shell exposes the non-blocking cache API. Older APK
/// builds and simple test doubles only have `snapshot`/`telemetry`, so the UI
/// falls back to those synchronous calls instead.
pub fn has_cached_api() -> bool {
    present()
        && has_function("snapshotCached")
        && has_function("snapshotStamp")
        && has_function("telemetryCached")
        && has_function("telemetryStamp")
        && has_function("refreshSnapshot")
}

fn stamp0(name: &str) -> f64 {
    call0(name)
        .and_then(|value| {
            value
                .as_f64()
                .or_else(|| value.as_string().and_then(|raw| raw.trim().parse().ok()))
        })
        .filter(|value: &f64| value.is_finite() && *value > 0.0)
        .unwrap_or(0.0)
}

pub fn snapshot_stamp() -> f64 {
    stamp0("snapshotStamp")
}

pub fn telemetry_stamp() -> f64 {
    stamp0("telemetryStamp")
}

pub fn refresh_snapshot() {
    let _ = call0("refreshSnapshot");
}

fn cached_with_stamp(cache_fn: &str, stamp_fn: fn() -> f64) -> Option<(Value, f64)> {
    for _ in 0..3 {
        let first = stamp_fn();
        let raw = call0(cache_fn).and_then(|value| value.as_string());
        let second = stamp_fn();
        if first != second {
            continue;
        }
        if second <= 0.0 {
            return None;
        }
        let raw = raw?;
        if raw.is_empty() {
            return None;
        }
        let value: Value = serde_json::from_str(&raw).ok()?;
        return Some((value, second));
    }
    None
}

/// Reads the bridge's in-memory snapshot cache. Calling this may wake the
/// background builder when the cache is empty or stale; it never waits for
/// that build. The returned stamp matches the returned JSON.
pub fn snapshot_cached_with_stamp() -> Option<(Value, f64)> {
    cached_with_stamp("snapshotCached", snapshot_stamp)
}

/// Reads the bridge's in-memory telemetry cache without blocking on a rebuild.
pub fn telemetry_cached_with_stamp() -> Option<(Value, f64)> {
    cached_with_stamp("telemetryCached", telemetry_stamp)
}

pub fn set_config(key: &str, value: &str) -> bool {
    call2(
        "setConfig",
        &JsValue::from_str(key),
        &JsValue::from_str(value),
    )
    .and_then(|value| value.as_bool())
    .unwrap_or(false)
}

pub fn set_config_bool(key: &str, value: bool) -> bool {
    set_config(key, if value { "true" } else { "false" })
}

pub fn set_config_int(key: &str, value: i64) -> bool {
    set_config(key, &value.to_string())
}

pub fn apply_profile(profile: u8) -> bool {
    call1("applyProfile", &JsValue::from_f64(profile as f64))
        .and_then(|value| value.as_bool())
        .unwrap_or(false)
}

pub fn profilesettings(command: &str, argument: &str) -> bool {
    call2(
        "profilesettings",
        &JsValue::from_str(command),
        &JsValue::from_str(argument),
    )
    .and_then(|value| value.as_bool())
    .unwrap_or(false)
}

pub fn set_app_config(pkg: &str, key: &str, value: &str) -> bool {
    call3(
        "setAppConfig",
        &JsValue::from_str(pkg),
        &JsValue::from_str(key),
        &JsValue::from_str(value),
    )
    .and_then(|value| value.as_bool())
    .unwrap_or(false)
}

pub fn set_app_enabled(pkg: &str, enabled: bool) -> bool {
    call2(
        "setAppEnabled",
        &JsValue::from_str(pkg),
        &JsValue::from_bool(enabled),
    )
    .and_then(|value| value.as_bool())
    .unwrap_or(false)
}

pub fn set_refresh_rate(hz: u32) -> bool {
    call1("setRefreshRate", &JsValue::from_f64(hz as f64))
        .and_then(|value| value.as_bool())
        .unwrap_or(false)
}

pub fn apply_color(red: i32, green: i32, blue: i32, saturation: i32) -> bool {
    let host = match host() {
        Some(host) => host,
        None => return false,
    };
    let function = match Reflect::get(&host, &JsValue::from_str("applyColor"))
        .ok()
        .and_then(|value| value.dyn_into::<Function>().ok())
    {
        Some(function) => function,
        None => return false,
    };
    function
        .call4(
            &host,
            &JsValue::from_f64(red as f64),
            &JsValue::from_f64(green as f64),
            &JsValue::from_f64(blue as f64),
            &JsValue::from_f64(saturation as f64),
        )
        .ok()
        .and_then(|value| value.as_bool())
        .unwrap_or(false)
}

/* ---------------------------------------------------------------------- */
/* Parity bridge: diagnostics and real actions                             */
/* ---------------------------------------------------------------------- */

fn bool0(name: &str) -> bool {
    call0(name)
        .and_then(|value| value.as_bool())
        .unwrap_or(false)
}

fn bool1(name: &str, a: &JsValue) -> bool {
    call1(name, a)
        .and_then(|value| value.as_bool())
        .unwrap_or(false)
}

fn bool2(name: &str, a: &JsValue, b: &JsValue) -> bool {
    call2(name, a, b)
        .and_then(|value| value.as_bool())
        .unwrap_or(false)
}

fn string0(name: &str) -> Option<String> {
    call0(name)?.as_string().filter(|value| !value.is_empty())
}

pub fn bypass_scan() -> bool {
    bool0("bypassScan")
}

pub fn bypass_nodes() -> bool {
    bool0("bypassNodes")
}

pub fn bypass_test(node: &str) -> bool {
    bool1("bypassTest", &JsValue::from_str(node))
}

pub fn bypass_state() -> Option<Value> {
    let raw = call0("bypassState")?.as_string()?;
    serde_json::from_str(&raw).ok()
}

pub fn bypass_apply(node: &str) -> bool {
    bool1("bypassApply", &JsValue::from_str(node))
}

pub fn power_action(action: &str) -> bool {
    bool1("powerAction", &JsValue::from_str(action))
}

pub fn fs_trim() -> bool {
    bool0("fsTrim")
}

pub fn trim_app_caches() -> bool {
    bool0("trimAppCaches")
}

pub fn clear_background() -> bool {
    bool0("clearBackground")
}

pub fn restart_service() -> bool {
    bool0("restartService")
}

/// Background restart status reported by the Android bridge:
/// `{"running": bool, "done": bool, "ok": bool, "message": "..."}`.
/// `None` on older bridges (or the web preview) that only expose the
/// accepted/denied `restartService` call.
pub fn restart_state() -> Option<Value> {
    let raw = call0("restartState")?.as_string()?;
    serde_json::from_str(&raw).ok()
}

pub fn set_adb(enabled: bool) -> bool {
    bool1("setAdb", &JsValue::from_bool(enabled))
}

pub fn set_low_power(enabled: bool) -> bool {
    bool1("setLowPower", &JsValue::from_bool(enabled))
}

pub fn export_log() -> Option<String> {
    string0("exportLog")
}

pub fn export_backup() -> Option<String> {
    string0("exportBackup")
}

/// Live logging diagnostics from the bridge (logd state, `logcat -g`, props,
/// AZenith log size). `None` when the bridge is missing or the read failed.
pub fn logging_status() -> Option<Value> {
    let raw = call0("loggingStatus")?.as_string()?;
    serde_json::from_str(&raw).ok()
}

/// Bounded tail of the AZenith daemon log. JSON shape:
/// `{"exists": bool, "text": "...", "files": [...]}`.
pub fn log_tail() -> Option<Value> {
    let raw = call0("logTail")?.as_string()?;
    serde_json::from_str(&raw).ok()
}

/// Deletes the AZenith daemon log files through `--clearlogs`.
pub fn clear_logs() -> bool {
    bool0("clearLogs")
}

/// Config safety snapshot from `--safety-status` plus daemon, watchdog and
/// module health collected in the same root probe.
pub fn safety_state() -> Option<Value> {
    let raw = call0("safetyState")?.as_string()?;
    serde_json::from_str(&raw).ok()
}

/// Undoes the newest config change recorded in the audit trail.
pub fn undo_last_config() -> Option<Value> {
    let raw = call0("undoLastConfig")?.as_string()?;
    serde_json::from_str(&raw).ok()
}

/// Panic restore: releases charging nodes, stops daemons and disables tweaks.
pub fn restore_stock() -> Option<Value> {
    let raw = call0("restoreStock")?.as_string()?;
    serde_json::from_str(&raw).ok()
}

/// Non-persisting config edit preview from `--dry-run`.
pub fn dry_run_config(key: &str, value: &str) -> Option<Value> {
    let raw = call2(
        "dryRunConfig",
        &JsValue::from_str(key),
        &JsValue::from_str(value),
    )?
    .as_string()?;
    serde_json::from_str(&raw).ok()
}

/// Builds and shares a redacted bug report; returns `{ok, path, bytes}` or an error.
pub fn share_bug_report() -> Option<Value> {
    let raw = call0("shareBugReport")?.as_string()?;
    serde_json::from_str(&raw).ok()
}

/// Live Android system-tweak readings (animation scale, Private DNS, charge
/// limit node, TCP congestion, cpuidle governor, Wi-Fi power save / scan
/// throttling). `None` when the bridge is missing or the read failed.
pub fn extras_state() -> Option<Value> {
    let raw = call0("extrasState")?.as_string()?;
    serde_json::from_str(&raw).ok()
}

/// Sets window, transition and animator scale together (0.0, 0.5 or 1.0).
pub fn apply_animation_scale(scale: f64) -> bool {
    bool1("applyAnimationScale", &JsValue::from_f64(scale))
}

/// Sets Android Private DNS (`off`, `opportunistic` or `hostname` + hostname).
pub fn apply_private_dns(mode: &str, hostname: &str) -> bool {
    bool2(
        "applyPrivateDns",
        &JsValue::from_str(mode),
        &JsValue::from_str(hostname),
    )
}

/// Writes the probed charge-limit node (100 turns the limit off).
pub fn apply_charge_limit(percent: u8) -> bool {
    bool1("applyChargeLimit", &JsValue::from_f64(percent as f64))
}

/// Writes `/proc/sys/net/ipv4/tcp_congestion_control`; `"off"` restores the
/// saved device default.
pub fn apply_tcp_congestion(value: &str) -> bool {
    bool1("applyTcpCongestion", &JsValue::from_str(value))
}

/// Writes the cpuidle `current_governor`; `"off"` restores the saved default.
pub fn apply_cpu_idle_governor(value: &str) -> bool {
    bool1("applyCpuIdleGovernor", &JsValue::from_str(value))
}

/// Toggles Wi-Fi power save through `iw` when the driver exposes it.
pub fn apply_wifi_power_save(enabled: bool) -> bool {
    bool1("applyWifiPowerSave", &JsValue::from_bool(enabled))
}

/// Toggles Android's `wifi_scan_throttle_enabled` global setting.
pub fn apply_wifi_scan_throttle(enabled: bool) -> bool {
    bool1("applyWifiScanThrottle", &JsValue::from_bool(enabled))
}

/// Applies the panel refresh rate saved for a profile (1/2/3).
pub fn apply_profile_refresh(profile: u8) -> bool {
    bool1("applyProfileRefresh", &JsValue::from_f64(profile as f64))
}

/// Recorder status and saved session summaries from the AZenith daemon.
pub fn recorder_state() -> Option<Value> {
    let raw = call0("recorderState")?.as_string()?;
    serde_json::from_str(&raw).ok()
}

/// Sends `start` or `stop` to the daemon's `record_cmd` file.
pub fn record_command(cmd: &str) -> bool {
    bool1("recordCommand", &JsValue::from_str(cmd))
}

/// Reads one recorder CSV from the daemon's framerate folder. Returns an
/// empty string when root is missing or the file cannot be read.
pub fn recorder_csv(csv_name: &str) -> String {
    call1("recorderCsv", &JsValue::from_str(csv_name))
        .and_then(|value| value.as_string())
        .unwrap_or_default()
}

/// Writes a timeline report to Download and opens the Android share sheet.
pub fn share_timeline_report(title: &str, text: &str) -> Option<Value> {
    let raw = call2(
        "shareTimelineReport",
        &JsValue::from_str(title),
        &JsValue::from_str(text),
    )?
    .as_string()?;
    serde_json::from_str(&raw).ok()
}

/// Copies a recorder CSV into Download and returns its path, or `None`.
pub fn export_recording(csv_name: &str) -> Option<String> {
    call1("exportRecording", &JsValue::from_str(csv_name))?
        .as_string()
        .filter(|path| !path.is_empty())
}

pub fn launch_app(pkg: &str) -> bool {
    bool1("launchApp", &JsValue::from_str(pkg))
}

pub fn open_game_space() -> bool {
    bool0("openGameSpace")
}

pub fn close_app() -> bool {
    bool0("closeApp")
}

pub fn set_game_space_shortcut(enabled: bool) -> bool {
    bool1("setGameSpaceShortcut", &JsValue::from_bool(enabled))
}

/// localStorage mirror of the host preferences. The Android SharedPreferences
/// file and this mirror are written together, and either one can restore the
/// UI after the WebView is recreated.
pub const PREF_MIRROR_PREFIX: &str = storage_key!("pref.");

pub fn remember_pref(key: &str, value: Option<&str>) {
    let Some(storage) = web_sys::window().and_then(|window| window.local_storage().ok().flatten())
    else {
        return;
    };
    let mirror_key = format!("{PREF_MIRROR_PREFIX}{key}");
    match value {
        Some(value) => {
            let _ = storage.set_item(&mirror_key, value);
        }
        None => {
            let _ = storage.remove_item(&mirror_key);
        }
    }
}

/// Reads every mirrored preference as a JSON object shaped like the host's
/// `prefs` snapshot, so both sources feed the exact same loader.
pub fn local_prefs() -> Option<Value> {
    let storage = web_sys::window()?.local_storage().ok().flatten()?;
    let length = storage.length().ok()?;
    let mut map = serde_json::Map::new();
    for index in 0..length {
        let Ok(Some(key)) = storage.key(index) else {
            continue;
        };
        let Some(pref_key) = key.strip_prefix(PREF_MIRROR_PREFIX) else {
            continue;
        };
        if let Ok(Some(value)) = storage.get_item(&key) {
            map.insert(pref_key.to_string(), Value::String(value));
        }
    }
    if map.is_empty() {
        None
    } else {
        Some(Value::Object(map))
    }
}

pub fn set_pref(key: &str, value: &str) -> bool {
    remember_pref(key, Some(value));
    call2(
        "prefSet",
        &JsValue::from_str(key),
        &JsValue::from_str(value),
    )
    .and_then(|value| value.as_bool())
    .unwrap_or(false)
}

/// localStorage mirror of the automation rules. The AZenith daemon owns the
/// authoritative copy at `/data/adb/.config/AZenith/automation.json`; this
/// mirror keeps the list visible before the first host snapshot arrives and
/// serves the browser build where no native bridge exists.
pub const AUTOMATION_RULES_KEY: &str = storage_key!("automationRules");

/// Saves the localStorage mirror only. Used when hydrating rules from the
/// daemon snapshot so syncing never echoes a write back to the daemon.
pub fn mirror_automation_rules(rules: &[crate::state::AutomationRule]) -> bool {
    let Some(storage) = web_sys::window().and_then(|window| window.local_storage().ok().flatten())
    else {
        return false;
    };
    match serde_json::to_string(rules) {
        Ok(raw) => storage
            .set_item(AUTOMATION_RULES_KEY, &raw)
            .map(|_| true)
            .unwrap_or(false),
        Err(_) => false,
    }
}

/// Writes the rule list into the daemon's automation file through the root
/// bridge. Returns false in the browser build or when root is unavailable.
pub fn save_automation_rules_remote(rules: &[crate::state::AutomationRule]) -> bool {
    if !present() {
        return false;
    }
    let Ok(raw) = serde_json::to_string(rules) else {
        return false;
    };
    call1("saveAutomationRules", &JsValue::from_str(&raw))
        .and_then(|value| value.as_bool())
        .unwrap_or(false)
}


pub fn load_automation_rules() -> Vec<crate::state::AutomationRule> {
    let Some(storage) = web_sys::window().and_then(|window| window.local_storage().ok().flatten())
    else {
        return Vec::new();
    };
    let Some(raw) = storage.get_item(AUTOMATION_RULES_KEY).ok().flatten() else {
        return Vec::new();
    };
    let mut rules: Vec<crate::state::AutomationRule> =
        serde_json::from_str(&raw).unwrap_or_default();
    rules.truncate(32);
    rules
}

/// localStorage key holding the compact copy of the user's banner photo.
/// The photo is a blob rather than a setting (and far beyond the host's
/// 256-character preference limit), so it lives in its own storage key that
/// the WebView keeps across launches.
pub const BANNER_PHOTO_KEY: &str = storage_key!("bannerPhoto");

/// Persists the banner photo data URL. Returns false when storage rejects it
/// (quota exceeded or storage disabled), so the UI can say it was not saved.
pub fn save_banner_photo(data_url: &str) -> bool {
    let Some(storage) = web_sys::window().and_then(|window| window.local_storage().ok().flatten())
    else {
        return false;
    };
    if data_url.len() > crate::photo::MAX_DATA_URL_CHARS || !crate::photo::is_image_data_url(data_url) {
        return false;
    }
    storage
        .set_item(BANNER_PHOTO_KEY, data_url)
        .map(|_| true)
        .unwrap_or(false)
}

/// Reads the persisted banner photo, rejecting malformed or oversized values.
pub fn load_banner_photo() -> Option<String> {
    let storage = web_sys::window()?.local_storage().ok().flatten()?;
    let value = storage.get_item(BANNER_PHOTO_KEY).ok()??;
    crate::photo::is_image_data_url(&value).then_some(value)
}

pub fn clear_banner_photo() {
    if let Some(storage) = web_sys::window().and_then(|window| window.local_storage().ok().flatten())
    {
        let _ = storage.remove_item(BANNER_PHOTO_KEY);
    }
}

/// localStorage key holding the last-known Home snapshot and telemetry
/// window, so reopening the app paints real data while the bridge warms up.
pub const HOME_CACHE_KEY: &str = storage_key!("hostCache");
const MAX_HOME_CACHE_CHARS: usize = 262_144;

pub fn load_home_cache_raw() -> Option<String> {
    let storage = web_sys::window()?.local_storage().ok().flatten()?;
    let raw = storage.get_item(HOME_CACHE_KEY).ok()??;
    if raw.is_empty() || raw.len() > MAX_HOME_CACHE_CHARS {
        return None;
    }
    Some(raw)
}

/// Best-effort write of the validated cache payload. Returns false when
/// storage is disabled or the quota rejects it; the UI simply stays live.
pub fn save_home_cache_raw(raw: &str) -> bool {
    if raw.is_empty() || raw.len() > MAX_HOME_CACHE_CHARS {
        return false;
    }
    let Some(storage) = web_sys::window().and_then(|window| window.local_storage().ok().flatten())
    else {
        return false;
    };
    storage.set_item(HOME_CACHE_KEY, raw).is_ok()
}

pub fn clear_home_cache() {
    if let Some(storage) = web_sys::window().and_then(|window| window.local_storage().ok().flatten())
    {
        let _ = storage.remove_item(HOME_CACHE_KEY);
    }
}

/// localStorage key holding the user's saved theme presets. Small JSON, but
/// still too long for the 256-character host preference limit.
pub const THEME_PACKS_KEY: &str = storage_key!("customThemePack");
const MAX_THEME_PACKS_CHARS: usize = 32_768;

pub fn load_theme_packs_raw() -> Option<String> {
    let storage = web_sys::window()?.local_storage().ok().flatten()?;
    let raw = storage.get_item(THEME_PACKS_KEY).ok()??;
    if raw.is_empty() || raw.len() > MAX_THEME_PACKS_CHARS {
        return None;
    }
    Some(raw)
}

pub fn save_theme_packs_raw(raw: &str) -> bool {
    if raw.is_empty() || raw.len() > MAX_THEME_PACKS_CHARS {
        return false;
    }
    let Some(storage) = web_sys::window().and_then(|window| window.local_storage().ok().flatten())
    else {
        return false;
    };
    storage.set_item(THEME_PACKS_KEY, raw).is_ok()
}

pub fn clear_theme_packs() {
    if let Some(storage) = web_sys::window().and_then(|window| window.local_storage().ok().flatten())
    {
        let _ = storage.remove_item(THEME_PACKS_KEY);
    }
}

/// localStorage key holding the user's saved Preferences presets.
pub const PREFS_PRESETS_KEY: &str = storage_key!("prefsPresets");
const MAX_PREFS_PRESETS_CHARS: usize = 16_384;

pub fn load_prefs_presets_raw() -> Option<String> {
    let storage = web_sys::window()?.local_storage().ok().flatten()?;
    let raw = storage.get_item(PREFS_PRESETS_KEY).ok()??;
    if raw.is_empty() || raw.len() > MAX_PREFS_PRESETS_CHARS {
        return None;
    }
    Some(raw)
}

pub fn save_prefs_presets_raw(raw: &str) -> bool {
    if raw.is_empty() || raw.len() > MAX_PREFS_PRESETS_CHARS {
        return false;
    }
    let Some(storage) = web_sys::window().and_then(|window| window.local_storage().ok().flatten())
    else {
        return false;
    };
    storage.set_item(PREFS_PRESETS_KEY, raw).is_ok()
}

pub fn clear_prefs_presets() {
    if let Some(storage) = web_sys::window().and_then(|window| window.local_storage().ok().flatten())
    {
        let _ = storage.remove_item(PREFS_PRESETS_KEY);
    }
}

/// localStorage key holding the banner element layout (positions, visibility,
/// opacity and z-order). Kept apart from the 256-character host preference
/// mirror because the full layout is larger.
pub const BANNER_LAYOUT_KEY: &str = storage_key!("bannerLayout");
// Pages keeps bounded custom labels and type settings with the layout.
const MAX_BANNER_LAYOUT_CHARS: usize = 32_768;

pub fn load_banner_layout_raw() -> Option<String> {
    let storage = web_sys::window()?.local_storage().ok().flatten()?;
    let raw = storage.get_item(BANNER_LAYOUT_KEY).ok()??;
    if raw.is_empty() || raw.len() > MAX_BANNER_LAYOUT_CHARS {
        return None;
    }
    Some(raw)
}

pub fn save_banner_layout_raw(raw: &str) -> bool {
    if raw.is_empty() || raw.len() > MAX_BANNER_LAYOUT_CHARS {
        return false;
    }
    let Some(storage) = web_sys::window().and_then(|window| window.local_storage().ok().flatten())
    else {
        return false;
    };
    storage.set_item(BANNER_LAYOUT_KEY, raw).is_ok()
}

pub fn clear_banner_layout() {
    if let Some(storage) = web_sys::window().and_then(|window| window.local_storage().ok().flatten())
    {
        let _ = storage.remove_item(BANNER_LAYOUT_KEY);
    }
}

/// Keeps the ongoing AZenith card aligned with the daemon and active profile.
pub fn update_status_notification(profile: u8, running: bool) -> bool {
    call2(
        "updateStatusNotification",
        &JsValue::from_f64(profile as f64),
        &JsValue::from_bool(running),
    )
    .and_then(|value| value.as_bool())
    .unwrap_or(false)
}

/// Runs the module uninstall hook, which also removes this APK.
pub fn uninstall_self() -> bool {
    call0("uninstallSelf")
        .and_then(|value| value.as_bool())
        .unwrap_or(false)
}


fn call3(name: &str, a: &JsValue, b: &JsValue, c: &JsValue) -> Option<JsValue> {
    let host = host()?;
    let function = Reflect::get(&host, &JsValue::from_str(name))
        .ok()?
        .dyn_into::<Function>()
        .ok()?;
    function.call3(&host, a, b, c).ok()
}

/* ---------------------------------------------------------------------- */
/* UI to daemon mappings                                                   */
/* ---------------------------------------------------------------------- */

/// Config key for a global toggle, and whether the UI value is inverted.
pub fn toggle_key(ui: &str) -> Option<(&'static str, bool)> {
    Some(match ui {
        "performanceLite" => ("cpu_limit", false),
        "gamePreloading" => ("app_preload", false),
        "appPriorityControl" => ("app_priority", false),
        "dndGaming" => ("dnd", false),
        "filesystemTrim" => ("fstrim", false),
        "thermalCore" => ("thermalcore", false),
        "toastNotifications" => ("show_toast", false),
        "profileNotifications" => ("profile_notifications", false),
        "disableAutoMode" => ("auto_mode", true),
        "disableTweaks" => ("disable_tweak", false),
        "profileTimeout" => ("drop_foreground", false),
        "verboseLogging" => ("debug_mode", false),
        "fpsgoEnabled" => ("use_fpsgo", false),
        "fpsgoGed" => ("fpsged", false),
        "bypassEnabled" => ("bypass_chg", false),
        "autoCutOff" => ("auto_cutoff_charging", false),
        "bypassUseThreshold" => ("bypass_chg_threshold_enabled", false),
        "prefSchedulerTuning" => ("schedtunes", false),
        "walttunes" => ("walttunes", false),
        "prefSurfaceFlingerLatency" => ("sfl", false),
        "prefSurfaceFlingerImage" => ("sf_image", false),
        "prefHighTouchPolling" => ("touch_rate", false),
        "prefJitCompilation" => ("justintime", false),
        "prefDisableTracing" => ("disable_trace", false),
        "prefDisableSystemLogging" => ("kill_logd", false),
        "prefDisableAuditd" => ("disable_auditd", false),
        "prefDisablePrintk" => ("disable_printk", false),
        "prefGpuScheduling" => ("mali_sched", false),
        "prefSustainedGaming" => ("sustained_gaming", false),
        "prefDynamicGpuCap" => ("dynamic_gpu_cap", false),
        "prefUe4ThreadAffinity" => ("ue4_affinity", false),
        "prefDisableAnisotropic" => ("ged_aniso", false),
        "prefKsm" => ("ksm", false),
        "prefGameMemoryPreset" => ("gaming_memory", false),
        "prefGameIoPreset" => ("gaming_io", false),
        "prefDisableThermal" => ("disable_thermal", false),
        "prefExternalThermal" => ("external_thermal", false),
        "sidePanel" => ("force_sidepanel", false),
        "thermalGuard" => ("thermal_guard", false),
        "gameLaunchBoost" => ("launch_boost", false),
        "launchMemoryBoost" => ("launch_mem_io", false),
        "gameSessionSummary" => ("session_summary", false),
        _ => return None,
    })
}

/// An immediate apply/restore command for toggles that have one upstream.
pub fn toggle_command(ui: &str) -> Option<&'static str> {
    Some(match ui {
        "thermalCore" => "setthermalcore",
        "fpsgoEnabled" => "SetFpsgo",
        "fpsgoGed" => "applyfpsged",
        "prefSchedulerTuning" => "applyschedtunes",
        "walttunes" => "applywalt",
        "prefSurfaceFlingerLatency" => "applysfl",
        "prefGpuScheduling" => "applymalisched",
        "prefSustainedGaming" => "SetSustainedGaming",
        "prefDynamicGpuCap" => "SetDynamicGpuCap",
        "prefDisableAnisotropic" => "SetGedAniso",
        "prefKsm" => "SetKsm",
        "prefGameMemoryPreset" => "SetGamingMemory",
        "prefGameIoPreset" => "SetGamingIo",
        "prefSurfaceFlingerImage" => "applysfimage",
        "prefHighTouchPolling" => "applytouchrate",
        _ => return None,
    })
}

pub fn governor_config_key(ui: &str) -> Option<&'static str> {
    Some(match ui {
        "cpuDefault" => "custom_default_cpu_gov",
        "cpuPerformance" => "custom_performance_cpu_gov",
        "cpuPowersave" => "custom_powersave_cpu_gov",
        "ioBalanced" => "custom_default_io",
        "ioPerformance" => "custom_performance_io",
        "ioPowersave" => "custom_powersave_io",
        "gpuBalanced" => "custom_default_mali_gov",
        "gpuPerformance" => "custom_performance_mali_gov",
        "gpuPowersave" => "custom_powersave_mali_gov",
        _ => return None,
    })
}

/// Profile (1/2/3) that owns this governor slot.
pub fn governor_profile(ui: &str) -> Option<u8> {
    Some(match ui {
        "cpuPerformance" | "ioPerformance" | "gpuPerformance" => 1,
        "cpuDefault" | "ioBalanced" | "gpuBalanced" => 2,
        "cpuPowersave" | "ioPowersave" | "gpuPowersave" => 3,
        _ => return None,
    })
}

pub fn governor_command(ui: &str) -> Option<&'static str> {
    Some(match ui {
        "cpuDefault" | "cpuPerformance" | "cpuPowersave" => "setsgov",
        "ioBalanced" | "ioPerformance" | "ioPowersave" => "setsIO",
        "gpuBalanced" | "gpuPerformance" | "gpuPowersave" => "setsMaliGov",
        _ => return None,
    })
}

pub fn profile_number(key: &str) -> u8 {
    match key {
        "performance" => 1,
        "battery" | "eco" => 3,
        _ => 2,
    }
}

pub fn profile_key(number: i64) -> &'static str {
    match number {
        1 => "performance",
        3 => "battery",
        _ => "balanced",
    }
}

pub fn gpu_cap_from_config(value: &str) -> String {
    let value = value.trim();
    if value.is_empty()
        || value.eq_ignore_ascii_case("default")
        || value.eq_ignore_ascii_case("disabled")
    {
        "Disabled".to_string()
    } else if value.ends_with(" MHz") {
        value.to_string()
    } else {
        format!("{value} MHz")
    }
}

pub fn gpu_cap_to_config(value: &str) -> String {
    let value = value.trim();
    if value.eq_ignore_ascii_case("disabled") || value.eq_ignore_ascii_case("default") {
        "Disabled".to_string()
    } else {
        value.trim_end_matches(" MHz").to_string()
    }
}

/// Normalizes a CPU frequency ceiling from config into `"Disabled"` or a
/// canonical kHz string. The kernel config accepts the same two shapes.
pub fn cpu_cap_from_config(value: &str) -> String {
    let value = value.trim();
    if value.is_empty()
        || value.eq_ignore_ascii_case("default")
        || value.eq_ignore_ascii_case("disabled")
    {
        return "Disabled".to_string();
    }
    match value.parse::<u64>() {
        Ok(khz) if khz > 0 => khz.to_string(),
        _ => "Disabled".to_string(),
    }
}

/// Human-readable MHz label for a kHz frequency.
pub fn cpu_khz_label(khz: u64) -> String {
    if khz == 0 {
        return "unknown".to_string();
    }
    if khz % 1000 == 0 {
        format!("{} MHz", khz / 1000)
    } else {
        format!("{:.1} MHz", khz as f64 / 1000.0)
    }
}

/// Human-readable MHz label for a kHz CPU ceiling.
pub fn cpu_cap_label(value: &str) -> String {
    let clean = cpu_cap_from_config(value);
    let Ok(khz) = clean.parse::<u64>() else {
        return "Disabled".to_string();
    };
    cpu_khz_label(khz)
}

pub fn renderer_from_config(value: &str) -> String {
    match value.trim().to_ascii_lowercase().as_str() {
        "skiagl" => "SkiaGL".to_string(),
        "skiavk" => "SkiaVK".to_string(),
        "vulkan" => "Vulkan".to_string(),
        _ => "Default".to_string(),
    }
}

pub fn renderer_to_config(value: &str) -> &'static str {
    match value {
        "SkiaGL" | "SkiaGL (Threaded)" => "skiagl",
        "SkiaVK" | "SkiaVK (Threaded)" => "skiavk",
        "Vulkan" => "skiavk",
        _ => "default",
    }
}

pub fn refresh_to_config(value: &str) -> String {
    value.trim().trim_end_matches(" Hz").to_string()
}

pub fn app_override_to_config(key: &str, value: &str) -> Option<(&'static str, String)> {
    let default = value == "Default" || value.eq_ignore_ascii_case("default");
    let (config_key, config_value) = match key {
        "performanceLite" => ("perf_lite_mode", bool_value(value)),
        "preload" => ("game_preload", bool_value(value)),
        "priority" => ("app_priority", bool_value(value)),
        "dnd" => ("dnd_on_gaming", bool_value(value)),
        "refresh" => ("refresh_rate", refresh_to_config(value)),
        "renderer" => ("renderer", renderer_to_config(value).to_string()),
        "gpuCap" => ("gpu_cap", gpu_cap_to_config(value)),
        "fpsgo" => ("fpsgo", bool_value(value)),
        "bypass" => ("bypass_charging", bool_value(value)),
        "launchBoost" => ("launch_boost", bool_value(value)),
        "boostDuration" => (
            "launch_boost_duration",
            value.trim_end_matches('s').to_string(),
        ),
        "memBoost" => ("launch_mem_io", bool_value(value)),
        "sustainedGaming" => ("sustained_gaming", bool_value(value)),
        "dynamicGpuCap" => ("dynamic_gpu_cap", bool_value(value)),
        "disableAniso" => ("ged_aniso", bool_value(value)),
        // Per-app caps keep the explicit "Disabled" value so it can override a
        // global ceiling; "Default" is normalized to "default" below.
        "cpuBigCap" => ("cpu_big_cap", cpu_cap_from_config(value)),
        "cpuLittleCap" => ("cpu_little_cap", cpu_cap_from_config(value)),
        "guardTemp" => ("thermal_guard_temp", value.trim().to_string()),
        "guardBat" => ("thermal_guard_battery", value.trim().to_string()),
        "freezer" => {
            let mapped = match value.trim().to_ascii_lowercase().as_str() {
                "freeze" | "on" => "true",
                "keep running" | "keep" | "whitelist" => "whitelist",
                _ => "default",
            };
            ("app_freezer", mapped.to_string())
        }
        _ => return None,
    };
    Some((
        config_key,
        if default { "default".to_string() } else { config_value },
    ))
}

pub fn app_config_to_override(config_key: &str, value: &str) -> Option<(&'static str, String)> {
    let value = value.trim();
    if value.is_empty() || value.eq_ignore_ascii_case("default") {
        return None;
    }
    Some(match config_key {
        "perf_lite_mode" => ("performanceLite", bool_label(value)),
        "game_preload" => ("preload", bool_label(value)),
        "app_priority" => ("priority", bool_label(value)),
        "dnd_on_gaming" => ("dnd", bool_label(value)),
        "refresh_rate" => ("refresh", format!("{} Hz", refresh_to_config(value))),
        "renderer" => ("renderer", renderer_from_config(value)),
        "gpu_cap" => ("gpuCap", gpu_cap_from_config(value)),
        "fpsgo" => ("fpsgo", bool_label(value)),
        "bypass_charging" => ("bypass", bool_label(value)),
        "launch_boost" => ("launchBoost", bool_label(value)),
        "launch_boost_duration" => (
            "boostDuration",
            format!("{}s", value.trim_end_matches('s')),
        ),
        "launch_mem_io" => ("memBoost", bool_label(value)),
        "sustained_gaming" => ("sustainedGaming", bool_label(value)),
        "dynamic_gpu_cap" => ("dynamicGpuCap", bool_label(value)),
        "ged_aniso" => ("disableAniso", bool_label(value)),
        "cpu_big_cap" => ("cpuBigCap", cpu_cap_from_config(value)),
        "cpu_little_cap" => ("cpuLittleCap", cpu_cap_from_config(value)),
        "thermal_guard_temp" => ("guardTemp", value.trim().to_string()),
        "thermal_guard_battery" => ("guardBat", value.trim().to_string()),
        "app_freezer" => match value.trim().to_ascii_lowercase().as_str() {
            "true" | "on" | "freeze" => ("freezer", "Freeze".to_string()),
            "whitelist" | "keep running" | "keep" => ("freezer", "Keep running".to_string()),
            _ => return None,
        },
        _ => return None,
    })
}

fn bool_value(value: &str) -> String {
    match value {
        "On" | "on" | "true" | "1" => "true".to_string(),
        "Off" | "off" | "false" | "0" => "false".to_string(),
        _ => "default".to_string(),
    }
}

fn bool_label(value: &str) -> String {
    match value {
        "true" | "1" | "on" | "yes" => "On".to_string(),
        "false" | "0" | "off" | "no" => "Off".to_string(),
        _ => "Default".to_string(),
    }
}
