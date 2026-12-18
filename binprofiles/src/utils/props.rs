//! System property access and user configuration flags (`config.json` via `archconfig`).
//!
//! `getprop` / `setprop` go through bionic directly (see `crate::android_ffi`)
//! instead of spawning their binaries. `resetprop` still spawns, because only
//! the Magisk/KSU tool can delete properties and override `ro.*` ones.

use crate::android_ffi;
use crate::utils::logging::log_error;
use archconfig::AZenithConfig;
use std::fs;
use std::sync::OnceLock;

pub const CONFIG_PATH: &str = "/data/adb/.config/AZenith";

/// Per-session override file written by archdaemon while a game with
/// non-default per-game tweaks is active. Lines are `key=value`, where value
/// is `on|off` for switches or a kHz ceiling / `Disabled` for CPU caps.
pub const SESSION_OVERRIDES_PATH: &str = "/data/adb/.config/AZenith/session_overrides";

static CACHED_CFG: OnceLock<AZenithConfig> = OnceLock::new();

/// Access the cached `AZenithConfig` loaded once per one-shot invocation.
pub fn cfg() -> &'static AZenithConfig {
    CACHED_CFG.get_or_init(archconfig::load)
}

/// Returns the property value, or `""` when unset/empty.
pub fn getprop(key: &str) -> String {
    android_ffi::prop_get(key).unwrap_or_default()
}

pub fn resetprop(key: &str, val: &str) {
    use std::process::Command;

    let status = if val.is_empty() {
        Command::new("resetprop").arg("--delete").arg(key).status()
    } else {
        Command::new("resetprop").arg(key).arg(val).status()
    };

    if let Err(e) = status {
        log_error("prop", &format!("resetprop failed key={} err={}", key, e));
    }
}

pub fn setprop(key: &str, val: &str) {
    if !android_ffi::prop_set(key, val) {
        log_error("prop", &format!("setprop failed key={} value={}", key, val));
    }
}

/// Returns the first non-empty string slice from `values`.
pub fn first_non_empty<'a>(values: &[&'a str]) -> String {
    values
        .iter()
        .copied()
        .find(|v| !v.is_empty())
        .unwrap_or_default()
        .to_string()
}

/// Returns the first non-empty string slice from `values`, falling back to `default`.
pub fn first_or(values: &[&str], default: &str) -> String {
    values
        .iter()
        .copied()
        .find(|v| !v.is_empty())
        .unwrap_or(default)
        .to_string()
}

/// Frequency limit in percent. `Disabled` or empty means 100.
pub fn get_limiter() -> u64 {
    let val = cfg().freq_offset.trim();
    if val.eq_ignore_ascii_case("Disabled") || val.is_empty() {
        100
    } else {
        val.replace('%', "").parse().unwrap_or(100)
    }
}

pub fn get_debugmode() -> bool {
    cfg().debug_mode
}

pub fn get_clearapps() -> bool {
    cfg().clear_bg
}

pub fn get_litemode() -> bool {
    getprop("sys.azenith.litemode") == "1"
}

pub fn get_curprofile() -> String {
    fs::read_to_string(format!("{}/API/current_profile", CONFIG_PATH))
        .unwrap_or_default()
        .trim()
        .to_string()
}

/// Master switch: `disable_tweak = true` disables every tweak.
pub fn is_tweak_disabled() -> bool {
    cfg().disable_tweak
}

/// Reads one raw entry from the active game's session override file.
/// `None` when the file is absent or the key is not overridden.
pub fn session_override_raw(key: &str) -> Option<String> {
    let raw = fs::read_to_string(SESSION_OVERRIDES_PATH).ok()?;
    for line in raw.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((name, value)) = line.split_once('=') else {
            continue;
        };
        if name.trim() != key {
            continue;
        }
        let value = value.trim();
        return (!value.is_empty()).then(|| value.to_string());
    }
    None
}

/// Reads one boolean entry from the active game's session override file.
/// `None` when the file is absent or the key is not overridden.
pub fn session_override(key: &str) -> Option<bool> {
    let value = session_override_raw(key)?;
    match value.to_ascii_lowercase().as_str() {
        "on" | "1" | "true" | "yes" => Some(true),
        "off" | "0" | "false" | "no" => Some(false),
        _ => None,
    }
}

/// A session override wins over the explicit/global value.
pub fn effective_flag(key: &str, global: bool) -> bool {
    session_override(key).unwrap_or(global)
}

pub fn effective_sustained_gaming() -> bool {
    effective_flag("sustained_gaming", cfg().sustained_gaming)
}

pub fn effective_dynamic_gpu_cap() -> bool {
    effective_flag("dynamic_gpu_cap", cfg().dynamic_gpu_cap)
}

pub fn effective_ged_aniso() -> bool {
    effective_flag("ged_aniso", cfg().ged_aniso)
}

/// Parses an absolute CPU ceiling in kHz. `Disabled`, `default`, empty and
/// invalid values mean "no ceiling".
pub fn parse_cpu_cap(raw: &str) -> Option<u64> {
    let raw = raw.trim();
    if raw.is_empty()
        || raw.eq_ignore_ascii_case("disabled")
        || raw.eq_ignore_ascii_case("default")
    {
        return None;
    }
    raw.parse::<u64>().ok().filter(|value| *value > 0)
}

/// Resolves a CPU ceiling: a per-game session override wins over the global
/// config. `default` inherits the global cap, `Disabled` removes the ceiling
/// for the active app, and a numeric kHz value caps that cluster.
fn effective_cpu_cap(session_key: &str, global: &str) -> Option<u64> {
    if let Some(raw) = session_override_raw(session_key) {
        if raw.eq_ignore_ascii_case("disabled") {
            return None;
        }
        if !raw.eq_ignore_ascii_case("default") {
            if let Some(khz) = parse_cpu_cap(&raw) {
                return Some(khz);
            }
        }
    }
    parse_cpu_cap(global)
}

/// Configured ceiling for the big (highest-max-frequency) CPU cluster.
pub fn cpu_big_cap() -> Option<u64> {
    effective_cpu_cap("cpu_big_cap", &cfg().cpu_big_cap)
}

/// Configured ceiling for the little CPU clusters.
pub fn cpu_little_cap() -> Option<u64> {
    effective_cpu_cap("cpu_little_cap", &cfg().cpu_little_cap)
}
