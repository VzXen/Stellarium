//! Preferences clarity and safety layer.
//!
//! Preferences used to be one flat list of switches. This module gives every
//! control an owning group, a risk label, an honest device-support check and
//! the plumbing for one-tap presets, change tracking, conflict resolution,
//! post-apply verification and a single-step Undo.

use std::collections::BTreeMap;

use gloo_timers::callback::Timeout;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::data;
use crate::dom;
use crate::host;
use crate::modals::{ModalInput, ModalOptions};
use crate::state::{App, ModalAction};

/// Maximum number of user-saved Preferences presets.
pub const MAX_PRESETS: usize = 6;
const MAX_NAME_CHARS: usize = 24;
const STORAGE_VERSION: u8 = 1;

pub const GUARD_TEMP_MIN: f64 = 35.0;
pub const GUARD_TEMP_MAX: f64 = 55.0;
pub const GUARD_TEMP_DEFAULT: f64 = 45.0;
pub const GUARD_BATTERY_MIN: f64 = 5.0;
pub const GUARD_BATTERY_MAX: f64 = 30.0;
pub const GUARD_BATTERY_DEFAULT: f64 = 15.0;
pub const BOOST_DURATION_MIN: f64 = 10.0;
pub const BOOST_DURATION_MAX: f64 = 60.0;
pub const BOOST_DURATION_DEFAULT: f64 = 25.0;
const GPU_CAP_MIN_MHZ: f64 = 50.0;
const GPU_CAP_MAX_MHZ: f64 = 5000.0;

#[derive(Clone, Copy, Debug)]
pub struct PrefGroup {
    pub key: &'static str,
    pub label: &'static str,
    pub icon: &'static str,
}

pub const PREF_GROUPS: [PrefGroup; 7] = [
    PrefGroup { key: "cpu", label: "CPU & Scheduler", icon: "cpu" },
    PrefGroup { key: "display", label: "Display & Touch", icon: "layers" },
    PrefGroup { key: "gpu", label: "GPU", icon: "gpu" },
    PrefGroup { key: "memory", label: "Memory & I/O", icon: "database" },
    PrefGroup { key: "thermal", label: "Thermal", icon: "thermometer" },
    PrefGroup { key: "launch", label: "Launch", icon: "zap" },
    PrefGroup { key: "logging", label: "Logging & Debug", icon: "file-lines" },
];

/// Every toggle shown on the Preferences screen, in group order.
pub const PREF_TOGGLES: [&str; 25] = [
    "prefSchedulerTuning",
    "walttunes",
    "prefJitCompilation",
    "prefUe4ThreadAffinity",
    "prefSurfaceFlingerLatency",
    "prefSurfaceFlingerImage",
    "prefHighTouchPolling",
    "prefGpuScheduling",
    "prefDynamicGpuCap",
    "prefDisableAnisotropic",
    "prefKsm",
    "prefGameMemoryPreset",
    "prefGameIoPreset",
    "thermalGuard",
    "prefSustainedGaming",
    "prefDisableThermal",
    "prefExternalThermal",
    "gameLaunchBoost",
    "launchMemoryBoost",
    "gameSessionSummary",
    "prefDisableTracing",
    "prefDisableSystemLogging",
    "prefDisableAuditd",
    "prefDisablePrintk",
    "verboseLogging",
];

/// All 33 Preference controls (25 toggles, the GPU/CPU cap, logcat choices
/// and 3 sliders).
pub const PREF_KEYS: [&str; 33] = [
    "prefSchedulerTuning",
    "walttunes",
    "prefJitCompilation",
    "prefUe4ThreadAffinity",
    "cpuBigCap",
    "cpuLittleCap",
    "prefSurfaceFlingerLatency",
    "prefSurfaceFlingerImage",
    "prefHighTouchPolling",
    "prefGpuScheduling",
    "gpuPowerCap",
    "prefDynamicGpuCap",
    "prefDisableAnisotropic",
    "prefKsm",
    "prefGameMemoryPreset",
    "prefGameIoPreset",
    "thermalGuard",
    "prefSustainedGaming",
    "guardTemp",
    "guardBattery",
    "prefDisableThermal",
    "prefExternalThermal",
    "gameLaunchBoost",
    "launchMemoryBoost",
    "gameSessionSummary",
    "boostDuration",
    "prefDisableTracing",
    "prefDisableSystemLogging",
    "prefDisableAuditd",
    "prefDisablePrintk",
    "logcatBuffer",
    "logcatVerbosity",
    "verboseLogging",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Risk {
    Safe,
    Advanced,
    Experimental,
}

impl Risk {
    pub fn as_str(self) -> &'static str {
        match self {
            Risk::Safe => "safe",
            Risk::Advanced => "advanced",
            Risk::Experimental => "experimental",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Risk::Safe => "Safe",
            Risk::Advanced => "Advanced",
            Risk::Experimental => "Experimental",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Support {
    Supported,
    Unsupported,
    Unknown,
}

impl Support {
    pub fn as_str(self) -> &'static str {
        match self {
            Support::Supported => "supported",
            Support::Unsupported => "unsupported",
            Support::Unknown => "unknown",
        }
    }

    /// Honest chip copy. Unknown stays vague about the reason: "Needs live
    /// host" before a live host read, "Status unknown" when we only hold a
    /// cached snapshot or the bridge did not report the feature flag.
    pub fn chip_label(self, connected: bool) -> &'static str {
        match self {
            Support::Supported => "Supported",
            Support::Unsupported => "Not supported on this device",
            Support::Unknown => {
                if connected {
                    "Status unknown"
                } else {
                    "Needs live host"
                }
            }
        }
    }
}

/// The full Preferences value set: 25 toggles, GPU and CPU caps, guard limits,
/// the boost duration and logcat choices. Stored in presets and compared for
/// change tracking.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PrefValues {
    pub toggles: BTreeMap<String, bool>,
    pub gpu_power_cap: String,
    pub cpu_big_cap: String,
    pub cpu_little_cap: String,
    pub guard_temp: f64,
    pub guard_battery: f64,
    pub boost_duration: f64,
    pub logcat_buffer: String,
    pub logcat_verbosity: String,
}

impl Default for PrefValues {
    fn default() -> Self {
        default_pref_values()
    }
}

pub fn default_pref_values() -> PrefValues {
    let defaults = data::default_toggles();
    let mut toggles = BTreeMap::new();
    for key in PREF_TOGGLES {
        toggles.insert(
            key.to_string(),
            defaults.get(key).copied().unwrap_or(false),
        );
    }
    PrefValues {
        toggles,
        gpu_power_cap: "Disabled".to_string(),
        cpu_big_cap: "Disabled".to_string(),
        cpu_little_cap: "Disabled".to_string(),
        guard_temp: GUARD_TEMP_DEFAULT,
        guard_battery: GUARD_BATTERY_DEFAULT,
        boost_duration: BOOST_DURATION_DEFAULT,
        logcat_buffer: "Default".to_string(),
        logcat_verbosity: "Default".to_string(),
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PrefsPreset {
    pub name: String,
    pub values: PrefValues,
}

impl Default for PrefsPreset {
    fn default() -> Self {
        Self {
            name: String::new(),
            values: PrefValues::default(),
        }
    }
}

/// Snapshot taken before the latest Preferences change so the toast can offer
/// a single-step Undo.
#[derive(Clone, Debug, PartialEq)]
pub struct PrefsUndo {
    pub before: PrefValues,
    pub after: PrefValues,
    pub label: String,
}

/// What we expect the daemon config to hold after a push, keyed by UI key.
#[derive(Clone, Debug, PartialEq)]
pub enum Expected {
    Bool(bool),
    Num(f64),
    Text(String),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PendingApply {
    pub entries: BTreeMap<String, Expected>,
    pub label: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CommitOutcome {
    pub changed: Vec<String>,
    pub notes: Vec<String>,
    pub failed: Vec<String>,
}

pub fn is_pref_toggle(key: &str) -> bool {
    PREF_TOGGLES.contains(&key)
}

pub fn group_info(key: &str) -> Option<&'static PrefGroup> {
    PREF_GROUPS.iter().find(|group| group.key == key)
}

pub fn group_of(key: &str) -> &'static str {
    match key {
        "prefSchedulerTuning"
        | "walttunes"
        | "prefJitCompilation"
        | "prefUe4ThreadAffinity"
        | "cpuBigCap"
        | "cpuLittleCap" => "cpu",
        "prefSurfaceFlingerLatency" | "prefSurfaceFlingerImage" | "prefHighTouchPolling" => {
            "display"
        }
        "prefGpuScheduling" | "gpuPowerCap" | "prefDynamicGpuCap" | "prefDisableAnisotropic" => {
            "gpu"
        }
        "prefKsm" | "prefGameMemoryPreset" | "prefGameIoPreset" => "memory",
        "thermalGuard" | "prefSustainedGaming" | "guardTemp" | "guardBattery"
        | "prefDisableThermal" | "prefExternalThermal" => "thermal",
        "gameLaunchBoost" | "launchMemoryBoost" | "gameSessionSummary" | "boostDuration" => {
            "launch"
        }
        "prefDisableTracing"
        | "prefDisableSystemLogging"
        | "prefDisableAuditd"
        | "prefDisablePrintk"
        | "logcatBuffer"
        | "logcatVerbosity"
        | "verboseLogging" => "logging",
        _ => "cpu",
    }
}

pub fn label(key: &str) -> String {
    match key {
        "gpuPowerCap" => "GPU Power Cap".to_string(),
        "cpuBigCap" => "CPU big-core cap".to_string(),
        "cpuLittleCap" => "CPU little-core cap".to_string(),
        "guardTemp" => "Guard temperature".to_string(),
        "guardBattery" => "Guard battery level".to_string(),
        "boostDuration" => "Boost duration".to_string(),
        "logcatBuffer" => "Logcat buffer size".to_string(),
        "logcatVerbosity" => "Logcat verbosity".to_string(),
        "verboseLogging" => "Daemon verbose logging".to_string(),
        _ => data::toggle_label(key),
    }
}

/// Risk classification. Only the two tweaks that reach into scheduler/thermal
/// policy are Experimental; kernel-level tuning most users never need is
/// Advanced. Everything else is a safe everyday switch.
pub fn risk(key: &str) -> Risk {
    match key {
        "prefDisableThermal" | "prefUe4ThreadAffinity" => Risk::Experimental,
        "prefExternalThermal"
        | "prefDisableAnisotropic"
        | "prefDisableSystemLogging"
        | "prefDisableTracing"
        | "prefDisableAuditd"
        | "prefDisablePrintk"
        | "cpuBigCap"
        | "cpuLittleCap"
        | "logcatBuffer"
        | "logcatVerbosity" => Risk::Advanced,
        _ => Risk::Safe,
    }
}

/// Bridge capability flag needed for a control, if the kernel support is not
/// universal. Keys without an entry are always available.
pub fn feature_for(key: &str) -> Option<&'static str> {
    Some(match key {
        "walttunes" => "walt",
        "prefKsm" => "ksm",
        "prefGpuScheduling" => "mali",
        "prefSurfaceFlingerLatency" | "prefSurfaceFlingerImage" => "surfaceFlinger",
        "prefHighTouchPolling" => "touchRate",
        "prefDisableAnisotropic" => "gedAniso",
        "gpuPowerCap" | "prefDynamicGpuCap" => "gpuOpp",
        "cpuBigCap" | "cpuLittleCap" => "cpuFreqs",
        "prefSchedulerTuning" => "schedtune",
        _ => return None,
    })
}

pub fn host_is_live(app: &App) -> bool {
    app.host.connected && app.host_live && !app.host_cached
}

/// Device support for a Preference key.
///
/// Only a live host may declare a gated feature unsupported. Without a live
/// read (browser demo, root denied, cached snapshot) gated keys stay Unknown
/// and remain toggleable so the demo is never blocked on a missing bridge.
pub fn pref_support(app: &App, key: &str) -> Support {
    // CPU caps never lock: a kernel that does not expose the cluster frequency
    // list stays "Status unknown" so the sheet can explain what is missing.
    if matches!(key, "cpuBigCap" | "cpuLittleCap") {
        if !host_is_live(app) {
            return Support::Unknown;
        }
        let cluster = if key == "cpuBigCap" {
            app.host.big_cpu_cluster()
        } else {
            app.host.little_cpu_cluster()
        };
        let has_freqs = cluster
            .map(|cluster| !cluster.freqs_khz.is_empty())
            .unwrap_or(false);
        return if has_freqs {
            Support::Supported
        } else {
            Support::Unknown
        };
    }
    let Some(feature) = feature_for(key) else {
        return Support::Supported;
    };
    if !host_is_live(app) {
        return Support::Unknown;
    }
    match app.host.features.get(feature).copied() {
        Some(true) => Support::Supported,
        Some(false) => Support::Unsupported,
        None => Support::Unknown,
    }
}

/// Normalizes a CPU frequency ceiling into `"Disabled"` or a positive kHz
/// string, matching what the daemon config accepts.
pub fn sanitize_cpu_cap(raw: &str) -> String {
    host::cpu_cap_from_config(raw)
}

/// Normalizes a GPU clock cap into `"Disabled"` or `"{MHz} MHz"`.
pub fn sanitize_gpu_cap(raw: &str) -> String {
    let value = raw.trim();
    if value.is_empty()
        || value.eq_ignore_ascii_case("default")
        || value.eq_ignore_ascii_case("disabled")
    {
        return "Disabled".to_string();
    }
    let number_part = value
        .strip_suffix(" MHz")
        .or_else(|| value.strip_suffix(" mhz"))
        .unwrap_or(value)
        .trim();
    match number_part.parse::<f64>() {
        Ok(number) if number.is_finite() => {
            format!("{:.0} MHz", number.clamp(GPU_CAP_MIN_MHZ, GPU_CAP_MAX_MHZ))
        }
        _ => "Disabled".to_string(),
    }
}

/// Normalizes a logcat ring-buffer choice into one of the five UI labels.
/// Anything else falls back to `"Default"` (no override).
pub fn sanitize_logcat_buffer(raw: &str) -> String {
    let compact: String = raw
        .chars()
        .filter(|ch| !ch.is_whitespace() && *ch != '_' && *ch != '-')
        .collect::<String>()
        .to_ascii_lowercase();
    match compact.as_str() {
        "64kb" | "64k" | "64" => "64 KB".to_string(),
        "256kb" | "256k" | "256" => "256 KB".to_string(),
        "1mb" | "1024kb" | "1024k" | "1m" => "1 MB".to_string(),
        "4mb" | "4096kb" | "4096k" | "4m" => "4 MB".to_string(),
        _ => "Default".to_string(),
    }
}

/// Normalizes a logcat verbosity choice into one of the four UI labels.
pub fn sanitize_logcat_verbosity(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "w" | "warn" | "warning" | "warnings" => "Warnings".to_string(),
        "e" | "err" | "error" | "errors" => "Errors".to_string(),
        "s" | "silent" | "none" | "off" => "Silent".to_string(),
        _ => "Default".to_string(),
    }
}

/// Human-readable byte count for the on-disk AZenith logs.
pub fn human_bytes(bytes: f64) -> String {
    if !bytes.is_finite() || bytes <= 0.0 {
        return "0 B".to_string();
    }
    if bytes < 1024.0 {
        return format!("{:.0} B", bytes);
    }
    let kb = bytes / 1024.0;
    if kb < 1024.0 {
        return format!("{:.1} KB", kb);
    }
    format!("{:.1} MB", kb / 1024.0)
}

/// Fills missing toggle keys from defaults and clamps sliders and the GPU cap
/// into the ranges the UI controls accept.
pub fn normalize_values(mut values: PrefValues) -> PrefValues {
    let defaults = default_pref_values();
    let mut toggles = BTreeMap::new();
    for key in PREF_TOGGLES {
        let value = values
            .toggles
            .get(key)
            .copied()
            .unwrap_or_else(|| defaults.toggles.get(key).copied().unwrap_or(false));
        toggles.insert(key.to_string(), value);
    }
    values.toggles = toggles;
    values.gpu_power_cap = sanitize_gpu_cap(&values.gpu_power_cap);
    values.cpu_big_cap = sanitize_cpu_cap(&values.cpu_big_cap);
    values.cpu_little_cap = sanitize_cpu_cap(&values.cpu_little_cap);
    values.logcat_buffer = sanitize_logcat_buffer(&values.logcat_buffer);
    values.logcat_verbosity = sanitize_logcat_verbosity(&values.logcat_verbosity);
    values.guard_temp = if values.guard_temp.is_finite() {
        values.guard_temp.clamp(GUARD_TEMP_MIN, GUARD_TEMP_MAX)
    } else {
        GUARD_TEMP_DEFAULT
    };
    values.guard_battery = if values.guard_battery.is_finite() {
        values
            .guard_battery
            .clamp(GUARD_BATTERY_MIN, GUARD_BATTERY_MAX)
    } else {
        GUARD_BATTERY_DEFAULT
    };
    values.boost_duration = if values.boost_duration.is_finite() {
        values
            .boost_duration
            .clamp(BOOST_DURATION_MIN, BOOST_DURATION_MAX)
    } else {
        BOOST_DURATION_DEFAULT
    };
    values
}

fn toggle_on(values: &PrefValues, key: &str) -> bool {
    values.toggles.get(key).copied().unwrap_or(false)
}

fn numbers_for(values: &PrefValues, key: &str) -> Option<f64> {
    match key {
        "guardTemp" => Some(values.guard_temp),
        "guardBattery" => Some(values.guard_battery),
        "boostDuration" => Some(values.boost_duration),
        _ => None,
    }
}

fn number_config_key(key: &str) -> Option<&'static str> {
    match key {
        "guardTemp" => Some("thermal_guard_temp"),
        "guardBattery" => Some("thermal_guard_battery"),
        "boostDuration" => Some("launch_boost_duration"),
        _ => None,
    }
}

fn value_differs(key: &str, before: &PrefValues, after: &PrefValues) -> bool {
    if is_pref_toggle(key) {
        return toggle_on(before, key) != toggle_on(after, key);
    }
    match key {
        "gpuPowerCap" => {
            sanitize_gpu_cap(&before.gpu_power_cap) != sanitize_gpu_cap(&after.gpu_power_cap)
        }
        "cpuBigCap" => {
            sanitize_cpu_cap(&before.cpu_big_cap) != sanitize_cpu_cap(&after.cpu_big_cap)
        }
        "cpuLittleCap" => {
            sanitize_cpu_cap(&before.cpu_little_cap) != sanitize_cpu_cap(&after.cpu_little_cap)
        }
        "logcatBuffer" => {
            sanitize_logcat_buffer(&before.logcat_buffer)
                != sanitize_logcat_buffer(&after.logcat_buffer)
        }
        "logcatVerbosity" => {
            sanitize_logcat_verbosity(&before.logcat_verbosity)
                != sanitize_logcat_verbosity(&after.logcat_verbosity)
        }
        _ => match (numbers_for(before, key), numbers_for(after, key)) {
            (Some(a), Some(b)) => (a - b).abs() > 0.001 || a.is_nan() != b.is_nan(),
            _ => false,
        },
    }
}

/// Keys whose value differs between two snapshots, in screen order.
pub fn diff_keys(before: &PrefValues, after: &PrefValues) -> Vec<String> {
    PREF_KEYS
        .iter()
        .filter(|key| value_differs(key, before, after))
        .map(|key| (*key).to_string())
        .collect()
}

/// Keys that differ from the built-in defaults, in screen order.
pub fn changed_keys(values: &PrefValues) -> Vec<String> {
    let defaults = default_pref_values();
    diff_keys(&defaults, values)
}

fn conflict_note(loser: &str, winner: &str) -> String {
    format!(
        "{} off · conflicts with {}",
        label(loser),
        label(winner)
    )
}

/// Auto-resolves conflicts caused by keys that just switched ON. Pre-existing
/// conflicts are left untouched so restoring defaults never rewrites them.
pub fn resolve_transition_conflicts(before: &PrefValues, after: &mut PrefValues) -> Vec<String> {
    let mut notes: Vec<String> = Vec::new();
    let newly_on = |before: &PrefValues, after: &PrefValues, key: &str| {
        toggle_on(after, key) && !toggle_on(before, key)
    };

    // Scheduler tuning and WALT governor tuning are mutually exclusive. The
    // switch that just turned on wins; Scheduler tuning wins a tie.
    let scheduler_new = newly_on(before, after, "prefSchedulerTuning");
    let walt_new = newly_on(before, after, "walttunes");
    if (scheduler_new && toggle_on(after, "walttunes")) || (scheduler_new && walt_new) {
        after.toggles.insert("walttunes".to_string(), false);
        notes.push(conflict_note("walttunes", "prefSchedulerTuning"));
    } else if walt_new && toggle_on(after, "prefSchedulerTuning") {
        after.toggles.insert("prefSchedulerTuning".to_string(), false);
        notes.push(conflict_note("prefSchedulerTuning", "walttunes"));
    }

    // Thermal ownership is a three-way priority: Disable Thermal Control >
    // External Thermal Controller > Thermal & Battery Guard.
    let thermal_group = ["prefDisableThermal", "prefExternalThermal", "thermalGuard"];
    let any_new = thermal_group
        .iter()
        .any(|key| newly_on(before, after, key));
    let on_count = thermal_group
        .iter()
        .filter(|key| toggle_on(after, key))
        .count();
    if any_new && on_count > 1 {
        if let Some(winner) = thermal_group
            .iter()
            .find(|key| toggle_on(after, key))
            .copied()
        {
            for key in thermal_group {
                if key != winner && toggle_on(after, key) {
                    after.toggles.insert(key.to_string(), false);
                    notes.push(conflict_note(key, winner));
                }
            }
        }
    }

    // Dynamic GPU cap owns the clock ceiling; an explicit cap must be cleared.
    if newly_on(before, after, "prefDynamicGpuCap")
        && sanitize_gpu_cap(&after.gpu_power_cap) != "Disabled"
    {
        after.gpu_power_cap = "Disabled".to_string();
        notes.push("GPU Power Cap · Disabled · conflicts with Dynamic GPU cap".to_string());
    }

    // KSM and the Game Memory Preset (which pauses KSM) cannot both be on.
    // The newly enabled switch wins; Game Memory Preset wins a tie.
    let ksm_new = newly_on(before, after, "prefKsm");
    let memory_new = newly_on(before, after, "prefGameMemoryPreset");
    if (ksm_new && toggle_on(after, "prefGameMemoryPreset"))
        || (ksm_new && memory_new)
    {
        after.toggles.insert("prefKsm".to_string(), false);
        notes.push(conflict_note("prefKsm", "prefGameMemoryPreset"));
    } else if memory_new && toggle_on(after, "prefKsm") {
        after.toggles.insert("prefKsm".to_string(), false);
        notes.push(conflict_note("prefKsm", "prefGameMemoryPreset"));
    }

    // Launch boost owns the boost duration slider lock.
    let boost_before = toggle_on(before, "gameLaunchBoost");
    let boost_after = toggle_on(after, "gameLaunchBoost");
    if boost_before != boost_after {
        if boost_after {
            notes.push("Boost duration unlocked".to_string());
        } else {
            notes.push("Boost duration locked · launch boost is off".to_string());
        }
    }

    notes
}

/// Values for a group reset: only the keys owned by that group go back to
/// their defaults, everything else keeps the current value.
pub fn reset_group_values(before: &PrefValues, group: &str) -> PrefValues {
    let defaults = default_pref_values();
    let mut after = before.clone();
    for key in PREF_KEYS {
        if group_of(key) != group {
            continue;
        }
        if is_pref_toggle(key) {
            after.toggles.insert(
                key.to_string(),
                defaults.toggles.get(key).copied().unwrap_or(false),
            );
        } else {
            match key {
                "gpuPowerCap" => after.gpu_power_cap = defaults.gpu_power_cap.clone(),
                "cpuBigCap" => after.cpu_big_cap = defaults.cpu_big_cap.clone(),
                "cpuLittleCap" => after.cpu_little_cap = defaults.cpu_little_cap.clone(),
                "guardTemp" => after.guard_temp = defaults.guard_temp,
                "guardBattery" => after.guard_battery = defaults.guard_battery,
                "boostDuration" => after.boost_duration = defaults.boost_duration,
                "logcatBuffer" => after.logcat_buffer = defaults.logcat_buffer.clone(),
                "logcatVerbosity" => {
                    after.logcat_verbosity = defaults.logcat_verbosity.clone()
                }
                _ => {}
            }
        }
    }
    after
}

/// Reads the current Preferences values out of the app state.
pub fn pref_values(app: &App) -> PrefValues {
    let mut toggles = BTreeMap::new();
    for key in PREF_TOGGLES {
        toggles.insert(
            key.to_string(),
            app.parity.toggles.get(key).copied().unwrap_or(false),
        );
    }
    normalize_values(PrefValues {
        toggles,
        gpu_power_cap: app.parity.gpu_power_cap.clone(),
        cpu_big_cap: app.parity.cpu_big_cap.clone(),
        cpu_little_cap: app.parity.cpu_little_cap.clone(),
        guard_temp: app.parity.guard_temp,
        guard_battery: app.parity.guard_battery,
        boost_duration: app.parity.boost_duration,
        logcat_buffer: app.parity.logcat_buffer.clone(),
        logcat_verbosity: app.parity.logcat_verbosity.clone(),
    })
}

/// Writes Preference values back into the UI mirror (parity). Slider values
/// are not clamped here; callers pass already validated snapshots.
pub fn apply_pref_values(app: &mut App, values: &PrefValues) {
    for key in PREF_TOGGLES {
        if let Some(on) = values.toggles.get(key) {
            app.parity.toggles.insert(key.to_string(), *on);
        }
    }
    app.parity.gpu_power_cap = sanitize_gpu_cap(&values.gpu_power_cap);
    app.parity.cpu_big_cap = sanitize_cpu_cap(&values.cpu_big_cap);
    app.parity.cpu_little_cap = sanitize_cpu_cap(&values.cpu_little_cap);
    app.parity.logcat_buffer = sanitize_logcat_buffer(&values.logcat_buffer);
    app.parity.logcat_verbosity = sanitize_logcat_verbosity(&values.logcat_verbosity);
    if values.guard_temp.is_finite() {
        app.parity.guard_temp = values.guard_temp;
    }
    if values.guard_battery.is_finite() {
        app.parity.guard_battery = values.guard_battery;
    }
    if values.boost_duration.is_finite() {
        app.parity.boost_duration = values.boost_duration;
    }
}

fn expected_for(key: &str, values: &PrefValues) -> Expected {
    if is_pref_toggle(key) {
        Expected::Bool(toggle_on(values, key))
    } else {
        match key {
            "gpuPowerCap" => Expected::Text(sanitize_gpu_cap(&values.gpu_power_cap)),
            "cpuBigCap" => Expected::Text(sanitize_cpu_cap(&values.cpu_big_cap)),
            "cpuLittleCap" => Expected::Text(sanitize_cpu_cap(&values.cpu_little_cap)),
            "logcatBuffer" => Expected::Text(sanitize_logcat_buffer(&values.logcat_buffer)),
            "logcatVerbosity" => {
                Expected::Text(sanitize_logcat_verbosity(&values.logcat_verbosity))
            }
            _ => Expected::Num(numbers_for(values, key).unwrap_or(0.0)),
        }
    }
}

/// Keys that need the daemon's logging pass (`ApplyLogTuning`) after a commit.
fn is_log_tuning_key(key: &str) -> bool {
    matches!(
        key,
        "prefDisableTracing"
            | "prefDisableSystemLogging"
            | "prefDisableAuditd"
            | "prefDisablePrintk"
            | "logcatBuffer"
            | "logcatVerbosity"
    )
}

fn push_pref_key(
    app: &mut App,
    key: &str,
    values: &PrefValues,
    before: &PrefValues,
) -> bool {
    if !app.host.connected {
        return true;
    }
    match key {
        "gpuPowerCap" => {
            let cap = sanitize_gpu_cap(&values.gpu_power_cap);
            let config = host::gpu_cap_to_config(&cap);
            if !host::set_config("gpu_cap", &config) {
                return false;
            }
            if !host::profilesettings("SetGpuCap", &config) {
                let previous = host::gpu_cap_to_config(&sanitize_gpu_cap(&before.gpu_power_cap));
                let _ = host::set_config("gpu_cap", &previous);
                return false;
            }
            true
        }
        "cpuBigCap" | "cpuLittleCap" => {
            let (config_key, previous) = if key == "cpuBigCap" {
                (
                    "cpu_big_cap",
                    sanitize_cpu_cap(&before.cpu_big_cap),
                )
            } else {
                (
                    "cpu_little_cap",
                    sanitize_cpu_cap(&before.cpu_little_cap),
                )
            };
            let value = if key == "cpuBigCap" {
                sanitize_cpu_cap(&values.cpu_big_cap)
            } else {
                sanitize_cpu_cap(&values.cpu_little_cap)
            };
            if !host::set_config(config_key, &value) {
                return false;
            }
            if !host::profilesettings("SetCpuCap", "apply") {
                let _ = host::set_config(config_key, &previous);
                return false;
            }
            true
        }
        "logcatBuffer" => {
            let value = sanitize_logcat_buffer(&values.logcat_buffer);
            host::set_config("logcat_buffer", &value)
        }
        "logcatVerbosity" => {
            let value = sanitize_logcat_verbosity(&values.logcat_verbosity);
            host::set_config("logcat_verbosity", &value)
        }
        "guardTemp" => {
            host::set_config("thermal_guard_temp", &format!("{:.0}", values.guard_temp))
        }
        "guardBattery" => host::set_config(
            "thermal_guard_battery",
            &format!("{:.0}", values.guard_battery),
        ),
        "boostDuration" => host::set_config(
            "launch_boost_duration",
            &format!("{:.0}", values.boost_duration),
        ),
        _ if is_pref_toggle(key) => {
            let on = toggle_on(values, key);
            app.push_toggle(key, on)
        }
        _ => true,
    }
}

/// Undoes the config write for a logging key whose `ApplyLogTuning` pass
/// failed, so config.json stays equal to the switch state.
fn rollback_log_config(key: &str, before: &PrefValues) {
    match key {
        "prefDisableTracing" => {
            let _ = host::set_config_bool("disable_trace", toggle_on(before, key));
        }
        "prefDisableSystemLogging" => {
            let _ = host::set_config_bool("kill_logd", toggle_on(before, key));
        }
        "prefDisableAuditd" => {
            let _ = host::set_config_bool("disable_auditd", toggle_on(before, key));
        }
        "prefDisablePrintk" => {
            let _ = host::set_config_bool("disable_printk", toggle_on(before, key));
        }
        "logcatBuffer" => {
            let _ = host::set_config(
                "logcat_buffer",
                &sanitize_logcat_buffer(&before.logcat_buffer),
            );
        }
        "logcatVerbosity" => {
            let _ = host::set_config(
                "logcat_verbosity",
                &sanitize_logcat_verbosity(&before.logcat_verbosity),
            );
        }
        _ => {}
    }
}

/// Restores one failed key in the prospective snapshot so the UI mirror, the
/// pending verification list and the Undo snapshot never keep a change the
/// device rejected.
fn restore_pref_key(target: &mut PrefValues, source: &PrefValues, key: &str) {
    match key {
        "gpuPowerCap" => target.gpu_power_cap = source.gpu_power_cap.clone(),
        "cpuBigCap" => target.cpu_big_cap = source.cpu_big_cap.clone(),
        "cpuLittleCap" => target.cpu_little_cap = source.cpu_little_cap.clone(),
        "guardTemp" => target.guard_temp = source.guard_temp,
        "guardBattery" => target.guard_battery = source.guard_battery,
        "boostDuration" => target.boost_duration = source.boost_duration,
        "logcatBuffer" => target.logcat_buffer = source.logcat_buffer.clone(),
        "logcatVerbosity" => target.logcat_verbosity = source.logcat_verbosity.clone(),
        _ if is_pref_toggle(key) => {
            if let Some(value) = source.toggles.get(key) {
                target.toggles.insert(key.to_string(), *value);
            }
        }
        _ => {}
    }
}

/// Puts one failed scalar preference back into the live UI mirror.
fn restore_parity_key(app: &mut App, source: &PrefValues, key: &str) {
    match key {
        "gpuPowerCap" => app.parity.gpu_power_cap = source.gpu_power_cap.clone(),
        "cpuBigCap" => app.parity.cpu_big_cap = source.cpu_big_cap.clone(),
        "cpuLittleCap" => app.parity.cpu_little_cap = source.cpu_little_cap.clone(),
        "guardTemp" => app.parity.guard_temp = source.guard_temp,
        "guardBattery" => app.parity.guard_battery = source.guard_battery,
        "boostDuration" => app.parity.boost_duration = source.boost_duration,
        "logcatBuffer" => app.parity.logcat_buffer = source.logcat_buffer.clone(),
        "logcatVerbosity" => app.parity.logcat_verbosity = source.logcat_verbosity.clone(),
        _ if is_pref_toggle(key) => {
            if let Some(value) = source.toggles.get(key) {
                app.parity.toggles.insert(key.to_string(), *value);
            }
        }
        _ => {}
    }
}

fn schedule_prefs_verify(app: &mut App) {
    if !app.host.connected {
        return;
    }
    let snapshot_timer = Timeout::new(1_800, || {
        crate::with_app_mut(|app| app.refresh_host(true));
    });
    app.layer_timers.insert("prefs-verify".into(), snapshot_timer);
    let timeout_timer = Timeout::new(6_000, || {
        crate::with_app_mut(|app| app.expire_prefs_pending());
    });
    app.layer_timers
        .insert("prefs-verify-timeout".into(), timeout_timer);
}

fn commit_inner(
    app: &mut App,
    before: PrefValues,
    after: &mut PrefValues,
    label: &str,
    resolve_conflicts: bool,
) -> CommitOutcome {
    *after = normalize_values(after.clone());
    let notes = if resolve_conflicts {
        resolve_transition_conflicts(&before, after)
    } else {
        Vec::new()
    };
    let candidates = diff_keys(&before, after);
    if candidates.is_empty() {
        return CommitOutcome::default();
    }
    for key in &candidates {
        app.prefs_failed.remove(key);
        app.prefs_failed_expected.remove(key);
    }
    apply_pref_values(app, after);
    let mut changed: Vec<String> = Vec::new();
    let mut failed: Vec<String> = Vec::new();
    for key in &candidates {
        if push_pref_key(app, key, after, &before) {
            changed.push(key.clone());
        } else {
            failed.push(key.clone());
            restore_pref_key(after, &before, key);
            restore_parity_key(app, &before, key);
        }
    }
    // Run the logging pass once per commit after every config key is written,
    // so a preset that changes several logging fields only spawns one helper.
    let log_keys: Vec<String> = changed
        .iter()
        .filter(|key| is_log_tuning_key(key))
        .cloned()
        .collect();
    if app.host.connected && !log_keys.is_empty() {
        if host::profilesettings("ApplyLogTuning", "") {
            app.apply_logging_status(host::logging_status());
        } else {
            for key in &log_keys {
                rollback_log_config(key, &before);
                restore_pref_key(after, &before, key);
                restore_parity_key(app, &before, key);
                failed.push(key.clone());
            }
            changed.retain(|key| !is_log_tuning_key(key));
        }
    }
    if app.host.connected && !changed.is_empty() {
        let entries: BTreeMap<String, Expected> = changed
            .iter()
            .map(|key| (key.clone(), expected_for(key, after)))
            .collect();
        match app.prefs_pending.as_mut() {
            Some(pending) => {
                for (key, expected) in entries {
                    pending.entries.insert(key, expected);
                }
                pending.label = label.to_string();
            }
            None => {
                app.prefs_pending = Some(PendingApply {
                    entries,
                    label: label.to_string(),
                });
            }
        }
        schedule_prefs_verify(app);
    }
    if !changed.is_empty() {
        app.prefs_undo = Some(PrefsUndo {
            before,
            after: after.clone(),
            label: label.to_string(),
        });
    }
    app.render_prefs_ui();
    app.render_guard_controls();
    app.sync_switches();
    app.render_parity_summaries();
    if changed.iter().any(|key| key == "gameLaunchBoost") {
        app.render_game_space();
    }
    CommitOutcome {
        changed,
        notes,
        failed,
    }
}

/// Applies a user-initiated transition: resolves conflicts, pushes only the
/// changed keys to the daemon, records the expected config values and keeps a
/// single-step Undo snapshot.
pub fn commit_pref_values(
    app: &mut App,
    before: PrefValues,
    after: &mut PrefValues,
    label: &str,
) -> CommitOutcome {
    commit_inner(app, before, after, label, true)
}

fn finish_pref_outcome(app: &mut App, outcome: CommitOutcome, label: &str) {
    if !outcome.failed.is_empty() {
        let names: Vec<String> = outcome.failed.iter().map(|key| self::label(key)).collect();
        let mut message = format!("Could not apply {}", names.join(", "));
        if !outcome.notes.is_empty() {
            message = format!("{} · {}", message, outcome.notes.join(" · "));
        }
        if outcome.changed.is_empty() {
            app.toast(&message, "alert");
        } else {
            app.toast_action(&message, "alert", "Undo", "prefs-undo", 6_000);
        }
        return;
    }
    if outcome.changed.is_empty() {
        if !outcome.notes.is_empty() {
            app.toast(&outcome.notes.join(" · "), "info");
        }
        return;
    }
    let message = if outcome.notes.is_empty() {
        label.to_string()
    } else {
        format!("{} · {}", label, outcome.notes.join(" · "))
    };
    let icon = if outcome.notes.is_empty() {
        "check"
    } else {
        "info"
    };
    app.toast_action(&message, icon, "Undo", "prefs-undo", 6_000);
}

/// Shows the toast for a choice-style Preferences commit (GPU/CPU caps and
/// logcat rows), reporting a device rejection instead of a false success.
pub fn finish_choice_outcome(
    app: &mut App,
    outcome: &CommitOutcome,
    action: &str,
    icon: &str,
    note: Option<&str>,
) {
    if !outcome.failed.is_empty() {
        let names: Vec<String> = outcome.failed.iter().map(|key| label(key)).collect();
        app.toast(&format!("Could not apply {}", names.join(", ")), "alert");
        return;
    }
    let message = match note {
        Some(note) if !note.is_empty() => format!("{action} · {note}"),
        _ => action.to_string(),
    };
    let icon = if message.contains("conflicts") {
        "info"
    } else {
        icon
    };
    if outcome.changed.is_empty() {
        app.toast(&message, icon);
    } else {
        app.toast_action(&message, icon, "Undo", "prefs-undo", 6_000);
    }
}

/// Values that should match the daemon config after a write.
fn config_text(value: Option<&Value>) -> Option<String> {
    match value? {
        Value::String(text) => Some(text.clone()),
        Value::Bool(flag) => Some(if *flag { "true" } else { "false" }.to_string()),
        Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
}

fn parse_bool(raw: &str) -> Option<bool> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "true" | "1" | "on" | "yes" | "enabled" => Some(true),
        "false" | "0" | "off" | "no" | "disabled" => Some(false),
        _ => None,
    }
}

fn config_bool(value: Option<&Value>) -> Option<bool> {
    match value? {
        Value::Bool(flag) => Some(*flag),
        Value::String(text) => parse_bool(text),
        Value::Number(number) => number.as_f64().map(|value| value != 0.0),
        _ => None,
    }
}

fn config_num(value: Option<&Value>) -> Option<f64> {
    match value? {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => text.trim().parse::<f64>().ok(),
        _ => None,
    }
}

/// Checks whether a config snapshot holds the value the UI expects for a key.
pub fn expected_matches(key: &str, expected: &Expected, config: &Map<String, Value>) -> bool {
    match expected {
        Expected::Bool(want) => {
            let Some((config_key, inverted)) = host::toggle_key(key) else {
                return false;
            };
            let Some(actual) = config_bool(config.get(config_key)) else {
                return false;
            };
            let ui_value = if inverted { !actual } else { actual };
            ui_value == *want
        }
        Expected::Num(want) => {
            let Some(config_key) = number_config_key(key) else {
                return false;
            };
            let Some(actual) = config_num(config.get(config_key)) else {
                return false;
            };
            (actual - want).abs() <= 0.5
        }
        Expected::Text(want) => match key {
            "gpuPowerCap" => {
                let Some(raw) = config_text(config.get("gpu_cap")) else {
                    return false;
                };
                sanitize_gpu_cap(&raw) == sanitize_gpu_cap(want)
            }
            "cpuBigCap" => {
                let Some(raw) = config_text(config.get("cpu_big_cap")) else {
                    return false;
                };
                sanitize_cpu_cap(&raw) == sanitize_cpu_cap(want)
            }
            "cpuLittleCap" => {
                let Some(raw) = config_text(config.get("cpu_little_cap")) else {
                    return false;
                };
                sanitize_cpu_cap(&raw) == sanitize_cpu_cap(want)
            }
            "logcatBuffer" => {
                let Some(raw) = config_text(config.get("logcat_buffer")) else {
                    return false;
                };
                sanitize_logcat_buffer(&raw) == sanitize_logcat_buffer(want)
            }
            "logcatVerbosity" => {
                let Some(raw) = config_text(config.get("logcat_verbosity")) else {
                    return false;
                };
                sanitize_logcat_verbosity(&raw) == sanitize_logcat_verbosity(want)
            }
            _ => false,
        },
    }
}

pub fn clean_preset_name(raw: &str) -> String {
    let joined = raw
        .chars()
        .filter(|ch| !ch.is_control())
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    joined.chars().take(MAX_NAME_CHARS).collect()
}

/// Coerces a stored or saved preset into a safe shape. Empty names are
/// rejected; values are normalized to the UI ranges.
pub fn sanitize_preset(preset: PrefsPreset) -> Option<PrefsPreset> {
    let name = clean_preset_name(&preset.name);
    if name.is_empty() {
        return None;
    }
    Some(PrefsPreset {
        name,
        values: normalize_values(preset.values),
    })
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
struct StoredPresets {
    version: u8,
    presets: Vec<PrefsPreset>,
}

impl Default for StoredPresets {
    fn default() -> Self {
        Self {
            version: STORAGE_VERSION,
            presets: Vec::new(),
        }
    }
}

/// Serializes presets into the compact stored form.
pub fn encode_presets(presets: &[PrefsPreset]) -> Option<String> {
    let cleaned: Vec<PrefsPreset> = presets
        .iter()
        .filter_map(|preset| sanitize_preset(preset.clone()))
        .take(MAX_PRESETS)
        .collect();
    let stored = StoredPresets {
        version: STORAGE_VERSION,
        presets: cleaned,
    };
    serde_json::to_string(&stored).ok()
}

/// Validates raw preset entries one at a time, dropping malformed entries,
/// duplicate names and entries past the preset limit.
pub fn sanitize_preset_values(entries: &[Value]) -> (Vec<PrefsPreset>, usize) {
    let mut out: Vec<PrefsPreset> = Vec::new();
    let mut rejected = 0usize;
    for entry in entries {
        let Ok(preset) = serde_json::from_value::<PrefsPreset>(entry.clone()) else {
            rejected += 1;
            continue;
        };
        let Some(preset) = sanitize_preset(preset) else {
            rejected += 1;
            continue;
        };
        if out
            .iter()
            .any(|existing| existing.name.eq_ignore_ascii_case(&preset.name))
            || out.len() >= MAX_PRESETS
        {
            rejected += 1;
            continue;
        }
        out.push(preset);
    }
    (out, rejected)
}

/// Parses and sanitizes stored presets.
pub fn decode_presets(raw: &str) -> Vec<PrefsPreset> {
    let Ok(stored) = serde_json::from_str::<Value>(raw) else {
        return Vec::new();
    };
    let Some(entries) = stored.get("presets").and_then(Value::as_array) else {
        return Vec::new();
    };
    sanitize_preset_values(entries).0
}

pub fn preset_summary(preset: &PrefsPreset) -> String {
    let changed = changed_keys(&preset.values).len();
    let risky = PREF_TOGGLES
        .iter()
        .filter(|key| risk(key) != Risk::Safe && toggle_on(&preset.values, key))
        .count();
    if risky > 0 {
        format!("{changed} changed · {risky} risky on")
    } else {
        format!("{changed} changed")
    }
}

fn slider_label(key: &str, values: &PrefValues) -> String {
    match key {
        "guardTemp" => format!("{:.0}°C", values.guard_temp),
        "guardBattery" => format!("{:.0}%", values.guard_battery),
        "boostDuration" => format!("{:.0}s", values.boost_duration),
        _ => String::new(),
    }
}

impl App {
    /// Applies a user toggle on the Preferences screen.
    pub fn toggle_pref(&mut self, key: &str) {
        if !is_pref_toggle(key) {
            return;
        }
        let support = pref_support(self, key);
        if support == Support::Unsupported {
            self.toast(
                &format!("{} is not supported on this device", label(key)),
                "alert",
            );
            return;
        }
        let before = pref_values(self);
        let now = toggle_on(&before, key);
        if !now && risk(key) != Risk::Safe {
            self.pending_risky_toggle = Some(key.to_string());
            self.prompt_risky_pref(key);
            return;
        }
        let mut after = before.clone();
        after.toggles.insert(key.to_string(), !now);
        let action = format!("{} {}", label(key), if now { "off" } else { "on" });
        self.apply_pref_transition(before, after, &action);
    }

    /// "Disable all logs" preset action: turns off tracing, system logging,
    /// auditd, kernel printk/dmesg and daemon verbose logging, and quiets
    /// logcat to Silent with a 64 KB ring buffer. Recorded as one Undo step.
    pub fn disable_all_logs(&mut self) {
        let before = pref_values(self);
        let mut after = before.clone();
        for key in [
            "prefDisableTracing",
            "prefDisableSystemLogging",
            "prefDisableAuditd",
            "prefDisablePrintk",
        ] {
            after.toggles.insert(key.to_string(), true);
        }
        after.toggles.insert("verboseLogging".to_string(), false);
        after.logcat_buffer = "64 KB".to_string();
        after.logcat_verbosity = "Silent".to_string();
        let outcome = commit_pref_values(self, before, &mut after, "All logging disabled");
        if outcome.changed.is_empty() && outcome.failed.is_empty() {
            self.toast("All logging already disabled", "info");
        } else {
            finish_pref_outcome(self, outcome, "All logging disabled");
        }
    }

    fn prompt_risky_pref(&mut self, key: &str) {
        let level = risk(key);
        let mut options = ModalOptions::new("Enable risky tweak?");
        options.body = match level {
            Risk::Experimental => format!(
                "{} is marked Experimental. Experimental tweaks change scheduler or thermal behaviour and may cause instability, crashes or unexpected battery drain.",
                label(key)
            ),
            _ => format!(
                "{} is marked Advanced. Advanced tweaks change kernel behaviour that most setups do not need and can interact badly with other modules.",
                label(key)
            ),
        };
        options.icon = "i-alert".into();
        options.tone = "neutral".into();
        options.list = vec![
            format!("Risk · {}", level.label()),
            "You can undo right after applying".into(),
        ];
        options.cancel_label = "Cancel".into();
        options.confirm_label = "Turn on".into();
        options.action = Some(ModalAction::EnableRiskyPref);
        self.open_modal(options);
    }

    /// Confirms an experimental/advanced toggle after the modal was accepted.
    pub fn confirm_risky_pref_toggle(&mut self, key: &str) {
        if !is_pref_toggle(key) {
            return;
        }
        let before = pref_values(self);
        let mut after = before.clone();
        after.toggles.insert(key.to_string(), true);
        let action = format!("{} on", label(key));
        self.apply_pref_transition(before, after, &action);
    }

    /// Applies a user transition and shows the outcome toast (with Undo).
    pub fn apply_pref_transition(
        &mut self,
        before: PrefValues,
        after: PrefValues,
        label: &str,
    ) -> CommitOutcome {
        let mut after = after;
        let outcome = commit_inner(self, before, &mut after, label, true);
        finish_pref_outcome(self, outcome.clone(), label);
        outcome
    }

    /// Applies a stored snapshot (reset or preset) without rewriting its
    /// intentional values through transition conflict resolution.
    pub fn apply_pref_snapshot(
        &mut self,
        before: PrefValues,
        after: PrefValues,
        label: &str,
    ) -> CommitOutcome {
        let mut after = after;
        let outcome = commit_inner(self, before, &mut after, label, false);
        finish_pref_outcome(self, outcome.clone(), label);
        outcome
    }

    /// Reverts the most recent Preferences change once and shows the result.
    pub fn undo_prefs(&mut self) {
        let Some(undo) = self.prefs_undo.take() else {
            return;
        };
        let mut target = undo.before.clone();
        let outcome = commit_inner(
            self,
            undo.after.clone(),
            &mut target,
            &format!("Undo · {}", undo.label),
            false,
        );
        self.prefs_undo = None;
        if !outcome.failed.is_empty() {
            let names: Vec<String> = outcome.failed.iter().map(|key| label(key)).collect();
            self.toast(
                &format!("Could not apply {}", names.join(", ")),
                "alert",
            );
        } else if outcome.changed.is_empty() {
            self.toast("Nothing to undo", "info");
        } else {
            self.toast(&format!("Undone · {}", undo.label), "undo");
        }
    }

    /// Finishes a guard/boost slider gesture using the snapshot captured when
    /// the drag started.
    pub fn finish_pref_slider(&mut self, id: &str) {
        let key = match id {
            "guardTemp" | "guardBattery" | "boostDuration" => id,
            _ => return,
        };
        let Some(before) = self.prefs_slider_before.take() else {
            self.push_guard();
            self.render_guard_controls();
            return;
        };
        let after = pref_values(self);
        let action = format!("{} · {}", label(key), slider_label(key, &after));
        self.apply_pref_transition(before, after, &action);
    }

    /// Marks any pending apply as failed after the fallback timeout elapsed
    /// without a config snapshot from the daemon.
    pub fn expire_prefs_pending(&mut self) {
        let Some(pending) = self.prefs_pending.take() else {
            return;
        };
        let labels: Vec<String> = pending.entries.keys().map(|key| label(key)).collect();
        for (key, expected) in pending.entries {
            self.prefs_failed.insert(key.clone());
            self.prefs_failed_expected.insert(key, expected);
        }
        self.toast(
            &format!("Daemon did not respond · {}", labels.join(", ")),
            "alert",
        );
        self.render_prefs_ui();
    }

    /// Compares a fresh daemon config snapshot against what was pushed. Also
    /// clears earlier failures if the daemon catches up later.
    pub fn verify_prefs_pending(&mut self, config: &Map<String, Value>) {
        let mut ui_dirty = false;
        if !self.prefs_failed.is_empty() {
            let failed: Vec<String> = self.prefs_failed.iter().cloned().collect();
            let current = pref_values(self);
            for key in failed {
                let Some(expected) = self.prefs_failed_expected.get(&key).cloned() else {
                    continue;
                };
                let matches_expected = expected_matches(&key, &expected, config);
                let current_expected = expected_for(&key, &current);
                let matches_current = expected_matches(&key, &current_expected, config);
                if matches_expected || matches_current {
                    self.prefs_failed.remove(&key);
                    self.prefs_failed_expected.remove(&key);
                    ui_dirty = true;
                }
            }
        }
        let Some(pending) = self.prefs_pending.take() else {
            if ui_dirty {
                self.render_prefs_ui();
            }
            return;
        };
        let mut failed_labels: Vec<String> = Vec::new();
        for (key, expected) in &pending.entries {
            if !expected_matches(key, expected, config) {
                self.prefs_failed.insert(key.clone());
                self.prefs_failed_expected.insert(key.clone(), expected.clone());
                failed_labels.push(label(key));
            }
        }
        if failed_labels.is_empty() {
            self.toast(&format!("Daemon confirmed · {}", pending.label), "check-circle");
        } else {
            self.toast(
                &format!("Daemon did not apply · {}", failed_labels.join(", ")),
                "alert",
            );
        }
        self.render_prefs_ui();
    }

    /// Reflects group filter, only-changed view, risk/support labels, change
    /// badges and pending/failed apply status on the Preferences screen.
    pub fn render_prefs_ui(&self) {
        let values = pref_values(self);
        let changed = changed_keys(&values);
        let filter = self.prefs_filter.as_str();
        let only_changed = self.prefs_only_changed;

        dom::set_text(
            "#cpuBigCapValue",
            &host::cpu_cap_label(&values.cpu_big_cap),
        );
        dom::set_text(
            "#cpuLittleCapValue",
            &host::cpu_cap_label(&values.cpu_little_cap),
        );
        dom::set_text("#logcatBufferValue", &values.logcat_buffer);
        dom::set_text("#logcatVerbosityValue", &values.logcat_verbosity);

        for row in dom::qsa("[data-pref-key]") {
            let key = dom::get_attr_el(&row, "data-pref-key").unwrap_or_default();
            if key.is_empty() {
                continue;
            }
            let group = group_of(&key);
            let is_changed = changed.iter().any(|item| item == &key);
            let mut visible = filter == "all" || filter == group;
            if only_changed && !is_changed {
                visible = false;
            }
            dom::set_hidden_el(&row, !visible);
            dom::toggle_class(&row, "is-changed", is_changed);

            let level = risk(&key);
            dom::set_attr_el(&row, "data-risk", level.as_str());
            if let Some(chip) = dom::qs_within(&row, "[data-risk-chip]") {
                dom::set_text_el(&chip, level.label());
                let _ = chip.set_attribute("class", &format!("risk-chip is-{}", level.as_str()));
            }

            let support = pref_support(self, &key);
            let gated = feature_for(&key).is_some();
            if let Some(chip) = dom::qs_within(&row, "[data-support-chip]") {
                if gated {
                    dom::set_hidden_el(&chip, false);
                    dom::set_text_el(&chip, support.chip_label(self.host.connected));
                    let _ =
                        chip.set_attribute("class", &format!("support-chip is-{}", support.as_str()));
                } else {
                    dom::set_hidden_el(&chip, true);
                    dom::set_text_el(&chip, "");
                }
            }
            let blocked = gated && support == Support::Unsupported;
            if blocked {
                dom::set_hidden_el(&row, true);
            }
            dom::toggle_class(&row, "is-unsupported", blocked);
            if let Some(button) = dom::qs_within(&row, ".switch") {
                dom::toggle_class(&button, "is-locked", blocked);
                dom::set_attr_el(&button, "aria-disabled", if blocked { "true" } else { "false" });
                if blocked {
                    let _ = button.set_attribute("disabled", "");
                } else {
                    let _ = button.remove_attribute("disabled");
                }
            }
            if dom::get_attr_el(&row, "data-choice").is_some() {
                dom::toggle_class(&row, "is-locked", blocked);
                dom::set_attr_el(&row, "aria-disabled", if blocked { "true" } else { "false" });
            }

            if let Some(badge) = dom::qs_within(&row, "[data-apply-badge]") {
                let pending = self
                    .prefs_pending
                    .as_ref()
                    .is_some_and(|item| item.entries.contains_key(&key));
                if self.prefs_failed.contains(&key) {
                    dom::set_text_el(&badge, "Daemon did not apply");
                    let _ = badge.set_attribute("class", "apply-badge is-failed");
                    dom::set_hidden_el(&badge, false);
                } else if pending {
                    dom::set_text_el(&badge, "Applying…");
                    let _ = badge.set_attribute("class", "apply-badge is-pending");
                    dom::set_hidden_el(&badge, false);
                } else {
                    dom::set_hidden_el(&badge, true);
                    dom::set_text_el(&badge, "");
                }
            }

            if key == "walttunes" {
                if let Some(sub) = dom::by_id("prefWaltSub") {
                    let text = match support {
                        Support::Unsupported => {
                            "Requires a WALT kernel. Not available on this device."
                        }
                        Support::Supported => {
                            "Tune WALT task placement instead of scheduler tuning."
                        }
                        Support::Unknown => {
                            "Tune WALT task placement instead of scheduler tuning. Support is checked on the live device."
                        }
                    };
                    dom::set_text_el(&sub, text);
                }
            }
        }

        for section in dom::qsa("[data-pref-section]") {
            let group = dom::get_attr_el(&section, "data-pref-section").unwrap_or_default();
            let mut show = filter == "all" || filter == group;
            if show && only_changed {
                let rows = dom::qsa_within(&section, "[data-pref-key]");
                show = rows.iter().any(|row| !row.has_attribute("hidden"));
            }
            dom::set_hidden_el(&section, !show);
        }

        for chip in dom::qsa("[data-prefs-filter]") {
            let active =
                dom::get_attr_el(&chip, "data-prefs-filter").as_deref() == Some(filter);
            dom::toggle_class(&chip, "is-active", active);
            dom::set_attr_el(&chip, "aria-pressed", if active { "true" } else { "false" });
        }

        dom::set_text("#prefsChangedCount", &format!("Changed ({})", changed.len()));
        for chip in dom::qsa("[data-prefs-only-changed]") {
            dom::toggle_class(&chip, "is-active", only_changed);
            dom::set_attr_el(
                &chip,
                "aria-pressed",
                if only_changed { "true" } else { "false" },
            );
        }

        for button in dom::qsa("[data-prefs-reset-group]") {
            let group = dom::get_attr_el(&button, "data-prefs-reset-group").unwrap_or_default();
            let any = changed.iter().any(|key| group_of(key) == group);
            if any {
                let _ = button.remove_attribute("disabled");
            } else {
                let _ = button.set_attribute("disabled", "");
            }
            dom::set_attr_el(&button, "aria-disabled", if any { "false" } else { "true" });
        }

        let visible_rows = dom::qsa("[data-pref-key]")
            .iter()
            .filter(|row| !row.has_attribute("hidden"))
            .count();
        dom::set_hidden("#prefsEmpty", visible_rows > 0);

        self.render_logging_status();
    }

    /// Honest live status for the Logging group. Every value comes from the
    /// bridge read of this device; when a read is missing the rows say so
    /// instead of guessing. Nothing here changes any state.
    pub fn render_logging_status(&self) {
        let live = host_is_live(self);
        let needs_host = if self.host.connected {
            "Status unknown"
        } else {
            "Needs live host"
        };
        let available = live && self.host.logging_available;

        let services = if !live {
            needs_host.to_string()
        } else if !available {
            "Unavailable · Status unknown".to_string()
        } else {
            let states = [
                ("logd", self.host.logd_state.as_str()),
                ("traced", self.host.traced_state.as_str()),
                ("statsd", self.host.statsd_state.as_str()),
            ];
            let listed: Vec<String> = states
                .iter()
                .filter(|(_, state)| !state.is_empty())
                .map(|(name, state)| format!("{name} {state}"))
                .collect();
            if listed.is_empty() {
                "No reading".to_string()
            } else {
                listed.join(" · ")
            }
        };
        dom::set_text("#logServicesLive", &services);

        let buffer = if !live {
            needs_host.to_string()
        } else if !available {
            "Unavailable · Status unknown".to_string()
        } else {
            let mut parts: Vec<String> = Vec::new();
            if !self.host.logcat_ring.is_empty() {
                parts.push(self.host.logcat_ring.clone());
            }
            if !self.host.persist_logd_size.is_empty() {
                parts.push(format!("persist.logd.size={}", self.host.persist_logd_size));
            }
            if parts.is_empty() {
                "No reading".to_string()
            } else {
                parts.join(" · ")
            }
        };
        dom::set_text("#logBufferLive", &buffer);

        let tag = if !live {
            needs_host.to_string()
        } else if !available {
            "Unavailable · Status unknown".to_string()
        } else if self.host.persist_log_tag.is_empty() {
            "Unset · platform default".to_string()
        } else {
            let label = match self.host.persist_log_tag.as_str() {
                "W" => "Warnings",
                "E" => "Errors",
                "S" => "Silent",
                "V" => "Verbose",
                "D" => "Debug",
                "I" => "Info",
                _ => "Custom",
            };
            format!("{} · {label}", self.host.persist_log_tag)
        };
        dom::set_text("#logTagLive", &tag);

        let azenith = if !live {
            needs_host.to_string()
        } else if !available {
            "Unavailable · Status unknown".to_string()
        } else if !self.host.azenith_log_exists {
            "No AZenith log yet".to_string()
        } else {
            format!("{} on disk", human_bytes(self.host.azenith_log_bytes))
        };
        dom::set_text("#logAzenithLive", &azenith);

        let tracing = if !live {
            needs_host.to_string()
        } else if !available {
            "Unavailable · Status unknown".to_string()
        } else if self.host.tracing_on.is_empty() {
            "No reading".to_string()
        } else if self.host.tracing_on == "0" {
            "tracing_on=0 · tracing stopped".to_string()
        } else {
            format!("tracing_on={} · tracing active", self.host.tracing_on)
        };
        dom::set_text("#logTracingLive", &tracing);

        let auditd = if !live {
            needs_host.to_string()
        } else if !available {
            "Unavailable · Status unknown".to_string()
        } else if self.host.auditd_state.is_empty() {
            "No reading".to_string()
        } else {
            format!("auditd {}", self.host.auditd_state)
        };
        dom::set_text("#logAuditLive", &auditd);

        let kernel = if !live {
            needs_host.to_string()
        } else if !available {
            "Unavailable · Status unknown".to_string()
        } else {
            let mut parts: Vec<String> = Vec::new();
            let levels = self
                .host
                .printk_levels
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            if !levels.is_empty() {
                parts.push(format!("printk {levels}"));
            }
            let dmesg = self.host.dmesg_restrict.trim();
            if !dmesg.is_empty() {
                parts.push(format!("dmesg_restrict={dmesg}"));
            }
            if parts.is_empty() {
                "No reading".to_string()
            } else {
                parts.join(" · ")
            }
        };
        dom::set_text("#logKernelLive", &kernel);
    }

    /// Renders the saved Preferences presets under the toolbar.
    pub fn render_prefs_presets(&self) {
        let html: String = self
            .prefs_presets
            .iter()
            .map(|preset| {
                let name = dom::html_escape(&preset.name);
                let summary = dom::html_escape(&preset_summary(preset));
                format!(
                    r##"<div class="prefs-preset-card">
  <button class="prefs-preset-main" type="button" data-prefs-preset="{}" aria-label="Apply {} preference preset">
    <span class="prefs-preset-icon"><svg class="i"><use href="#i-sliders"/></svg></span>
    <span class="prefs-preset-copy"><strong>{}</strong><small>{}</small></span>
  </button>
  <button class="prefs-preset-del" type="button" data-prefs-preset-delete="{}" aria-label="Delete {} preset" title="Delete preset"><svg class="i"><use href="#i-x"/></svg></button>
</div>"##,
                    name, name, name, summary, name, name
                )
            })
            .collect();
        dom::set_html("#prefsPresetGrid", &html);
        let empty = self.prefs_presets.is_empty();
        dom::set_hidden("#prefsPresetGrid", empty);
        dom::set_hidden("#prefsPresetEmpty", !empty);
    }

    /// Live context on the Guard and Boost cards. Shows real telemetry only
    /// while the host is live; cached or missing data is labelled honestly.
    pub fn render_guard_live_context(&self) {
        let live = host_is_live(self);
        let needs_host = if self.host.connected {
            "Status unknown"
        } else {
            "Needs live host"
        };
        let temp_text = if !live {
            needs_host.to_string()
        } else if self.host.temperature > 0.0 && self.host.temperature.is_finite() {
            format!("Now {:.0}°C", self.host.temperature)
        } else {
            "No reading".to_string()
        };
        let battery_text = if !live {
            needs_host.to_string()
        } else if self.host.battery >= 0 {
            format!("Now {}%", self.host.battery)
        } else {
            "No reading".to_string()
        };
        dom::set_text("#guardTempLive", &temp_text);
        dom::set_text("#guardBatteryLive", &battery_text);

        let boost_text = if !live {
            needs_host.to_string()
        } else {
            let guard_on = self
                .parity
                .toggles
                .get("thermalGuard")
                .copied()
                .unwrap_or(false);
            let temp_ok = self.host.temperature > 0.0 && self.host.temperature.is_finite();
            let battery_ok = self.host.battery >= 0;
            if !guard_on {
                "Guard off · no limits checked".to_string()
            } else if temp_ok && self.host.temperature >= self.parity.guard_temp {
                format!(
                    "Above guard limit · {:.0}°C ≥ {:.0}°C",
                    self.host.temperature, self.parity.guard_temp
                )
            } else if battery_ok && f64::from(self.host.battery) <= self.parity.guard_battery {
                format!(
                    "Battery below guard · {}% ≤ {:.0}%",
                    self.host.battery, self.parity.guard_battery
                )
            } else if temp_ok && battery_ok {
                format!(
                    "Within limits now · {:.0}°C · {}%",
                    self.host.temperature, self.host.battery
                )
            } else {
                "No reading".to_string()
            }
        };
        dom::set_text("#boostLive", &boost_text);

        // GPU OPP table summary: every number comes from the kernel table read
        // by the bridge. When it could not be read the row stays honest.
        let opp_text = if !live {
            needs_host.to_string()
        } else if self.host.gpu_opps.is_empty() {
            "OPP table unavailable · Status unknown".to_string()
        } else {
            let mut sorted: Vec<&crate::state::GpuOppInfo> = self.host.gpu_opps.iter().collect();
            sorted.sort_by_key(|opp| opp.freq_mhz);
            let low = sorted.first().map(|opp| opp.freq_mhz).unwrap_or(0);
            let high = sorted.last().map(|opp| opp.freq_mhz).unwrap_or(0);
            let mut text = format!(
                "{} OPP rows · {}–{} MHz",
                self.host.gpu_opps.len(),
                low,
                high
            );
            let mut min_v = f64::INFINITY;
            let mut max_v = f64::NEG_INFINITY;
            for opp in &self.host.gpu_opps {
                if opp.volt_mv > 0.0 && opp.volt_mv.is_finite() {
                    min_v = min_v.min(opp.volt_mv);
                    max_v = max_v.max(opp.volt_mv);
                }
            }
            if min_v.is_finite() && max_v.is_finite() {
                if (max_v - min_v).abs() < 0.05 {
                    text.push_str(&format!(" · {:.1} mV", max_v));
                } else {
                    text.push_str(&format!(" · {:.1}–{:.1} mV", min_v, max_v));
                }
            }
            text
        };
        dom::set_text("#gpuOppLive", &opp_text);

        let gpu_clock_text = if !live {
            needs_host.to_string()
        } else if self.host.gpu_freq_mhz > 0.0 && self.host.gpu_freq_mhz.is_finite() {
            format!("Live GPU {:.0} MHz", self.host.gpu_freq_mhz)
        } else {
            "Live GPU clock unavailable".to_string()
        };
        dom::set_text("#gpuLiveClock", &gpu_clock_text);

        let gpu_temp_text = if !live {
            needs_host.to_string()
        } else if self.host.gpu_temp > 0.0 && self.host.gpu_temp.is_finite() {
            format!("GPU {:.0}°C", self.host.gpu_temp)
        } else {
            "GPU temperature unavailable".to_string()
        };
        dom::set_text("#gpuLiveTemp", &gpu_temp_text);

        let cap_context = |cluster: Option<&crate::state::CpuCluster>, cap: &str| -> String {
            if !live {
                return needs_host.to_string();
            }
            let Some(cluster) = cluster else {
                return "Cluster frequencies unavailable · Status unknown".to_string();
            };
            if cluster.freqs_khz.is_empty() || cluster.max_khz == 0 {
                return "Cluster frequencies unavailable · Status unknown".to_string();
            }
            format!(
                "Kernel max {} · cap {}",
                host::cpu_khz_label(cluster.max_khz),
                host::cpu_cap_label(cap)
            )
        };
        dom::set_text(
            "#cpuBigCapLive",
            &cap_context(
                self.host.big_cpu_cluster(),
                &self.parity.cpu_big_cap,
            ),
        );
        dom::set_text(
            "#cpuLittleCapLive",
            &cap_context(
                self.host.little_cpu_cluster(),
                &self.parity.cpu_little_cap,
            ),
        );

        self.render_logging_status();
    }

    pub fn prompt_save_prefs_preset(&mut self) {
        let mut options = ModalOptions::new("Save Preferences preset");
        options.body =
            "Save all Preference tweaks, the GPU cap, guard limits and boost duration as a preset on this device."
                .into();
        options.icon = "i-sliders".into();
        options.tone = "neutral".into();
        options.input = Some(ModalInput {
            value: String::new(),
            placeholder: "Preset name".into(),
            max_length: 24,
            label: "Preset name".into(),
        });
        options.cancel_label = "Cancel".into();
        options.confirm_label = "Save preset".into();
        options.action = Some(ModalAction::SavePrefsPreset);
        self.open_modal(options);
    }

    /// Saves the current Preferences state as a named preset. `Ok(true)` means
    /// it was persisted; `Ok(false)` means it only lives in this session.
    pub fn save_prefs_preset(&mut self, raw_name: &str) -> Result<bool, String> {
        let name = clean_preset_name(raw_name);
        if name.is_empty() {
            return Err("Name cannot be empty".into());
        }
        if self
            .prefs_presets
            .iter()
            .any(|preset| preset.name.eq_ignore_ascii_case(&name))
        {
            return Err("That name is already in use".into());
        }
        if self.prefs_presets.len() >= MAX_PRESETS {
            return Err("Preset limit reached · delete one first".into());
        }
        let preset = PrefsPreset {
            name: name.clone(),
            values: pref_values(self),
        };
        let Some(preset) = sanitize_preset(preset) else {
            return Err("Could not save that preset".into());
        };
        self.prefs_presets.push(preset);
        let persisted = self.persist_prefs_presets();
        self.render_prefs_presets();
        Ok(persisted)
    }

    pub fn delete_prefs_preset(&mut self, name: &str) {
        let Some(index) = self
            .prefs_presets
            .iter()
            .position(|preset| preset.name == name)
        else {
            return;
        };
        self.prefs_presets.remove(index);
        let persisted = self.persist_prefs_presets();
        if self.prefs_presets.is_empty() {
            host::clear_prefs_presets();
        }
        self.render_prefs_presets();
        self.toast(
            &if persisted {
                format!("Preset deleted · {name}")
            } else {
                "Preset removed — storage could not be updated".to_string()
            },
            "trash",
        );
    }

    pub(crate) fn persist_prefs_presets(&self) -> bool {
        let Some(raw) = encode_presets(&self.prefs_presets) else {
            return false;
        };
        host::save_prefs_presets_raw(&raw)
    }

    pub fn load_prefs_presets(&mut self) {
        let Some(raw) = host::load_prefs_presets_raw() else {
            self.prefs_presets.clear();
            return;
        };
        self.prefs_presets = decode_presets(&raw);
    }

    /// Applies a saved preset, asking first when it would switch on an
    /// experimental or advanced tweak that is currently off.
    pub fn request_apply_prefs_preset(&mut self, name: &str) {
        let Some(preset) = self
            .prefs_presets
            .iter()
            .find(|preset| preset.name == name)
            .cloned()
        else {
            self.toast("Preset not found", "alert");
            return;
        };
        let before = pref_values(self);
        let after = normalize_values(preset.values.clone());
        let risky: Vec<String> = PREF_TOGGLES
            .iter()
            .filter(|key| {
                !toggle_on(&before, key)
                    && toggle_on(&after, key)
                    && risk(key) != Risk::Safe
            })
            .map(|key| format!("{} · {}", label(key), risk(key).label()))
            .collect();
        if !risky.is_empty() {
            self.pending_risky_preset = Some(name.to_string());
            let mut options = ModalOptions::new("Enable risky tweaks?");
            options.body = format!(
                "The preset \"{}\" switches on tweaks that can affect stability or thermals.",
                preset.name
            );
            options.icon = "i-alert".into();
            options.tone = "neutral".into();
            options.list = risky;
            options.cancel_label = "Cancel".into();
            options.confirm_label = "Apply preset".into();
            options.action = Some(ModalAction::EnableRiskyPref);
            self.open_modal(options);
            return;
        }
        self.apply_prefs_preset_direct(name);
    }

    /// Applies a preset snapshot without further confirmation.
    pub fn apply_prefs_preset_direct(&mut self, name: &str) {
        let Some(preset) = self
            .prefs_presets
            .iter()
            .find(|preset| preset.name == name)
            .cloned()
        else {
            self.toast("Preset not found", "alert");
            return;
        };
        let before = pref_values(self);
        let after = normalize_values(preset.values);
        let action = format!("Preset · {}", preset.name);
        let outcome = self.apply_pref_snapshot(before, after, &action);
        if outcome.changed.is_empty() && outcome.notes.is_empty() {
            self.toast("Preset already applied", "check");
        }
    }

    /// Global reset prompt that lists exactly which items will be restored.
    pub fn confirm_reset_preferences(&mut self) {
        let before = pref_values(self);
        let after = default_pref_values();
        let changed = diff_keys(&before, &after);
        if changed.is_empty() {
            self.toast("Preferences already at defaults", "check");
            return;
        }
        let items: Vec<String> = changed.iter().map(|key| label(key)).collect();
        let mut options = ModalOptions::new("Reset preferences?");
        options.body = format!(
            "Restore {} changed preference{} to defaults? The daemon is updated immediately.",
            items.len(),
            if items.len() == 1 { "" } else { "s" }
        );
        options.icon = "i-rotate".into();
        options.tone = "neutral".into();
        options.list = items;
        options.cancel_label = "Cancel".into();
        options.confirm_label = "Reset preferences".into();
        options.action = Some(ModalAction::ResetPreferences);
        self.open_modal(options);
    }

    /// Per-group reset prompt naming the changed items in that group only.
    pub fn confirm_reset_prefs_group(&mut self, group: &str) {
        let Some(info) = group_info(group) else {
            return;
        };
        let before = pref_values(self);
        let after = reset_group_values(&before, group);
        let changed = diff_keys(&before, &after);
        if changed.is_empty() {
            self.toast(&format!("{} already at defaults", info.label), "check");
            return;
        }
        let items: Vec<String> = changed.iter().map(|key| label(key)).collect();
        self.pending_prefs_group = Some(group.to_string());
        let mut options = ModalOptions::new(&format!("Reset {}?", info.label));
        options.body = format!(
            "Restore {} changed item{} in this group to defaults?",
            items.len(),
            if items.len() == 1 { "" } else { "s" }
        );
        options.icon = "i-rotate".into();
        options.tone = "neutral".into();
        options.list = items;
        options.cancel_label = "Cancel".into();
        options.confirm_label = "Reset group".into();
        options.action = Some(ModalAction::ResetPrefsGroup);
        self.open_modal(options);
    }

    /// Applies the global reset after confirmation.
    pub fn reset_preferences(&mut self) {
        let before = pref_values(self);
        let after = default_pref_values();
        let outcome = self.apply_pref_snapshot(before, after, "Reset preferences");
        if outcome.changed.is_empty() && outcome.notes.is_empty() {
            self.toast("Preferences already at defaults", "check");
        }
    }

    /// Applies a per-group reset after confirmation.
    pub fn reset_prefs_group(&mut self, group: &str) {
        let Some(info) = group_info(group) else {
            return;
        };
        let before = pref_values(self);
        let after = reset_group_values(&before, group);
        let action = format!("Reset {}", info.label);
        let outcome = self.apply_pref_snapshot(before, after, &action);
        if outcome.changed.is_empty() && outcome.notes.is_empty() {
            self.toast(&format!("{} already at defaults", info.label), "check");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn values_with(pairs: &[(&str, bool)]) -> PrefValues {
        let mut values = default_pref_values();
        for (key, value) in pairs {
            values.toggles.insert((*key).to_string(), *value);
        }
        values
    }

    #[test]
    fn keys_and_groups_are_consistent() {
        assert_eq!(PREF_KEYS.len(), 33);
        assert_eq!(PREF_TOGGLES.len(), 25);
        let mut seen = std::collections::HashSet::new();
        for key in PREF_KEYS {
            assert!(seen.insert(key), "duplicate key {key}");
            assert!(
                group_info(group_of(key)).is_some(),
                "key {key} maps to an unknown group"
            );
            if !is_pref_toggle(key) {
                assert!(matches!(
                    key,
                    "gpuPowerCap"
                        | "cpuBigCap"
                        | "cpuLittleCap"
                        | "guardTemp"
                        | "guardBattery"
                        | "boostDuration"
                        | "logcatBuffer"
                        | "logcatVerbosity"
                ));
            }
        }
        assert_eq!(group_of("cpuBigCap"), "cpu");
        assert_eq!(group_of("cpuLittleCap"), "cpu");
        assert_eq!(group_of("logcatBuffer"), "logging");
        assert_eq!(group_of("logcatVerbosity"), "logging");
        assert_eq!(group_of("verboseLogging"), "logging");
        assert!(is_pref_toggle("verboseLogging"));
        assert!(!is_pref_toggle("logcatBuffer"));
        assert!(!is_pref_toggle("logcatVerbosity"));
        for group in PREF_GROUPS {
            assert!(PREF_KEYS.iter().any(|key| group_of(key) == group.key));
            assert!(!group.label.is_empty() && !group.icon.is_empty());
        }
        for key in PREF_TOGGLES {
            assert!(data::default_toggles().contains_key(key), "no default for {key}");
        }
    }

    #[test]
    fn defaults_match_the_ui_contract() {
        let defaults = default_pref_values();
        assert_eq!(defaults.gpu_power_cap, "Disabled");
        assert_eq!(defaults.cpu_big_cap, "Disabled");
        assert_eq!(defaults.cpu_little_cap, "Disabled");
        assert_eq!(defaults.guard_temp, 45.0);
        assert_eq!(defaults.guard_battery, 15.0);
        assert_eq!(defaults.boost_duration, 25.0);
        assert_eq!(defaults.logcat_buffer, "Default");
        assert_eq!(defaults.logcat_verbosity, "Default");
        assert_eq!(defaults.toggles.get("prefSchedulerTuning"), Some(&false));
        assert_eq!(defaults.toggles.get("walttunes"), Some(&false));
        assert_eq!(defaults.toggles.get("thermalGuard"), Some(&true));
        assert_eq!(defaults.toggles.get("prefExternalThermal"), Some(&false));
        assert_eq!(defaults.toggles.get("prefDynamicGpuCap"), Some(&false));
        assert_eq!(defaults.toggles.get("prefSurfaceFlingerLatency"), Some(&false));
        assert_eq!(defaults.toggles.get("prefGpuScheduling"), Some(&false));
        assert!(changed_keys(&defaults).is_empty());
    }

    #[test]
    fn normalize_fills_missing_toggles_and_clamps_ranges() {
        let partial: PrefValues = serde_json::from_str(
            r#"{"toggles":{"walttunes":true},"gpu_power_cap":"900","cpu_big_cap":"2000000","cpu_little_cap":"fast","guard_temp":99.0,"guard_battery":0.0,"boost_duration":999.0}"#,
        )
        .expect("partial values parse");
        let clean = normalize_values(partial);
        assert_eq!(clean.toggles.len(), 25);
        assert_eq!(clean.toggles.get("walttunes"), Some(&true));
        assert_eq!(clean.toggles.get("prefSchedulerTuning"), Some(&false));
        assert_eq!(clean.gpu_power_cap, "900 MHz");
        assert_eq!(clean.cpu_big_cap, "2000000");
        assert_eq!(clean.cpu_little_cap, "Disabled");
        assert_eq!(clean.guard_temp, 55.0);
        assert_eq!(clean.guard_battery, 5.0);
        assert_eq!(clean.boost_duration, 60.0);

        let mut broken = default_pref_values();
        broken.guard_temp = f64::NAN;
        broken.boost_duration = f64::INFINITY;
        let clean = normalize_values(broken);
        assert_eq!(clean.guard_temp, 45.0);
        assert_eq!(clean.boost_duration, 25.0);
    }

    #[test]
    fn logcat_sanitizers_normalize_to_canonical_labels() {
        assert_eq!(sanitize_logcat_buffer(""), "Default");
        assert_eq!(sanitize_logcat_buffer("Default"), "Default");
        assert_eq!(sanitize_logcat_buffer("64kb"), "64 KB");
        assert_eq!(sanitize_logcat_buffer("64K"), "64 KB");
        assert_eq!(sanitize_logcat_buffer("256 KB"), "256 KB");
        assert_eq!(sanitize_logcat_buffer("1m"), "1 MB");
        assert_eq!(sanitize_logcat_buffer("1024KB"), "1 MB");
        assert_eq!(sanitize_logcat_buffer("4 MB"), "4 MB");
        assert_eq!(sanitize_logcat_buffer("lots"), "Default");

        assert_eq!(sanitize_logcat_verbosity(""), "Default");
        assert_eq!(sanitize_logcat_verbosity("w"), "Warnings");
        assert_eq!(sanitize_logcat_verbosity("Warnings"), "Warnings");
        assert_eq!(sanitize_logcat_verbosity("ERR"), "Errors");
        assert_eq!(sanitize_logcat_verbosity("silent"), "Silent");
        assert_eq!(sanitize_logcat_verbosity("loud"), "Default");

        let partial: PrefValues = serde_json::from_str(
            r#"{"logcat_buffer":"256k","logcat_verbosity":"e"}"#,
        )
        .expect("partial values parse");
        let clean = normalize_values(partial);
        assert_eq!(clean.logcat_buffer, "256 KB");
        assert_eq!(clean.logcat_verbosity, "Errors");
        assert_eq!(human_bytes(0.0), "0 B");
        assert_eq!(human_bytes(512.0), "512 B");
        assert_eq!(human_bytes(1536.0), "1.5 KB");
        assert_eq!(human_bytes(2.5 * 1024.0 * 1024.0), "2.5 MB");
    }

    #[test]
    fn gpu_cap_sanitizer_handles_config_spellings() {
        assert_eq!(sanitize_gpu_cap(""), "Disabled");
        assert_eq!(sanitize_gpu_cap("default"), "Disabled");
        assert_eq!(sanitize_gpu_cap("Disabled"), "Disabled");
        assert_eq!(sanitize_gpu_cap("900"), "900 MHz");
        assert_eq!(sanitize_gpu_cap("900 MHz"), "900 MHz");
        assert_eq!(sanitize_gpu_cap(" 1003 "), "1003 MHz");
        assert_eq!(sanitize_gpu_cap("10"), "50 MHz");
        assert_eq!(sanitize_gpu_cap("99999"), "5000 MHz");
        assert_eq!(sanitize_gpu_cap("fast"), "Disabled");
    }

    #[test]
    fn cpu_cap_sanitizer_accepts_only_disabled_or_positive_khz() {
        assert_eq!(sanitize_cpu_cap(""), "Disabled");
        assert_eq!(sanitize_cpu_cap("default"), "Disabled");
        assert_eq!(sanitize_cpu_cap("Disabled"), "Disabled");
        assert_eq!(sanitize_cpu_cap(" 2000000 "), "2000000");
        assert_eq!(sanitize_cpu_cap("0"), "Disabled");
        assert_eq!(sanitize_cpu_cap("-1500000"), "Disabled");
        assert_eq!(sanitize_cpu_cap("2000 MHz"), "Disabled");
        assert_eq!(sanitize_cpu_cap("fast"), "Disabled");
    }

    #[test]
    fn transition_conflicts_resolve_newly_enabled_pairs_only() {
        // Scheduler tuning wins when both turn on together.
        let before = values_with(&[("prefSchedulerTuning", false), ("walttunes", false)]);
        let mut after = values_with(&[("prefSchedulerTuning", true), ("walttunes", true)]);
        let notes = resolve_transition_conflicts(&before, &mut after);
        assert_eq!(after.toggles.get("walttunes"), Some(&false));
        assert_eq!(after.toggles.get("prefSchedulerTuning"), Some(&true));
        assert_eq!(notes.len(), 1);

        // A pre-existing conflict is left untouched when an unrelated key flips.
        let before = values_with(&[("prefSchedulerTuning", true), ("walttunes", true)]);
        let mut after = before.clone();
        after.toggles.insert("prefKsm".into(), true);
        let notes = resolve_transition_conflicts(&before, &mut after);
        assert!(notes.is_empty());
        assert_eq!(after.toggles.get("walttunes"), Some(&true));

        // Turning on WALT while Scheduler tuning is already on turns Scheduler off.
        let before = values_with(&[("prefSchedulerTuning", true), ("walttunes", false)]);
        let mut after = before.clone();
        after.toggles.insert("walttunes".into(), true);
        let notes = resolve_transition_conflicts(&before, &mut after);
        assert_eq!(after.toggles.get("prefSchedulerTuning"), Some(&false));
        assert_eq!(after.toggles.get("walttunes"), Some(&true));
        assert!(notes[0].contains("conflicts"));
    }

    #[test]
    fn transition_conflicts_follow_thermal_priority() {
        // External thermal wins over the guard when it turns on.
        let before = values_with(&[
            ("prefDisableThermal", false),
            ("prefExternalThermal", false),
            ("thermalGuard", true),
        ]);
        let mut after = before.clone();
        after.toggles.insert("prefExternalThermal".into(), true);
        let notes = resolve_transition_conflicts(&before, &mut after);
        assert_eq!(after.toggles.get("prefExternalThermal"), Some(&true));
        assert_eq!(after.toggles.get("thermalGuard"), Some(&false));
        assert_eq!(notes.len(), 1);

        // Disable thermal wins over both.
        let before = values_with(&[
            ("prefDisableThermal", false),
            ("prefExternalThermal", true),
            ("thermalGuard", true),
        ]);
        let mut after = before.clone();
        after.toggles.insert("prefDisableThermal".into(), true);
        let notes = resolve_transition_conflicts(&before, &mut after);
        assert_eq!(after.toggles.get("prefDisableThermal"), Some(&true));
        assert_eq!(after.toggles.get("prefExternalThermal"), Some(&false));
        assert_eq!(after.toggles.get("thermalGuard"), Some(&false));
        assert_eq!(notes.len(), 2);

        // Turning both external thermal and the guard on together keeps the
        // higher-priority owner (external thermal) and drops the guard.
        let before = values_with(&[
            ("prefDisableThermal", false),
            ("prefExternalThermal", false),
            ("thermalGuard", false),
        ]);
        let mut after = default_pref_values();
        after.toggles.insert("prefExternalThermal".into(), true);
        after.toggles.insert("thermalGuard".into(), true);
        let notes = resolve_transition_conflicts(&before, &mut after);
        assert_eq!(after.toggles.get("prefExternalThermal"), Some(&true));
        assert_eq!(after.toggles.get("thermalGuard"), Some(&false));
        assert!(notes.iter().any(|note| note.contains("conflicts")));

        // A pre-existing thermal overlap is left alone when an unrelated key flips.
        let mut before = default_pref_values();
        before.toggles.insert("prefExternalThermal".into(), true);
        before.toggles.insert("thermalGuard".into(), true);
        let mut after = before.clone();
        after.toggles.insert("prefKsm".into(), true);
        let notes = resolve_transition_conflicts(&before, &mut after);
        assert!(notes.is_empty());
        assert_eq!(after.toggles.get("prefExternalThermal"), Some(&true));
        assert_eq!(after.toggles.get("thermalGuard"), Some(&true));
    }

    #[test]
    fn transition_conflicts_cover_gpu_cap_and_memory() {
        // Turning Dynamic GPU cap on clears an explicit cap.
        let before = values_with(&[("prefDynamicGpuCap", false)]);
        let mut after = before.clone();
        after.toggles.insert("prefDynamicGpuCap".into(), true);
        after.gpu_power_cap = "900 MHz".into();
        let notes = resolve_transition_conflicts(&before, &mut after);
        assert_eq!(after.gpu_power_cap, "Disabled");
        assert_eq!(notes.len(), 1);

        // Game Memory Preset wins over a newly enabled KSM.
        let before = values_with(&[("prefKsm", false), ("prefGameMemoryPreset", true)]);
        let mut after = before.clone();
        after.toggles.insert("prefKsm".into(), true);
        let notes = resolve_transition_conflicts(&before, &mut after);
        assert_eq!(after.toggles.get("prefKsm"), Some(&false));
        assert!(notes[0].contains("Game memory preset"));

        // Both newly on: Game Memory Preset wins.
        let before = values_with(&[("prefKsm", false), ("prefGameMemoryPreset", false)]);
        let mut after = before.clone();
        after.toggles.insert("prefKsm".into(), true);
        after.toggles.insert("prefGameMemoryPreset".into(), true);
        resolve_transition_conflicts(&before, &mut after);
        assert_eq!(after.toggles.get("prefKsm"), Some(&false));
        assert_eq!(after.toggles.get("prefGameMemoryPreset"), Some(&true));

        // Launch boost off note.
        let before = values_with(&[("gameLaunchBoost", true)]);
        let mut after = before.clone();
        after.toggles.insert("gameLaunchBoost".into(), false);
        let notes = resolve_transition_conflicts(&before, &mut after);
        assert!(notes[0].contains("Boost duration locked"));
    }

    #[test]
    fn diff_and_group_reset_work_per_key() {
        let before = default_pref_values();
        let mut after = before.clone();
        after.toggles.insert("prefKsm".into(), true);
        after.guard_temp = 50.0;
        after.gpu_power_cap = "900 MHz".into();
        let changed = diff_keys(&before, &after);
        assert_eq!(changed, vec!["gpuPowerCap", "prefKsm", "guardTemp"]);

        let memory = reset_group_values(&after, "memory");
        assert_eq!(memory.toggles.get("prefKsm"), Some(&false));
        assert_eq!(memory.guard_temp, 50.0);
        assert_eq!(memory.gpu_power_cap, "900 MHz");

        let thermal = reset_group_values(&after, "thermal");
        assert_eq!(thermal.guard_temp, 45.0);
        assert_eq!(thermal.toggles.get("prefKsm"), Some(&true));

        let mut with_caps = before.clone();
        with_caps.cpu_big_cap = "2000000".into();
        with_caps.cpu_little_cap = "1700000".into();
        let changed = diff_keys(&before, &with_caps);
        assert_eq!(changed, vec!["cpuBigCap", "cpuLittleCap"]);
        let cpu_reset = reset_group_values(&with_caps, "cpu");
        assert_eq!(cpu_reset.cpu_big_cap, "Disabled");
        assert_eq!(cpu_reset.cpu_little_cap, "Disabled");
        let gpu_reset = reset_group_values(&with_caps, "gpu");
        assert_eq!(gpu_reset.cpu_big_cap, "2000000");

        let mut with_logcat = before.clone();
        with_logcat.logcat_buffer = "256 KB".into();
        with_logcat.logcat_verbosity = "Warnings".into();
        let changed = diff_keys(&before, &with_logcat);
        assert_eq!(changed, vec!["logcatBuffer", "logcatVerbosity"]);
        let logging_reset = reset_group_values(&with_logcat, "logging");
        assert_eq!(logging_reset.logcat_buffer, "Default");
        assert_eq!(logging_reset.logcat_verbosity, "Default");
        let cpu_reset = reset_group_values(&with_logcat, "cpu");
        assert_eq!(cpu_reset.logcat_buffer, "256 KB");
        assert_eq!(cpu_reset.logcat_verbosity, "Warnings");
    }

    #[test]
    fn presets_sanitize_drop_bad_entries_and_roundtrip() {
        let raw = serde_json::json!([
            { "name": "  Night   play ", "values": { "toggles": { "walttunes": true }, "guard_temp": 90.0 } },
            { "name": "night play", "values": {} },
            { "name": "", "values": {} },
            "not an object"
        ]);
        let (presets, rejected) = sanitize_preset_values(raw.as_array().unwrap());
        assert_eq!(presets.len(), 1);
        assert_eq!(rejected, 3);
        assert_eq!(presets[0].name, "Night play");
        assert_eq!(presets[0].values.toggles.get("walttunes"), Some(&true));
        assert_eq!(presets[0].values.toggles.len(), 25);
        assert_eq!(presets[0].values.guard_temp, 55.0);
        assert!(preset_summary(&presets[0]).contains("changed"));

        let encoded = encode_presets(&presets).expect("encodes");
        let decoded = decode_presets(&encoded);
        assert_eq!(decoded, presets);

        let mut many = Vec::new();
        for index in 0..9 {
            many.push(PrefsPreset {
                name: format!("Preset {index}"),
                values: PrefValues::default(),
            });
        }
        let encoded = encode_presets(&many).expect("encodes capped");
        assert_eq!(decode_presets(&encoded).len(), MAX_PRESETS);
    }

    #[test]
    fn expected_matches_checks_toggles_numbers_and_gpu_cap() {
        let config: Map<String, Value> = serde_json::from_str(
            r#"{"schedtunes":"true","walttunes":false,"thermal_guard_temp":"47","launch_boost_duration":30,"gpu_cap":"900","cpu_big_cap":"2000000","cpu_little_cap":"Disabled","logcat_buffer":"256 KB","logcat_verbosity":"Errors"}"#,
        )
        .expect("config json");

        assert!(expected_matches(
            "prefSchedulerTuning",
            &Expected::Bool(true),
            &config
        ));
        assert!(!expected_matches(
            "prefSchedulerTuning",
            &Expected::Bool(false),
            &config
        ));
        assert!(expected_matches("walttunes", &Expected::Bool(false), &config));
        assert!(expected_matches("guardTemp", &Expected::Num(47.0), &config));
        assert!(!expected_matches("guardTemp", &Expected::Num(45.0), &config));
        assert!(expected_matches(
            "boostDuration",
            &Expected::Num(30.0),
            &config
        ));
        assert!(expected_matches(
            "gpuPowerCap",
            &Expected::Text("900 MHz".into()),
            &config
        ));
        assert!(!expected_matches(
            "gpuPowerCap",
            &Expected::Text("Disabled".into()),
            &config
        ));
        assert!(!expected_matches(
            "guardBattery",
            &Expected::Num(15.0),
            &config
        ));
        assert!(expected_matches(
            "cpuBigCap",
            &Expected::Text("2000000".into()),
            &config
        ));
        assert!(!expected_matches(
            "cpuBigCap",
            &Expected::Text("1800000".into()),
            &config
        ));
        assert!(expected_matches(
            "cpuLittleCap",
            &Expected::Text("Disabled".into()),
            &config
        ));
        assert!(!expected_matches(
            "cpuLittleCap",
            &Expected::Text("1700000".into()),
            &config
        ));
        assert!(expected_matches(
            "logcatBuffer",
            &Expected::Text("256 KB".into()),
            &config
        ));
        assert!(expected_matches(
            "logcatBuffer",
            &Expected::Text("256k".into()),
            &config
        ));
        assert!(!expected_matches(
            "logcatBuffer",
            &Expected::Text("4 MB".into()),
            &config
        ));
        assert!(expected_matches(
            "logcatVerbosity",
            &Expected::Text("Errors".into()),
            &config
        ));
        assert!(expected_matches(
            "logcatVerbosity",
            &Expected::Text("e".into()),
            &config
        ));
        assert!(!expected_matches(
            "logcatVerbosity",
            &Expected::Text("Default".into()),
            &config
        ));
    }

    #[test]
    fn support_chip_copy_is_honest() {
        assert_eq!(Support::Unsupported.chip_label(true), "Not supported on this device");
        assert_eq!(Support::Unknown.chip_label(false), "Needs live host");
        assert_eq!(Support::Unknown.chip_label(true), "Status unknown");
        assert_eq!(
            feature_for("walttunes"),
            Some("walt")
        );
        assert_eq!(feature_for("prefSchedulerTuning"), Some("schedtune"));
        assert_eq!(feature_for("prefDisableAnisotropic"), Some("gedAniso"));
        assert_eq!(feature_for("prefHighTouchPolling"), Some("touchRate"));
        assert_eq!(feature_for("cpuBigCap"), Some("cpuFreqs"));
        assert_eq!(feature_for("cpuLittleCap"), Some("cpuFreqs"));
    }

    #[test]
    fn risk_labels_match_the_contract() {
        assert_eq!(risk("prefDisableThermal"), Risk::Experimental);
        assert_eq!(risk("prefUe4ThreadAffinity"), Risk::Experimental);
        assert_eq!(risk("prefDisableTracing"), Risk::Advanced);
        assert_eq!(risk("cpuBigCap"), Risk::Advanced);
        assert_eq!(risk("cpuLittleCap"), Risk::Advanced);
        assert_eq!(risk("logcatBuffer"), Risk::Advanced);
        assert_eq!(risk("logcatVerbosity"), Risk::Advanced);
        assert_eq!(risk("prefKsm"), Risk::Safe);
        assert_eq!(risk("prefSchedulerTuning"), Risk::Safe);
    }
}
