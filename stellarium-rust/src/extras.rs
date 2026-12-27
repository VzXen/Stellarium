//! System tweaks (animation scale, Private DNS, charge limit, per-profile
//! refresh rate), probe-gated experimental kernel controls, the AZenith FPS
//! recorder pane and app-side automation rules.
//!
//! Every value shown here comes from the bridge (`extras` / `recorder`
//! snapshots) or from user-saved preferences. Missing readings stay empty and
//! render as "Unavailable" or "Status unknown" instead of being invented.

use serde_json::Value;
use wasm_bindgen::JsCast;
use web_sys::HtmlButtonElement;

use crate::dom;
use crate::host;
use crate::modals::{ModalInput, ModalOptions};
use crate::state::{
    App, AutomationDraft, AutomationRule, Extras, ModalAction, Recorder, RecorderRecording,
};

/* ---------------------------------------------------------------------- */
/* Pure helpers (unit-tested)                                              */
/* ---------------------------------------------------------------------- */

/// Matches the Java-side validator: dot-separated DNS labels, 1–63 chars
/// each, alphanumeric plus inner hyphens, total length ≤ 253, at least one dot.
pub fn valid_dns_hostname(raw: &str) -> bool {
    let value = raw.trim();
    if value.is_empty() || value.len() > 253 || !value.contains('.') {
        return false;
    }
    value.split('.').all(|label| {
        let len = label.len();
        if len == 0 || len > 63 {
            return false;
        }
        if label.starts_with('-') || label.ends_with('-') {
            return false;
        }
        label
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
    })
}

/// Maps the Private DNS choice rows to the Java `applyPrivateDns` contract.
pub fn dns_preset(choice: &str) -> Option<(&'static str, &'static str)> {
    match choice {
        "Off" => Some(("off", "")),
        "Automatic" => Some(("opportunistic", "")),
        "AdGuard" => Some(("hostname", "dns.adguard-dns.com")),
        "Cloudflare" => Some(("hostname", "one.one.one.one")),
        _ => None,
    }
}

/// Label shown on the Private DNS row for a live snapshot.
pub fn dns_value_label(mode: &str, specifier: &str, available: bool) -> String {
    if !available {
        return "Unavailable".to_string();
    }
    match mode {
        "off" => "Off".to_string(),
        "opportunistic" => "Automatic".to_string(),
        "hostname" => match specifier {
            "dns.adguard-dns.com" => "AdGuard".to_string(),
            "one.one.one.one" => "Cloudflare".to_string(),
            other if !other.is_empty() => other.to_string(),
            _ => "Custom".to_string(),
        },
        _ => "Unavailable".to_string(),
    }
}

/// The slider-free animation modes map to Android's three scale settings.
pub fn anim_scale(mode: &str) -> Option<f64> {
    match mode {
        "normal" => Some(1.0),
        "fast" => Some(0.5),
        "off" => Some(0.0),
        _ => None,
    }
}

pub fn anim_mode_label(mode: &str, available: bool) -> &'static str {
    if !available {
        return "Unavailable";
    }
    match mode {
        "normal" => "Normal (1×)",
        "fast" => "Fast (0.5×)",
        "off" => "Off (0×)",
        "custom" => "Custom (mixed scales)",
        _ => "Status unknown",
    }
}

/// Charge limit rows. "Off" releases the limit (100%).
pub fn charge_limit_percent(choice: &str) -> Option<u8> {
    match choice {
        "Off" => Some(100),
        "80%" => Some(80),
        "85%" => Some(85),
        "90%" => Some(90),
        _ => None,
    }
}

pub fn charge_limit_label(current: i32, supported: bool) -> String {
    if !supported || current < 0 {
        return "Unavailable".to_string();
    }
    if current >= 100 {
        "Off (100%)".to_string()
    } else {
        format!("Limit at {current}%")
    }
}

/// Parses the bridge's `refreshRates` array into sorted unique rates in the
/// 30–240 Hz range the panel can actually use.
pub fn parse_refresh_rates(value: Option<&Value>) -> Vec<u32> {
    let mut rates: Vec<u32> = value
        .and_then(Value::as_array)
        .map(|rows| {
            rows.iter()
                .filter_map(Value::as_f64)
                .map(|hz| hz.round() as u32)
                .filter(|hz| (30..=240).contains(hz))
                .collect()
        })
        .unwrap_or_default();
    rates.sort_unstable();
    rates.dedup();
    rates
}

/// Validates a `HH:MM` 24-hour clock string and returns `(hour, minute)`.
pub fn parse_hhmm(raw: &str) -> Option<(u32, u32)> {
    let value = raw.trim();
    let (h, m) = value.split_once(':')?;
    if h.is_empty() || h.len() > 2 || m.len() > 2 || !h.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    if m.is_empty() || !m.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let hour: u32 = h.parse().ok()?;
    let minute: u32 = m.parse().ok()?;
    (hour <= 23 && minute <= 59).then_some((hour, minute))
}

/// Canonicalizes one automation rule. Returns `None` for invalid input.
pub fn sanitize_rule(trigger: &str, value: &str, profile: u8) -> Option<(String, String, u8)> {
    if !(1..=3).contains(&profile) {
        return None;
    }
    let trigger = trigger.trim();
    let value = value.trim();
    match trigger {
        "time" => {
            let (h, m) = parse_hhmm(value)?;
            Some((trigger.into(), format!("{h:02}:{m:02}"), profile))
        }
        "battery" => {
            let level: u32 = value.parse().ok()?;
            if !(1..=100).contains(&level) {
                return None;
            }
            Some((trigger.into(), level.to_string(), profile))
        }
        "charging" => match value {
            "plugged" | "unplugged" => Some((trigger.into(), value.into(), profile)),
            _ => None,
        },
        "temp" => {
            let threshold: u32 = value.parse().ok()?;
            if !(20..=110).contains(&threshold) {
                return None;
            }
            Some((trigger.into(), threshold.to_string(), profile))
        }
        "game" | "game_stop" => {
            if value.is_empty() || value.eq_ignore_ascii_case("any") {
                return Some((trigger.into(), "any".into(), profile));
            }
            let ok = value.len() <= 100
                && value.contains('.')
                && value
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'_');
            if !ok {
                return None;
            }
            Some((trigger.into(), value.to_string(), profile))
        }
        "screen_on" | "screen_off" => Some((
            trigger.into(),
            if trigger == "screen_on" { "on" } else { "off" }.into(),
            profile,
        )),
        _ => None,
    }
}

pub fn canonical_action(action: &str) -> &'static str {
    match action.trim() {
        "bypass_on" => "bypass_on",
        "bypass_off" => "bypass_off",
        "refresh_rate" => "refresh_rate",
        "thermal_core_on" => "thermal_core_on",
        "thermal_core_off" => "thermal_core_off",
        "recorder_start" => "recorder_start",
        "recorder_stop" => "recorder_stop",
        "dnd_on" => "dnd_on",
        "dnd_off" => "dnd_off",
        "tweak_on" => "tweak_on",
        "tweak_off" => "tweak_off",
        _ => "profile",
    }
}

fn valid_tweak_key(key: &str) -> bool {
    let mut chars = key.chars();
    let Some(first) = chars.next() else { return false; };
    if !first.is_ascii_lowercase() { return false; }
    if key.len() > 48
        || !chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
    {
        return false;
    }
    !matches!(key, "auto_mode" | "disable_tweak" | "bypass_path" | "bypass_chg")
}

/// Canonicalizes a complete rule including action, priority and lock.
pub fn sanitize_full_rule(rule: &AutomationRule) -> Option<AutomationRule> {
    let id: String = rule
        .id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(48)
        .collect();
    if id.is_empty() {
        return None;
    }
    let action = canonical_action(&rule.action);
    let raw_action_value = rule.action_value.trim();
    let (profile, action_value) = match action {
        "profile" => {
            let parsed = if raw_action_value.is_empty() {
                rule.profile
            } else {
                raw_action_value.parse::<u8>().unwrap_or(0)
            };
            let profile = if (1..=3).contains(&parsed) {
                parsed
            } else if (1..=3).contains(&rule.profile) {
                rule.profile
            } else {
                return None;
            };
            (profile, profile.to_string())
        }
        "refresh_rate" => {
            let value = if raw_action_value.eq_ignore_ascii_case("auto") {
                "auto".to_string()
            } else {
                let hz: u32 = raw_action_value.parse().ok()?;
                if !(30..=240).contains(&hz) { return None; }
                hz.to_string()
            };
            (2, value)
        }
        "tweak_on" | "tweak_off" => {
            if !valid_tweak_key(raw_action_value) {
                return None;
            }
            (2, raw_action_value.to_string())
        }
        _ => (2, String::new()),
    };
    let (trigger, value, _) = sanitize_rule(&rule.trigger, &rule.value, profile)?;
    let name: String = rule
        .name
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(48)
        .collect();
    Some(AutomationRule {
        id,
        trigger,
        value,
        profile,
        action: action.to_string(),
        action_value,
        priority: rule.priority.clamp(-999, 999),
        lock_minutes: rule.lock_minutes.min(720),
        name,
        enabled: rule.enabled,
    })
}

/// Loads persisted rules, dropping malformed entries and sorting by priority.
pub fn sanitize_loaded_rules(raw: Vec<AutomationRule>) -> Vec<AutomationRule> {
    let mut out: Vec<AutomationRule> = raw
        .into_iter()
        .take(32)
        .filter_map(|rule| sanitize_full_rule(&rule))
        .collect();
    out.sort_by(|a, b| b.priority.cmp(&a.priority));
    out
}

pub fn rule_profile_label(profile: u8) -> &'static str {
    match profile {
        1 => "Performance",
        3 => "Eco",
        _ => "Balanced",
    }
}

pub fn rule_icon(trigger: &str) -> &'static str {
    match trigger {
        "time" => "i-clock",
        "battery" => "i-battery",
        "charging" => "i-zap",
        "temp" => "i-thermometer",
        "screen_on" | "screen_off" => "i-power",
        _ => "i-gamepad",
    }
}

pub fn rule_action_label(rule: &AutomationRule) -> String {
    match rule.action.as_str() {
        "bypass_on" => "Bypass charging on".into(),
        "bypass_off" => "Bypass charging off".into(),
        "refresh_rate" => {
            if rule.action_value == "auto" {
                "Refresh rate Auto".into()
            } else {
                format!("Refresh rate {} Hz", rule.action_value)
            }
        }
        "thermal_core_on" => "ThermalCore on".into(),
        "thermal_core_off" => "ThermalCore off".into(),
        "recorder_start" => "Start FPS recorder".into(),
        "recorder_stop" => "Stop FPS recorder".into(),
        "dnd_on" => "Do Not Disturb on".into(),
        "dnd_off" => "Do Not Disturb off".into(),
        "tweak_on" => format!("{} on", rule.action_value),
        "tweak_off" => format!("{} off", rule.action_value),
        _ => rule_profile_label(rule.profile).to_string(),
    }
}

/// One-line description shared by the rule list and its toast.
pub fn rule_summary(rule: &AutomationRule) -> String {
    let target = rule_action_label(rule);
    let base = match rule.trigger.as_str() {
        "time" => format!("At {} → {}", rule.value, target),
        "battery" => format!("Battery at or below {}% → {}", rule.value, target),
        "charging" => format!(
            "Charger {} → {}",
            if rule.value == "unplugged" { "unplugged" } else { "plugged in" },
            target
        ),
        "temp" => format!("SoC at or above {}°C → {}", rule.value, target),
        "screen_on" => format!("Screen on → {}", target),
        "screen_off" => format!("Screen off → {}", target),
        "game" => {
            if rule.value == "any" {
                format!("Game starts → {}", target)
            } else {
                format!("Launch {} → {}", rule.value, target)
            }
        }
        "game_stop" => {
            if rule.value == "any" {
                format!("Game closes → {}", target)
            } else {
                format!("{} closes → {}", rule.value, target)
            }
        }
        _ => format!("Rule → {}", target),
    };
    if rule.lock_minutes > 0 {
        format!("{} · locks {}m", base, rule.lock_minutes)
    } else {
        base
    }
}

/// Inputs for one automation evaluation pass.
#[derive(Clone, Debug, Default)]
pub struct AutomationContext {
    pub hour: u32,
    pub minute: u32,
    pub day_key: String,
    pub battery: i32,
    pub temp: i32,
    pub plugged: Option<bool>,
}

/// Evaluates one rule. Returns `(should_fire, new_active, new_fired_key)`.
/// Time rules fire once per matching minute; battery and charger rules are
/// edge-triggered (fire when the condition becomes true). Game rules never
/// fire on the timer; they are triggered by the Game Space launch action.
pub fn eval_automation_rule(
    rule: &AutomationRule,
    ctx: &AutomationContext,
    was_active: bool,
    last_fired: &str,
) -> (bool, bool, String) {
    if !rule.enabled {
        return (false, false, last_fired.to_string());
    }
    match rule.trigger.as_str() {
        "time" => {
            let Some((h, m)) = parse_hhmm(&rule.value) else {
                return (false, false, last_fired.to_string());
            };
            let active = ctx.hour == h && ctx.minute == m;
            let key = format!("{}-{h:02}:{m:02}", ctx.day_key);
            let fire = active && last_fired != key;
            let next_key = if active {
                key
            } else {
                last_fired.to_string()
            };
            (fire, false, next_key)
        }
        "battery" => {
            let Ok(threshold) = rule.value.parse::<i32>() else {
                return (false, false, last_fired.to_string());
            };
            let active = ctx.battery >= 0 && ctx.battery <= threshold;
            (active && !was_active, active, last_fired.to_string())
        }
        "charging" => {
            let active = match (rule.value.as_str(), ctx.plugged) {
                ("plugged", Some(plugged)) => plugged,
                ("unplugged", Some(plugged)) => !plugged,
                _ => false,
            };
            (active && !was_active, active, last_fired.to_string())
        }
        "temp" => {
            let Ok(threshold) = rule.value.parse::<i32>() else {
                return (false, false, last_fired.to_string());
            };
            let active = ctx.temp > 0 && ctx.temp >= threshold;
            (active && !was_active, active, last_fired.to_string())
        }
        _ => (false, false, last_fired.to_string()),
    }
}

/// First enabled game-launch rule matching `pkg` (or `any`).
pub fn matching_game_rule(rules: &[AutomationRule], pkg: &str) -> Option<(u8, String)> {
    let mut matches: Vec<&AutomationRule> = rules
        .iter()
        .filter(|rule| {
            rule.enabled
                && rule.action == "profile"
                && rule.trigger == "game"
                && (rule.value == "any" || rule.value == pkg)
        })
        .collect();
    matches.sort_by(|a, b| b.priority.cmp(&a.priority));
    matches.first().map(|rule| (rule.profile, rule_summary(rule)))
}

/// Text shown for an automation rule value in sheet/row contexts.
pub fn recorder_fps(value: f64) -> String {
    if value.is_finite() && value >= 0.0 {
        format!("{value:.1} fps")
    } else {
        "—".to_string()
    }
}

pub fn recorder_optional_fps(value: Option<f64>) -> String {
    match value {
        Some(value) if value.is_finite() && value >= 0.0 => format!("{value:.1}"),
        _ => "—".to_string(),
    }
}

pub fn recorder_jank(value: Option<i64>) -> String {
    match value {
        Some(value) if value >= 0 => value.to_string(),
        _ => "—".to_string(),
    }
}

pub fn format_duration(seconds: i64) -> String {
    if seconds <= 0 {
        return "—".to_string();
    }
    let hours = seconds / 3600;
    let minutes = (seconds % 3600) / 60;
    let secs = seconds % 60;
    if hours > 0 {
        format!("{hours}h {minutes}m")
    } else if minutes > 0 {
        format!("{minutes}m {secs}s")
    } else {
        format!("{secs}s")
    }
}

pub fn format_size(bytes: i64) -> String {
    if bytes <= 0 {
        return "No CSV".to_string();
    }
    let mut value = bytes as f64;
    let mut unit = 0;
    let units = ["B", "KB", "MB", "GB"];
    while value >= 1024.0 && unit < units.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{value:.0} B")
    } else {
        format!("{value:.1} {}", units[unit])
    }
}

/* ---------------------------------------------------------------------- */
/* Snapshot application                                                    */
/* ---------------------------------------------------------------------- */

fn text_of(value: &Value, key: &str) -> Option<String> {
    value.get(key).and_then(Value::as_str).map(str::to_string)
}

fn bool_of(value: &Value, key: &str) -> Option<bool> {
    value.get(key).and_then(Value::as_bool)
}

fn number_of(value: &Value, key: &str) -> Option<f64> {
    value.get(key).and_then(Value::as_f64)
}

fn string_array(value: &Value, key: &str) -> Vec<String> {
    value
        .get(key)
        .and_then(Value::as_array)
        .map(|rows| {
            rows.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

impl App {
    pub fn apply_extras_snapshot(&mut self, value: &Value) {
        if !value.is_object() {
            return;
        }
        let next = Extras {
            available: bool_of(value, "available").unwrap_or(false),
            anim_mode: text_of(value, "animMode").unwrap_or_default(),
            anim_available: bool_of(value, "animAvailable").unwrap_or(false),
            dns_mode: text_of(value, "dnsMode").unwrap_or_default(),
            dns_specifier: text_of(value, "dnsSpecifier").unwrap_or_default(),
            dns_available: bool_of(value, "dnsAvailable").unwrap_or(false),
            charge_supported: bool_of(value, "chargeSupported").unwrap_or(false),
            charge_path: text_of(value, "chargePath").unwrap_or_default(),
            charge_current: number_of(value, "chargeCurrent")
                .map(|v| v as i32)
                .unwrap_or(-1),
            tcp_available: string_array(value, "tcpAvailable"),
            tcp_current: text_of(value, "tcpCurrent").unwrap_or_default(),
            tcp_default: text_of(value, "tcpDefault").unwrap_or_default(),
            cpu_idle_available: string_array(value, "cpuIdleAvailable"),
            cpu_idle_current: text_of(value, "cpuIdleCurrent").unwrap_or_default(),
            cpu_idle_default: text_of(value, "cpuIdleDefault").unwrap_or_default(),
            wifi_power_save_supported: bool_of(value, "wifiPowerSaveSupported")
                .unwrap_or(false),
            wifi_power_save_interface: text_of(value, "wifiPowerSaveInterface")
                .unwrap_or_default(),
            wifi_power_save: bool_of(value, "wifiPowerSave").unwrap_or(false),
            wifi_scan_supported: bool_of(value, "wifiScanSupported").unwrap_or(false),
            wifi_scan_throttle: bool_of(value, "wifiScanThrottle").unwrap_or(false),
            power_status: text_of(value, "powerStatus").unwrap_or_default(),
            plugged: bool_of(value, "plugged"),
        };
        self.extras = next;
    }

    pub fn apply_recorder_snapshot(&mut self, value: &Value) {
        if !value.is_object() {
            return;
        }
        let mut recordings = Vec::new();
        if let Some(rows) = value.get("recordings").and_then(Value::as_array) {
            for row in rows.iter().take(60) {
                let name = text_of(row, "name").unwrap_or_default();
                if name.is_empty()
                    || name.contains('/')
                    || name.contains('\\')
                    || name.contains("..")
                    || !name.ends_with(".csv")
                {
                    continue;
                }
                let optional_fps = |key: &str| -> Option<f64> {
                    if row.get(key).map(Value::is_null).unwrap_or(true) {
                        None
                    } else {
                        number_of(row, key).filter(|value| *value >= 0.0)
                    }
                };
                let jank = if row.get("jank").map(Value::is_null).unwrap_or(true) {
                    None
                } else {
                    number_of(row, "jank").map(|value| value as i64)
                };
                recordings.push(RecorderRecording {
                    name,
                    pkg: text_of(row, "pkg").unwrap_or_default(),
                    profile: text_of(row, "profile").unwrap_or_default(),
                    start: number_of(row, "start").unwrap_or(0.0) as i64,
                    duration: number_of(row, "duration").unwrap_or(0.0) as i64,
                    fps_avg: number_of(row, "fpsAvg").unwrap_or(-1.0),
                    fps_min: number_of(row, "fpsMin").unwrap_or(-1.0),
                    low1: optional_fps("low1"),
                    low01: optional_fps("low01"),
                    jank,
                    incomplete: bool_of(row, "incomplete").unwrap_or(false),
                    size: number_of(row, "size").unwrap_or(0.0) as i64,
                    csv: bool_of(row, "csv").unwrap_or(false),
                    cpu_temp_max: number_of(row, "cpuTempMax").unwrap_or(-1.0),
                    power_avg_mw: number_of(row, "powerAvgMw").unwrap_or(-1.0),
                    stop_reason: text_of(row, "stopReason").unwrap_or_default(),
                });
            }
        }
        self.recorder = Recorder {
            available: bool_of(value, "available").unwrap_or(false),
            state: text_of(value, "state").unwrap_or_default(),
            active_file: text_of(value, "activeFile").unwrap_or_default(),
            recordings,
            auto_record: bool_of(value, "autoRecord").unwrap_or(true),
        };
    }

    pub fn refresh_extras_from_host(&mut self) {
        if host::present() {
            if let Some(value) = host::extras_state() {
                self.apply_extras_snapshot(&value);
            }
        }
        self.render_extras();
    }

    pub fn refresh_recorder(&mut self) {
        if host::present() {
            if let Some(value) = host::recorder_state() {
                self.apply_recorder_snapshot(&value);
            }
        }
        self.render_recorder();
    }

    /* ------------------------------------------------------------------ */
    /* Extras rendering and actions                                        */
    /* ------------------------------------------------------------------ */

    pub fn profile_refresh_pref(&self, profile: u8) -> String {
        self.prefs
            .get(&format!("ui.profileRefresh.{profile}"))
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| "auto".to_string())
    }

    pub fn profile_refresh_label(&self, profile: u8) -> String {
        let value = self.profile_refresh_pref(profile);
        if value.eq_ignore_ascii_case("auto") {
            "Auto".to_string()
        } else if let Ok(hz) = value.parse::<u32>() {
            format!("{hz} Hz")
        } else {
            "Auto".to_string()
        }
    }

    pub fn render_extras(&self) {
        let connected = self.host.connected;
        let extras = &self.extras;

        if let Some(chip) = dom::by_id("extrasStatusChip") {
            dom::remove_class(&chip, "chip-green");
            dom::remove_class(&chip, "chip-dim");
            dom::remove_class(&chip, "chip-outline");
            let (label, class) = if !host::present() {
                ("Unavailable", "chip-dim")
            } else if connected && extras.available {
                ("Live", "chip-green")
            } else if connected {
                ("Unavailable", "chip-dim")
            } else {
                ("Root required", "chip-dim")
            };
            dom::add_class(&chip, class);
            dom::set_text_el(&chip, label);
        }

        // Animation scale.
        let anim_locked = !(connected && extras.anim_available);
        dom::set_text(
            "#extrasAnimState",
            anim_mode_label(&extras.anim_mode, extras.anim_available && connected),
        );
        for button in dom::qsa("[data-extras-anim]") {
            let mode = dom::get_attr_el(&button, "data-extras-anim").unwrap_or_default();
            let active = !anim_locked && mode == extras.anim_mode;
            dom::toggle_class(&button, "is-active", active);
            dom::toggle_class(&button, "is-locked", anim_locked);
            dom::set_attr_el(&button, "aria-pressed", if active { "true" } else { "false" });
            dom::set_attr_el(
                &button,
                "aria-disabled",
                if anim_locked { "true" } else { "false" },
            );
        }
        dom::set_text(
            "#extrasAnimHint",
            if !host::present() {
                "Open Stellarium on Android with root access to change animation scales."
            } else if !connected {
                "Root access is required to read and write the system animation scales."
            } else if !extras.anim_available {
                "Android did not report the three animation scale settings (Status unknown)."
            } else {
                "Writes window, transition and animator scales together and reads them back."
            },
        );

        // Private DNS.
        let dns_locked = !(connected && extras.dns_available);
        if let Some(row) = dom::by_id("dnsModeRow") {
            dom::toggle_class(&row, "is-locked", dns_locked);
        }
        dom::set_text(
            "#dnsModeValue",
            &dns_value_label(&extras.dns_mode, &extras.dns_specifier, extras.dns_available && connected),
        );
        let dns_hint = if !connected {
            "Root access is required to read and change Private DNS.".to_string()
        } else if !extras.dns_available {
            "Android did not report private_dns_mode (Status unknown).".to_string()
        } else if extras.dns_mode == "hostname" && !extras.dns_specifier.is_empty() {
            format!("Hostname: {}", extras.dns_specifier)
        } else {
            "Uses Android's global Private DNS settings.".to_string()
        };
        dom::set_text("#dnsModeHint", &dns_hint);

        // Charge limit.
        let charge_locked = !(connected && extras.charge_supported);
        if let Some(row) = dom::by_id("chargeLimitRow") {
            dom::toggle_class(&row, "is-locked", charge_locked);
        }
        dom::set_text(
            "#chargeLimitValue",
            &charge_limit_label(extras.charge_current, extras.charge_supported && connected),
        );
        let charge_hint = if !connected {
            "Root access is required to read and write the charge limit node.".to_string()
        } else if !extras.charge_supported {
            if extras.charge_path.is_empty() {
                "No writable charge limit node was found on this device. Nothing is offered instead."
                    .to_string()
            } else {
                format!(
                    "{} is read-only or rejected writes, so the charge limit stays unavailable.",
                    extras.charge_path
                )
            }
        } else if extras.charge_path.is_empty() {
            "Reads back the node after every write.".to_string()
        } else {
            format!(
                "Kernel node: {} · read back after every write",
                extras.charge_path
            )
        };
        dom::set_text("#chargeLimitHint", &charge_hint);

        // Per-profile refresh rate.
        for profile in 1u8..=3 {
            let selector = format!("[data-profile-refresh-row='{profile}']");
            if let Some(row) = dom::qs(&selector) {
                dom::toggle_class(&row, "is-locked", !connected);
            }
            if let Some(target) = dom::qs(&format!("[data-profile-refresh-value='{profile}']")) {
                dom::set_text_el(&target, &self.profile_refresh_label(profile));
            }
        }
        dom::set_text(
            "#profileRefreshHint",
            if !connected {
                "Connect to the Android host to apply saved refresh rates."
            } else {
                "Applied when you switch profiles here or with the profile Quick Settings tile."
            },
        );

        // Experimental kernel controls.
        let tcp_locked = !(connected && !extras.tcp_available.is_empty() && !extras.tcp_current.is_empty());
        if let Some(row) = dom::by_id("tcpCongestionRow") {
            dom::toggle_class(&row, "is-locked", tcp_locked);
        }
        dom::set_text(
            "#tcpCongestionValue",
            if !connected || extras.tcp_current.is_empty() {
                "Unavailable"
            } else if extras.tcp_current == extras.tcp_default {
                "Default"
            } else {
                extras.tcp_current.as_str()
            },
        );
        let tcp_hint = if !connected {
            "Root access is required to read /proc/sys/net/ipv4.".to_string()
        } else if extras.tcp_available.is_empty() || extras.tcp_current.is_empty() {
            "This kernel does not expose TCP congestion control (Status unknown).".to_string()
        } else if extras.tcp_default.is_empty() {
            format!("Available: {}", extras.tcp_available.join(", "))
        } else {
            format!(
                "Available: {} · device default {}",
                extras.tcp_available.join(", "),
                extras.tcp_default
            )
        };
        dom::set_text("#tcpCongestionHint", &tcp_hint);

        let idle_locked = !(connected
            && !extras.cpu_idle_available.is_empty()
            && !extras.cpu_idle_current.is_empty());
        if let Some(row) = dom::by_id("cpuIdleRow") {
            dom::toggle_class(&row, "is-locked", idle_locked);
        }
        dom::set_text(
            "#cpuIdleValue",
            if !connected || extras.cpu_idle_current.is_empty() {
                "Unavailable"
            } else if extras.cpu_idle_current == extras.cpu_idle_default {
                "Default"
            } else {
                extras.cpu_idle_current.as_str()
            },
        );
        let idle_hint = if !connected {
            "Root access is required to read the cpuidle governor.".to_string()
        } else if extras.cpu_idle_available.is_empty() || extras.cpu_idle_current.is_empty() {
            "This kernel does not expose a cpuidle governor (Status unknown).".to_string()
        } else if extras.cpu_idle_default.is_empty() {
            format!("Available: {}", extras.cpu_idle_available.join(", "))
        } else {
            format!(
                "Available: {} · device default {}",
                extras.cpu_idle_available.join(", "),
                extras.cpu_idle_default
            )
        };
        dom::set_text("#cpuIdleHint", &idle_hint);

        let wifi_ps_locked = !(connected && extras.wifi_power_save_supported);
        if let Some(row) = dom::by_id("wifiPowerSaveRow") {
            dom::toggle_class(&row, "is-locked", wifi_ps_locked);
        }
        if let Some(switch) = dom::qs("[data-extras-switch='wifiPowerSave']") {
            let on = connected && extras.wifi_power_save_supported && extras.wifi_power_save;
            dom::toggle_class(&switch, "is-on", on);
            dom::set_attr_el(&switch, "aria-checked", if on { "true" } else { "false" });
            dom::toggle_class(&switch, "is-locked", wifi_ps_locked);
        }
        let wifi_ps_hint = if !connected {
            "Root access is required to probe Wi-Fi power save.".to_string()
        } else if !extras.wifi_power_save_supported {
            "The driver did not report a power save state through iw (Status unknown)."
                .to_string()
        } else if extras.wifi_power_save_interface.is_empty() {
            "Read and written through iw, then verified by reading back.".to_string()
        } else {
            format!(
                "{} · read and written through iw, verified by reading back",
                extras.wifi_power_save_interface
            )
        };
        dom::set_text("#wifiPowerSaveHint", &wifi_ps_hint);

        let wifi_scan_locked = !(connected && extras.wifi_scan_supported);
        if let Some(row) = dom::by_id("wifiScanRow") {
            dom::toggle_class(&row, "is-locked", wifi_scan_locked);
        }
        if let Some(switch) = dom::qs("[data-extras-switch='wifiScanThrottle']") {
            let on = connected && extras.wifi_scan_supported && extras.wifi_scan_throttle;
            dom::toggle_class(&switch, "is-on", on);
            dom::set_attr_el(&switch, "aria-checked", if on { "true" } else { "false" });
            dom::toggle_class(&switch, "is-locked", wifi_scan_locked);
        }
        dom::set_text(
            "#wifiScanHint",
            if !connected {
                "Root access is required to read Android's scan throttle setting."
            } else if !extras.wifi_scan_supported {
                "Android did not report wifi_scan_throttle_enabled (Status unknown)."
            } else {
                "Android global wifi_scan_throttle_enabled. On throttles background Wi-Fi scans."
            },
        );
    }

    pub fn extras_set_anim(&mut self, mode: &str) {
        let Some(scale) = anim_scale(mode) else {
            return;
        };
        if !self.host.connected || !self.extras.anim_available {
            self.toast("Animation scale is unavailable without root access", "alert");
            return;
        }
        if host::apply_animation_scale(scale) {
            self.extras.anim_mode = mode.to_string();
            self.render_extras();
            let label = match mode {
                "fast" => "Fast (0.5×)",
                "off" => "Off (0×)",
                _ => "Normal (1×)",
            };
            self.toast(&format!("Animations · {label}"), "check");
        } else {
            self.toast("Could not change the animation scales", "alert");
            self.refresh_extras_from_host();
        }
    }

    /// Applies one Private DNS preset row ("Off", "Automatic", "AdGuard",
    /// "Cloudflare"). "Custom" opens the hostname prompt instead.
    pub fn apply_dns_choice(&mut self, choice: &str) {
        if choice == "Custom" {
            self.prompt_dns_hostname();
            return;
        }
        let Some((mode, hostname)) = dns_preset(choice) else {
            return;
        };
        if !self.host.connected || !self.extras.dns_available {
            self.toast("Private DNS is unavailable on this device", "alert");
            return;
        }
        if host::apply_private_dns(mode, hostname) {
            self.extras.dns_mode = mode.to_string();
            self.extras.dns_specifier = hostname.to_string();
            self.render_extras();
            self.toast(&format!("Private DNS · {choice}"), "globe");
        } else {
            self.toast("Could not change Private DNS on this device", "alert");
            self.refresh_extras_from_host();
        }
    }

    pub fn prompt_dns_hostname(&mut self) {
        if !self.host.connected || !self.extras.dns_available {
            self.toast("Private DNS is unavailable on this device", "alert");
            return;
        }
        let current = if self.extras.dns_mode == "hostname" {
            self.extras.dns_specifier.clone()
        } else {
            String::new()
        };
        let mut options = ModalOptions::new("Private DNS hostname");
        options.body =
            "Enter the TLS hostname of your DNS-over-TLS provider, for example dns.example.com."
                .into();
        options.icon = "i-globe".into();
        options.tone = "neutral".into();
        options.input = Some(ModalInput {
            value: current,
            placeholder: "dns.example.com".into(),
            max_length: 253,
            label: "DNS hostname".into(),
        });
        options.confirm_label = "Apply".into();
        options.action = Some(ModalAction::DnsHostname);
        self.open_modal(options);
    }

    /// Returns `false` when the modal should stay open for correction.
    pub fn apply_dns_hostname(&mut self, raw: &str) -> bool {
        let hostname = raw.trim().to_string();
        if !valid_dns_hostname(&hostname) {
            self.toast(
                "Enter a valid DNS hostname such as dns.example.com",
                "alert",
            );
            return false;
        }
        if !self.host.connected || !self.extras.dns_available {
            self.toast("Private DNS is unavailable on this device", "alert");
            return true;
        }
        if host::apply_private_dns("hostname", &hostname) {
            self.extras.dns_mode = "hostname".into();
            self.extras.dns_specifier = hostname.clone();
            self.render_extras();
            self.toast(&format!("Private DNS · {hostname}"), "globe");
        } else {
            self.toast("Could not change Private DNS on this device", "alert");
            self.refresh_extras_from_host();
        }
        true
    }

    pub fn apply_charge_choice(&mut self, choice: &str) {
        let Some(percent) = charge_limit_percent(choice) else {
            return;
        };
        if !self.host.connected || !self.extras.charge_supported {
            self.toast(
                "Charge limit is not supported on this device's kernel",
                "alert",
            );
            return;
        }
        if host::apply_charge_limit(percent) {
            self.extras.charge_current = percent as i32;
            self.render_extras();
            let message = if percent >= 100 {
                "Charge limit · Off".to_string()
            } else {
                format!("Charge limit · {percent}%")
            };
            self.toast(&message, "battery");
        } else {
            self.toast("Could not write the charge limit node", "alert");
            self.refresh_extras_from_host();
        }
    }

    pub fn set_profile_refresh_value(&mut self, profile: u8, value: &str) {
        if !(1..=3).contains(&profile) {
            return;
        }
        // The sheet option values are labels ("Auto", "120 Hz") so the
        // selected option matches the row value; strip the unit before parsing.
        let raw = value.trim().trim_end_matches(" Hz").trim();
        let normalized = if raw.eq_ignore_ascii_case("auto") {
            "auto".to_string()
        } else {
            match raw.parse::<u32>() {
                Ok(hz) if (30..=240).contains(&hz) => hz.to_string(),
                _ => return,
            }
        };
        let key = format!("ui.profileRefresh.{profile}");
        self.prefs.insert(key.clone(), normalized.clone());
        host::set_pref(&key, &normalized);
        let label = if normalized == "auto" {
            "Auto".to_string()
        } else {
            format!("{normalized} Hz")
        };
        let name = rule_profile_label(profile);
        if !self.host.connected {
            self.toast(
                &format!("{name} refresh · {label} saved (host offline)"),
                "refresh",
            );
            self.render_extras();
            return;
        }
        if host::apply_profile_refresh(profile) {
            self.toast(&format!("{name} refresh · {label}"), "refresh");
        } else {
            self.toast(
                &format!("{name} refresh · {label} saved, but the device did not apply it"),
                "alert",
            );
        }
        self.render_extras();
    }

    pub fn apply_tcp_congestion_choice(&mut self, choice: &str) {
        let target = if choice == "Default"|| choice.eq_ignore_ascii_case("off") {
            "off"
        } else {
            choice
        };
        if !self.host.connected
            || self.extras.tcp_available.is_empty()
            || self.extras.tcp_current.is_empty()
        {
            self.toast(
                "TCP congestion control is not exposed by this kernel",
                "alert",
            );
            return;
        }
        if host::apply_tcp_congestion(target) {
            if target == "off" {
                self.extras.tcp_current = if self.extras.tcp_default.is_empty() {
                    self.extras.tcp_current.clone()
                } else {
                    self.extras.tcp_default.clone()
                };
                self.toast(
                    &format!("TCP congestion · device default ({})", self.extras.tcp_current),
                    "check",
                );
            } else {
                self.extras.tcp_current = target.to_string();
                self.toast(&format!("TCP congestion · {target}"), "check");
            }
            self.refresh_extras_from_host();
        } else {
            self.toast("Kernel rejected the congestion control value", "alert");
            self.refresh_extras_from_host();
        }
    }

    pub fn apply_cpu_idle_choice(&mut self, choice: &str) {
        let target = if choice == "Default" || choice.eq_ignore_ascii_case("off") {
            "off"
        } else {
            choice
        };
        if !self.host.connected
            || self.extras.cpu_idle_available.is_empty()
            || self.extras.cpu_idle_current.is_empty()
        {
            self.toast("CPU idle governor is not exposed by this kernel", "alert");
            return;
        }
        if host::apply_cpu_idle_governor(target) {
            if target == "off" {
                self.extras.cpu_idle_current = if self.extras.cpu_idle_default.is_empty() {
                    self.extras.cpu_idle_current.clone()
                } else {
                    self.extras.cpu_idle_default.clone()
                };
                self.toast(
                    &format!(
                        "CPU idle · device default ({})",
                        self.extras.cpu_idle_current
                    ),
                    "check",
                );
            } else {
                self.extras.cpu_idle_current = target.to_string();
                self.toast(&format!("CPU idle · {target}"), "check");
            }
            self.refresh_extras_from_host();
        } else {
            self.toast("Kernel rejected the cpuidle governor", "alert");
            self.refresh_extras_from_host();
        }
    }

    pub fn toggle_extras_wifi(&mut self, which: &str) {
        if !self.host.connected {
            self.toast("Wi-Fi tweaks require root access", "alert");
            return;
        }
        match which {
            "wifiPowerSave" => {
                if !self.extras.wifi_power_save_supported {
                    self.toast(
                        "Wi-Fi power save is not exposed by this driver (Status unknown)",
                        "alert",
                    );
                    return;
                }
                let want = !self.extras.wifi_power_save;
                if host::apply_wifi_power_save(want) {
                    self.extras.wifi_power_save = want;
                    self.render_extras();
                    self.toast(
                        &format!("Wi-Fi power save · {}", if want { "On" } else { "Off" }),
                        "wifi",
                    );
                } else {
                    self.toast("Could not change Wi-Fi power save", "alert");
                    self.refresh_extras_from_host();
                }
            }
            "wifiScanThrottle" => {
                if !self.extras.wifi_scan_supported {
                    self.toast(
                        "Scan throttling is not exposed by this Android version (Status unknown)",
                        "alert",
                    );
                    return;
                }
                let want = !self.extras.wifi_scan_throttle;
                if host::apply_wifi_scan_throttle(want) {
                    self.extras.wifi_scan_throttle = want;
                    self.render_extras();
                    self.toast(
                        &format!("Wi-Fi scan throttling · {}", if want { "On" } else { "Off" }),
                        "wifi",
                    );
                } else {
                    self.toast("Could not change Wi-Fi scan throttling", "alert");
                    self.refresh_extras_from_host();
                }
            }
            _ => {}
        }
    }

    /* ------------------------------------------------------------------ */
    /* Recorder pane                                                       */
    /* ------------------------------------------------------------------ */

    pub fn render_recorder(&self) {
        let connected = self.host.connected;
        let rec = &self.recorder;
        let usable = connected && rec.available;

        if let Some(chip) = dom::by_id("recorderStatusChip") {
            dom::remove_class(&chip, "chip-green");
            dom::remove_class(&chip, "chip-dim");
            dom::remove_class(&chip, "chip-outline");
            let (label, class) = if !usable {
                ("Unavailable", "chip-dim")
            } else {
                match rec.state.as_str() {
                    "recording" => ("Recording", "chip-green"),
                    "idle" => ("Idle", "chip-outline"),
                    _ => ("Status unknown", "chip-dim"),
                }
            };
            dom::add_class(&chip, class);
            dom::set_text_el(&chip, label);
        }
        dom::set_text(
            "#recorderStatus",
            if !host::present() {
                "Open Stellarium on Android with root access to control the AZenith recorder."
            } else if !connected {
                "Root access is required to read the recorder state."
            } else if !rec.available {
                "The recorder state could not be read from the daemon (Status unknown)."
            } else {
                match rec.state.as_str() {
                    "recording" => "The daemon is recording frame times for the active game session.",
                    "idle" => "The daemon is idle. Start is accepted only while a game session is active.",
                    _ => "recorder state file is missing or unreadable, so the state is unknown.",
                }
            },
        );
        dom::set_text(
            "#recorderActiveFile",
            if rec.active_file.is_empty() {
                "None"
            } else {
                rec.active_file.as_str()
            },
        );

        if let Some(sw) = dom::by_id("recorderAutoSwitch") {
            dom::toggle_class(&sw, "is-on", rec.auto_record);
            dom::set_attr_el(&sw, "aria-checked", if rec.auto_record { "true" } else { "false" });
            dom::toggle_class(&sw, "is-locked", !usable);
        }

        set_button_disabled(
            "[data-action='recorder-start']",
            !(usable && rec.state == "idle"),
        );
        set_button_disabled(
            "[data-action='recorder-stop']",
            !(usable && rec.state == "recording"),
        );
        set_button_disabled("[data-action='recorder-refresh']", !connected);

        let mut rows: Vec<&RecorderRecording> = rec.recordings.iter().collect();
        rows.sort_by(|a, b| {
            b.start
                .cmp(&a.start)
                .then_with(|| a.name.cmp(&b.name))
        });
        let html = if rows.is_empty() {
            r##"<div class="gs-set-row">
  <span class="gs-set-icon"><svg class="i"><use href="#i-info"/></svg></span>
  <span class="gs-set-main"><strong>No recorded sessions</strong><small>Summaries appear here after the AZenith daemon finishes a recording.</small></span>
</div>"##
                .to_string()
        } else {
            rows.iter()
                .map(|row| {
                    let app_label = if row.pkg.is_empty() {
                        "App unknown".to_string()
                    } else {
                        row.pkg.clone()
                    };
                    let profile_label = if row.profile.is_empty() {
                        "profile unknown".to_string()
                    } else {
                        row.profile.clone()
                    };
                    let incomplete = if row.incomplete {
                        "Incomplete summary · session did not end cleanly"
                    } else {
                        "Complete summary"
                    };
                    let export = if row.csv {
                        format!(
                            r##"<button class="reset-btn" data-action="recorder-export" data-csv="{}" aria-label="Export recording CSV" title="Copy CSV to Download"><svg class="i"><use href="#i-download"/></svg><span>Export</span></button>"##,
                            dom::html_escape(&row.name)
                        )
                    } else {
                        r##"<span class="chip chip-dim">No CSV</span>"##.to_string()
                    };
                    format!(
                        r##"<div class="gs-set-row">
  <span class="gs-set-icon"><svg class="i"><use href="#i-play"/></svg></span>
  <span class="gs-set-main">
    <strong>{name}</strong>
    <small>{pkg} · {profile} · {duration} · {size}</small>
    <small>Avg {avg} · Min {min} · 1% low {low1} · 0.1% low {low01} · Jank {jank}</small>
    <small>{incomplete}</small>
  </span>
  {export}
</div>"##,
                        name = dom::html_escape(&row.name),
                        pkg = dom::html_escape(&app_label),
                        profile = dom::html_escape(&profile_label),
                        duration = format_duration(row.duration),
                        size = format_size(row.size),
                        avg = recorder_fps(row.fps_avg),
                        min = recorder_fps(row.fps_min),
                        low1 = recorder_optional_fps(row.low1),
                        low01 = recorder_optional_fps(row.low01),
                        jank = recorder_jank(row.jank),
                        incomplete = incomplete,
                        export = export,
                    )
                })
                .collect::<Vec<_>>()
                .join("\n")
        };
        dom::set_html("#recorderList", &html);
    }

    pub fn toggle_recorder_auto(&mut self) {
        if !self.host.connected || !self.recorder.available {
            self.toast("Recorder is unavailable — root access and the AZenith daemon are required", "alert");
            return;
        }
        let want = !self.recorder.auto_record;
        if host::set_config_bool("auto_record", want) {
            self.recorder.auto_record = want;
            self.render_recorder();
            self.render_session_history();
            self.toast(
                &format!("Auto-record · {}", if want { "On" } else { "Off" }),
                "play",
            );
        } else {
            self.toast("Could not change auto-record", "alert");
            self.refresh_recorder();
        }
    }

    pub fn recorder_send(&mut self, cmd: &str) {
        if cmd != "start" && cmd != "stop" {
            return;
        }
        if !self.host.connected || !self.recorder.available {
            self.toast(
                "Recorder is unavailable — root access and the AZenith daemon are required",
                "alert",
            );
            return;
        }
        if host::record_command(cmd) {
            self.toast(&format!("Recorder · {cmd} requested"), "play");
            gloo_timers::callback::Timeout::new(1500, || {
                crate::with_app_mut(|app| app.refresh_recorder());
            })
            .forget();
        } else {
            self.toast("Could not reach the AZenith recorder", "alert");
        }
    }

    pub fn export_recorder(&mut self, name: &str) {
        if name.is_empty()
            || !name.ends_with(".csv")
            || name.contains("..")
            || name.contains('/')
            || name.contains('\\')
        {
            self.toast("Invalid recording name", "alert");
            return;
        }
        match host::export_recording(name) {
            Some(path) => self.toast(&format!("Exported to {path}"), "download"),
            None => self.toast(&format!("Could not export {name}"), "alert"),
        }
    }

    /* ------------------------------------------------------------------ */
    /* Automation pane                                                     */
    /* ------------------------------------------------------------------ */

    /// Applies the daemon automation snapshot (authoritative rule file plus
    /// status written by the background engine). Migrates legacy app-only
    /// rules into the daemon file once when no daemon file exists yet.
    pub fn apply_automation_snapshot(&mut self, value: &Value) {
        let available = value
            .get("available")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        self.automation_daemon_available = available;
        if !available {
            self.automation_daemon_rules_present = false;
            self.automation_last_fired.clear();
            self.automation_last_fired_at = 0;
            return;
        }
        let exists = value
            .get("exists")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let parsed: Vec<AutomationRule> = value
            .get("rules")
            .cloned()
            .and_then(|raw| serde_json::from_value(raw).ok())
            .unwrap_or_default();
        let rules = sanitize_loaded_rules(parsed);
        if exists {
            self.automation_daemon_rules_present = true;
            if !self.automation_dirty || rules == self.automation_rules {
                if rules != self.automation_rules {
                    self.automation_rules = rules;
                    self.automation_active.clear();
                    self.automation_fired.clear();
                }
                self.automation_dirty = false;
            }
            let _ = host::mirror_automation_rules(&self.automation_rules);
        } else {
            self.automation_daemon_rules_present = false;
            if !self.automation_migrated && !self.automation_rules.is_empty() {
                self.automation_migrated = true;
                if host::save_automation_rules_remote(&self.automation_rules) {
                    self.automation_dirty = true;
                }
            }
        }
        if let Some(last) = value
            .get("status")
            .and_then(|status| status.get("last_fired"))
            .and_then(Value::as_object)
        {
            self.automation_last_fired = last
                .get("summary")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            self.automation_last_fired_at = last.get("at").and_then(Value::as_u64).unwrap_or(0);
        } else {
            self.automation_last_fired.clear();
            self.automation_last_fired_at = 0;
        }
        if let Some(remaining) = value
            .get("status")
            .and_then(|status| status.get("lock"))
            .and_then(|lock| lock.get("remaining_secs"))
            .and_then(Value::as_u64)
        {
            if remaining > 0 {
                let minutes = (remaining + 59) / 60;
                let prefix = format!("Profile locked {}m", minutes);
                self.automation_last_fired = if self.automation_last_fired.is_empty() {
                    prefix
                } else {
                    format!("{} · {}", prefix, self.automation_last_fired)
                };
            }
        }
    }

    pub fn render_automation(&self) {
        let online = self.host.connected;
        let daemon_available = online && self.automation_daemon_available;
        let daemon_running = daemon_available && self.host.service;
        let daemon_owns = daemon_available && self.automation_daemon_rules_present;
        let daemon_pending = daemon_available && self.automation_dirty;
        if let Some(chip) = dom::by_id("automationHostChip") {
            dom::remove_class(&chip, "chip-green");
            dom::remove_class(&chip, "chip-dim");
            dom::add_class(&chip, if daemon_running { "chip-green" } else { "chip-dim" });
            dom::set_text_el(
                &chip,
                if !online {
                    "Host offline"
                } else if daemon_running {
                    "Daemon · always on"
                } else if daemon_available {
                    "Daemon stopped"
                } else {
                    "App fallback"
                },
            );
        }
        let note = if daemon_running {
            if self.automation_last_fired.is_empty() {
                "Rules are saved in the daemon and evaluated in the background, even when Stellarium is closed. No rule has fired yet."
                    .to_string()
            } else {
                format!(
                    "Rules are saved in the daemon and evaluated in the background, even when Stellarium is closed. Last fired: {}",
                    self.automation_last_fired
                )
            }
        } else if daemon_available {
            "Rules are saved for the AZenith daemon, but the service is stopped. Start the service to evaluate them in the background."
                .to_string()
        } else if online {
            "The daemon automation file is unavailable, so rules can only evaluate while Stellarium is open."
                .to_string()
        } else {
            "Rules are saved on this device. Connect to the Android host with root to evaluate them in the background."
                .to_string()
        };
        dom::set_text("#automationHostNote", &note);
        let html = if self.automation_rules.is_empty() {
            r##"<div class="gs-set-row">
  <span class="gs-set-icon"><svg class="i"><use href="#i-sparkles"/></svg></span>
  <span class="gs-set-main"><strong>No automation rules yet</strong><small>Add a rule to switch profiles at a time, at a battery or temperature threshold, when the charger or screen changes, or when a game starts or exits.</small></span>
</div>"##
                .to_string()
        } else {
            self.automation_rules
                .iter()
                .map(|rule| {
                    let id = dom::html_escape(&rule.id);
                    let summary = dom::html_escape(&rule_summary(rule));
                    let state = if !rule.enabled {
                        "Paused"
                    } else if daemon_owns {
                        "Active · evaluated by daemon"
                    } else if daemon_pending {
                        "Active · waiting for daemon file"
                    } else {
                        "Active while Stellarium is open"
                    };
                    format!(
                        r##"<div class="gs-set-row">
  <span class="gs-set-icon"><svg class="i"><use href="#{icon}"/></svg></span>
  <span class="gs-set-main"><strong>{summary}</strong><small>{state}</small></span>
  <button class="switch {on}" data-action="automation-toggle" data-rule-id="{id}" role="switch" aria-checked="{checked}" aria-label="Toggle automation rule">
    <span class="switch-track"><span class="switch-knob"><svg class="i"><use href="#i-check"/></svg></span></span>
  </button>
  <button class="reset-btn" data-action="automation-test" data-rule-id="{id}" aria-label="Test automation rule" title="Test rule (dry run)"><svg class="i"><use href="#i-play"/></svg></button>
  <button class="reset-btn" data-action="automation-delete" data-rule-id="{id}" aria-label="Delete automation rule" title="Delete rule"><svg class="i"><use href="#i-trash"/></svg></button>
</div>"##,
                        icon = rule_icon(&rule.trigger),
                        summary = summary,
                        state = state,
                        on = if rule.enabled { "is-on" } else { "" },
                        checked = rule.enabled,
                        id = id,
                    )
                })
                .collect::<Vec<_>>()
                .join("\n")
        };
        dom::set_html("#automationRules", &html);
        set_button_disabled("[data-action='automation-run']", !online || daemon_owns || daemon_pending);
    }

    pub fn automation_begin(&mut self, trigger: &str) {
        let draft = match trigger {
            "time" | "battery" | "temp" | "charging" | "game" | "game_stop"
            | "screen_on" | "screen_off" => AutomationDraft {
                trigger: trigger.to_string(),
                value: match trigger {
                    "charging" => "plugged".into(),
                    "game" | "game_stop" => "any".into(),
                    "screen_on" => "on".into(),
                    "screen_off" => "off".into(),
                    _ => String::new(),
                },
                profile: 2,
                action: "profile".into(),
                action_value: String::new(),
                priority: 0,
                lock_minutes: 0,
            },
            _ => return,
        };
        self.pending_automation = Some(draft);
        match trigger {
            "charging" => self.open_choice("automation_charging"),
            "time" | "battery" | "temp" => self.prompt_automation_value(),
            _ => self.open_choice("automation_action"),
        }
    }

    pub fn prompt_automation_value(&mut self) {
        let Some(draft) = self.pending_automation.clone() else {
            return;
        };
        let mut options = ModalOptions::new(match draft.trigger.as_str() {
            "time" => "Time of day",
            "battery" => "Battery threshold",
            "temp" => "SoC temperature threshold",
            _ => "Rule value",
        });
        options.tone = "neutral".into();
        match draft.trigger.as_str() {
            "time" => {
                options.body = "When the clock reaches this 24-hour time, the rule runs once."
                    .into();
                options.icon = "i-clock".into();
                options.input = Some(ModalInput {
                    value: String::new(),
                    placeholder: "HH:MM".into(),
                    max_length: 5,
                    label: "Time (24-hour)".into(),
                });
            }
            "battery" => {
                options.body =
                    "When the battery drops to or below this percentage, the rule runs once."
                        .into();
                options.icon = "i-battery".into();
                options.input = Some(ModalInput {
                    value: String::new(),
                    placeholder: "e.g. 20".into(),
                    max_length: 3,
                    label: "Battery percentage".into(),
                });
            }
            "temp" => {
                options.body =
                    "When the SoC reaches or exceeds this temperature in °C, the rule runs once."
                        .into();
                options.icon = "i-thermometer".into();
                options.input = Some(ModalInput {
                    value: String::new(),
                    placeholder: "e.g. 45".into(),
                    max_length: 3,
                    label: "SoC temperature (°C)".into(),
                });
            }
            _ => return,
        }
        options.confirm_label = "Next".into();
        options.action = Some(ModalAction::AutomationValue);
        self.open_modal(options);
    }

    /// Validates the value typed in the modal, then advances to the profile
    /// sheet. Returns `false` to keep the modal open with a clear toast.
    pub fn automation_submit_value(&mut self, raw: &str) -> bool {
        let Some(mut draft) = self.pending_automation.clone() else {
            return true;
        };
        let value = raw.trim();
        let normalized = match draft.trigger.as_str() {
            "time" => match parse_hhmm(value) {
                Some((h, m)) => format!("{h:02}:{m:02}"),
                None => {
                    self.toast("Enter a 24-hour time as HH:MM", "alert");
                    return false;
                }
            },
            "battery" => match value.parse::<u32>() {
                Ok(level) if (1..=100).contains(&level) => level.to_string(),
                _ => {
                    self.toast("Enter a battery percentage between 1 and 100", "alert");
                    return false;
                }
            },
            "temp" => match value.parse::<u32>() {
                Ok(level) if (20..=110).contains(&level) => level.to_string(),
                _ => {
                    self.toast("Enter a temperature between 20 and 110°C", "alert");
                    return false;
                }
            },
            _ => return true,
        };
        draft.value = normalized;
        self.pending_automation = Some(draft);
        self.open_choice("automation_action");
        true
    }

    pub fn automation_set_charging(&mut self, value: &str) {
        if let Some(draft) = self.pending_automation.as_mut() {
            draft.value = if value == "unplugged" {
                "unplugged".into()
            } else {
                "plugged".into()
            };
        }
        self.open_choice("automation_action");
    }

    /// User picked what the rule should do next. Actions that need a value
    /// open a second choice; the rest commit immediately.
    pub fn automation_set_action(&mut self, action: &str) {
        let action = canonical_action(action).to_string();
        if let Some(draft) = self.pending_automation.as_mut() {
            draft.action = action.clone();
            draft.action_value.clear();
        }
        match action.as_str() {
            "profile" => self.open_choice("automation_profile"),
            "refresh_rate" => self.open_choice("automation_refresh_rate"),
            "tweak_on" | "tweak_off" => self.open_choice("automation_tweak_key"),
            _ => self.automation_commit(),
        }
    }

    pub fn automation_set_action_value(&mut self, value: &str) {
        if let Some(draft) = self.pending_automation.as_mut() {
            draft.action_value = value.trim().to_string();
        }
        self.automation_commit();
    }

    /// Persists rules to the localStorage mirror and the daemon automation
    /// file. The daemon write is skipped in the browser build.
    pub(crate) fn persist_automation_rules(&mut self) -> bool {
        let local = host::mirror_automation_rules(&self.automation_rules);
        let remote = if host::present() {
            host::save_automation_rules_remote(&self.automation_rules)
        } else {
            false
        };
        if remote {
            self.automation_dirty = true;
        }
        local || remote
    }

    pub fn automation_finish(&mut self, profile: u8) {
        if let Some(draft) = self.pending_automation.as_mut() {
            draft.action = "profile".into();
            draft.profile = profile;
            draft.action_value = profile.to_string();
        }
        let mut options = ModalOptions::new("Profile lock");
        options.body = "Optional. Hold this profile and pause other rules for the chosen number of minutes. Enter 0 for no lock.".into();
        options.icon = "i-lock".into();
        options.tone = "neutral".into();
        options.input = Some(ModalInput {
            value: "0".into(),
            placeholder: "Minutes (0-720)".into(),
            max_length: 3,
            label: "Lock minutes".into(),
        });
        options.confirm_label = "Save rule".into();
        options.action = Some(ModalAction::AutomationLock);
        self.open_modal(options);
    }

    pub fn automation_finish_with_lock(&mut self, minutes: u32) {
        if let Some(draft) = self.pending_automation.as_mut() {
            draft.lock_minutes = minutes;
        }
        self.automation_commit();
    }

    fn push_new_rule(&mut self, draft: AutomationDraft, name: &str) -> bool {
        self.automation_seq = self.automation_seq.wrapping_add(1);
        let stamp = js_sys::Date::now() as u64;
        let id = format!("rule-{stamp:x}-{}", self.automation_seq);
        let raw = AutomationRule {
            id,
            trigger: draft.trigger,
            value: draft.value,
            profile: draft.profile,
            action: draft.action,
            action_value: draft.action_value,
            priority: draft.priority,
            lock_minutes: draft.lock_minutes,
            name: name.to_string(),
            enabled: true,
        };
        let Some(rule) = sanitize_full_rule(&raw) else {
            self.toast("That automation rule is not valid", "alert");
            return false;
        };
        let id = rule.id.clone();
        let summary = rule_summary(&rule);
        self.automation_rules.push(rule);
        self.automation_rules.sort_by(|a, b| b.priority.cmp(&a.priority));
        self.automation_active.remove(&id);
        self.automation_fired.remove(&id);
        self.automation_migrated = true;
        if !self.persist_automation_rules() {
            self.toast(
                &format!("Rule added · {summary} (not persisted — storage unavailable)"),
                "alert",
            );
        } else {
            self.toast(&format!("Automation · {summary}"), "sparkles");
        }
        self.render_automation();
        true
    }

    fn automation_commit(&mut self) {
        let Some(draft) = self.pending_automation.take() else {
            return;
        };
        self.push_new_rule(draft, "");
    }

    /// Adds one of the built-in starter presets. The user can edit or delete
    /// the resulting rule like any other rule.
    pub fn automation_add_preset(&mut self, key: &str) {
        let draft = match key {
            "night_eco" => AutomationDraft {
                trigger: "time".into(),
                value: "22:00".into(),
                profile: 3,
                action: "profile".into(),
                action_value: "3".into(),
                priority: 10,
                lock_minutes: 480,
            },
            "charging_game" => AutomationDraft {
                trigger: "charging".into(),
                value: "plugged".into(),
                profile: 2,
                action: "bypass_on".into(),
                action_value: String::new(),
                priority: 20,
                lock_minutes: 0,
            },
            "thermal_pause" => AutomationDraft {
                trigger: "temp".into(),
                value: "45".into(),
                profile: 2,
                action: "profile".into(),
                action_value: "2".into(),
                priority: 30,
                lock_minutes: 0,
            },
            _ => return,
        };
        let name = match key {
            "night_eco" => "Night Eco",
            "charging_game" => "Charging Game",
            _ => "Thermal Pause",
        };
        self.push_new_rule(draft, name);
    }

    /// Dry-run preview for one rule: shows exactly what the rule would do
    /// without writing config, rule state or audit entries.
    pub fn automation_test(&mut self, id: &str) {
        let Some(rule) = self.automation_rules.iter().find(|rule| rule.id == id) else {
            return;
        };
        let summary = rule_summary(rule);
        let mut options = ModalOptions::new(if rule.name.is_empty() { "Test automation rule" } else { rule.name.as_str() });
        options.icon = "i-sparkles".into();
        options.tone = "neutral".into();
        options.body = format!(
            "{summary}\n\nDry run: nothing changed now. When the trigger matches, the daemon runs: {} ({}){}.",
            rule_action_label(rule),
            rule.action_value,
            if rule.priority != 0 { format!(" · priority {}", rule.priority) } else { String::new() }
        );
        options.confirm_label = "Close".into();
        self.open_modal(options);
    }

    pub fn automation_toggle(&mut self, id: &str) {
        let Some(rule) = self.automation_rules.iter_mut().find(|rule| rule.id == id) else {
            return;
        };
        rule.enabled = !rule.enabled;
        let enabled = rule.enabled;
        self.automation_active.remove(id);
        self.automation_fired.remove(id);
        self.automation_migrated = true;
        self.persist_automation_rules();
        self.render_automation();
        self.toast(
            if enabled {
                "Automation rule enabled"
            } else {
                "Automation rule paused"
            },
            if enabled { "check" } else { "moon" },
        );
    }

    pub fn automation_delete(&mut self, id: &str) {
        let before = self.automation_rules.len();
        self.automation_rules.retain(|rule| rule.id != id);
        if self.automation_rules.len() == before {
            return;
        }
        self.automation_active.remove(id);
        self.automation_fired.remove(id);
        self.automation_migrated = true;
        self.persist_automation_rules();
        self.render_automation();
        self.toast("Automation rule deleted", "trash");
    }

    /// Timer tick: evaluates time/battery/charger rules and applies the first
    /// firing rule's profile through the normal `push_profile` path.
    pub fn run_automation_tick(&mut self) {
        if !self.host.connected || self.automation_rules.is_empty() {
            return;
        }
        // The daemon owns the rule file whenever it is available; never fire
        // the same rule a second time from the WebView.
        if self.automation_daemon_available
            && (self.automation_daemon_rules_present || self.automation_dirty)
        {
            return;
        }
        let now = js_sys::Date::new_0();
        let ctx = AutomationContext {
            hour: now.get_hours(),
            minute: now.get_minutes(),
            day_key: format!(
                "{}-{:02}-{:02}",
                now.get_full_year(),
                now.get_month() + 1,
                now.get_date()
            ),
            battery: self.host.battery,
            temp: self.host.temperature.round() as i32,
            plugged: self.extras.plugged,
        };
        let mut fire: Option<(u8, String)> = None;
        let rules = self.automation_rules.clone();
        for rule in &rules {
            let was_active = self.automation_active.get(&rule.id).copied().unwrap_or(false);
            let last_fired = self
                .automation_fired
                .get(&rule.id)
                .cloned()
                .unwrap_or_default();
            let (should_fire, active, fired_key) =
                eval_automation_rule(rule, &ctx, was_active, &last_fired);
            self.automation_active.insert(rule.id.clone(), active);
            if should_fire {
                self.automation_fired.insert(rule.id.clone(), fired_key);
                if fire.is_none() {
                    fire = Some((rule.profile, rule_summary(rule)));
                }
            }
        }
        if let Some((profile, summary)) = fire {
            let key = host::profile_key(profile as i64);
            if self.push_profile(key) {
                self.toast(&format!("Automation · {summary}"), "sparkles");
            } else {
                self.toast(
                    &format!("Automation could not switch to {}", rule_profile_label(profile)),
                    "alert",
                );
            }
        }
    }

    /// Game Space launch hook: returns the matching enabled game rule and
    /// applies its profile. Returns `true` when a rule handled the launch.
    pub fn automation_on_game_launch(&mut self, pkg: &str) -> bool {
        if self.automation_daemon_available
            && (self.automation_daemon_rules_present || self.automation_dirty)
        {
            return false;
        }
        let Some((profile, summary)) = matching_game_rule(&self.automation_rules, pkg) else {
            return false;
        };
        if !self.host.connected {
            return false;
        }
        let key = host::profile_key(profile as i64);
        if self.push_profile(key) {
            self.toast(&format!("Automation · {summary}"), "sparkles");
            true
        } else {
            false
        }
    }
}

fn set_button_disabled(selector: &str, disabled: bool) {
    let Some(el) = dom::qs(selector) else {
        return;
    };
    if let Some(button) = el.dyn_ref::<HtmlButtonElement>() {
        button.set_disabled(disabled);
    }
    dom::toggle_class(&el, "is-locked", disabled);
    dom::set_attr_el(
        &el,
        "aria-disabled",
        if disabled { "true" } else { "false" },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(trigger: &str, value: &str, profile: u8) -> AutomationRule {
        let (trigger, value, profile) = sanitize_rule(trigger, value, profile).unwrap();
        AutomationRule {
            id: "r1".into(),
            trigger,
            value,
            profile,
            action: "profile".into(),
            action_value: profile.to_string(),
            priority: 0,
            lock_minutes: 0,
            name: String::new(),
            enabled: true,
        }
    }

    #[test]
    fn dns_hostname_validation_matches_contract() {
        assert!(valid_dns_hostname("dns.example.com"));
        assert!(valid_dns_hostname(" one.one.one.one "));
        assert!(valid_dns_hostname("dns.adguard-dns.com"));
        assert!(!valid_dns_hostname("localhost"));
        assert!(!valid_dns_hostname(""));
        assert!(!valid_dns_hostname("-bad.example.com"));
        assert!(!valid_dns_hostname("bad-.example.com"));
        assert!(!valid_dns_hostname("bad..example.com"));
        assert!(!valid_dns_hostname("bad host.example.com"));
        assert!(!valid_dns_hostname(&format!("{}.com", "a".repeat(64))));
    }

    #[test]
    fn dns_value_label_covers_presets_and_custom() {
        assert_eq!(dns_value_label("off", "", true), "Off");
        assert_eq!(dns_value_label("opportunistic", "", true), "Automatic");
        assert_eq!(
            dns_value_label("hostname", "dns.adguard-dns.com", true),
            "AdGuard"
        );
        assert_eq!(
            dns_value_label("hostname", "one.one.one.one", true),
            "Cloudflare"
        );
        assert_eq!(
            dns_value_label("hostname", "dot.example.org", true),
            "dot.example.org"
        );
        assert_eq!(dns_value_label("off", "", false), "Unavailable");
        assert_eq!(dns_preset("Off"), Some(("off", "")));
        assert_eq!(dns_preset("Automatic"), Some(("opportunistic", "")));
        assert_eq!(
            dns_preset("AdGuard"),
            Some(("hostname", "dns.adguard-dns.com"))
        );
        assert_eq!(
            dns_preset("Cloudflare"),
            Some(("hostname", "one.one.one.one"))
        );
        assert_eq!(dns_preset("Custom"), None);
    }

    #[test]
    fn animation_and_charge_mappings_are_exact() {
        assert_eq!(anim_scale("normal"), Some(1.0));
        assert_eq!(anim_scale("fast"), Some(0.5));
        assert_eq!(anim_scale("off"), Some(0.0));
        assert_eq!(anim_scale("custom"), None);
        assert_eq!(anim_mode_label("off", true), "Off (0×)");
        assert_eq!(anim_mode_label("off", false), "Unavailable");
        assert_eq!(charge_limit_percent("Off"), Some(100));
        assert_eq!(charge_limit_percent("80%"), Some(80));
        assert_eq!(charge_limit_percent("85%"), Some(85));
        assert_eq!(charge_limit_percent("90%"), Some(90));
        assert_eq!(charge_limit_percent("75%"), None);
        assert_eq!(charge_limit_label(100, true), "Off (100%)");
        assert_eq!(charge_limit_label(80, true), "Limit at 80%");
        assert_eq!(charge_limit_label(80, false), "Unavailable");
    }

    #[test]
    fn refresh_rates_are_sorted_deduplicated_and_clamped() {
        let value: Value = serde_json::from_str("[120, 60, 90, 60, 10, 300, 120.4]").unwrap();
        assert_eq!(parse_refresh_rates(Some(&value)), vec![60, 90, 120]);
        assert_eq!(parse_refresh_rates(None), Vec::<u32>::new());
    }

    #[test]
    fn hhmm_parsing_accepts_only_valid_times() {
        assert_eq!(parse_hhmm("07:05"), Some((7, 5)));
        assert_eq!(parse_hhmm("23:59"), Some((23, 59)));
        assert_eq!(parse_hhmm("0:00"), Some((0, 0)));
        assert_eq!(parse_hhmm("24:00"), None);
        assert_eq!(parse_hhmm("12:60"), None);
        assert_eq!(parse_hhmm("12"), None);
        assert_eq!(parse_hhmm("ab:cd"), None);
        assert_eq!(parse_hhmm("123:45"), None);
    }

    #[test]
    fn rule_sanitizing_normalizes_values() {
        assert_eq!(
            sanitize_rule("time", "7:5", 1),
            Some(("time".into(), "07:05".into(), 1))
        );
        assert_eq!(
            sanitize_rule("battery", "020", 3),
            Some(("battery".into(), "20".into(), 3))
        );
        assert_eq!(sanitize_rule("battery", "0", 3), None);
        assert_eq!(sanitize_rule("battery", "101", 3), None);
        assert_eq!(
            sanitize_rule("charging", "unplugged", 2),
            Some(("charging".into(), "unplugged".into(), 2))
        );
        assert_eq!(sanitize_rule("charging", "maybe", 2), None);
        assert_eq!(
            sanitize_rule("game", "", 1),
            Some(("game".into(), "any".into(), 1))
        );
        assert_eq!(
            sanitize_rule("game", "com.example.game", 1),
            Some(("game".into(), "com.example.game".into(), 1))
        );
        assert_eq!(sanitize_rule("game", "bad pkg", 1), None);
        assert_eq!(sanitize_rule("time", "08:00", 4), None);
        assert_eq!(sanitize_rule("unknown", "x", 2), None);
    }

    #[test]
    fn loaded_rules_drop_malformed_entries() {
        let loaded = vec![
            AutomationRule {
                id: "ok-1".into(),
                trigger: "time".into(),
                value: "7:00".into(),
                profile: 1,
                enabled: true,
                ..AutomationRule::default()
            },
            AutomationRule {
                id: "".into(),
                trigger: "time".into(),
                value: "08:00".into(),
                profile: 1,
                enabled: true,
                ..AutomationRule::default()
            },
            AutomationRule {
                id: "bad-1".into(),
                trigger: "battery".into(),
                value: "900".into(),
                profile: 2,
                enabled: true,
                ..AutomationRule::default()
            },
        ];
        let clean = sanitize_loaded_rules(loaded);
        assert_eq!(clean.len(), 1);
        assert_eq!(clean[0].value, "07:00");
    }

    #[test]
    fn time_rule_fires_once_per_matching_minute() {
        let r = rule("time", "08:30", 1);
        let ctx = AutomationContext {
            hour: 8,
            minute: 30,
            day_key: "2026-12-18".into(),
            battery: 50,
            temp: 0,
            plugged: None,
        };
        let (fire, active, key) = eval_automation_rule(&r, &ctx, false, "");
        assert!(fire);
        assert!(!active);
        assert_eq!(key, "2026-12-18-08:30");
        let (fire2, _, _) = eval_automation_rule(&r, &ctx, false, &key);
        assert!(!fire2, "same minute must not fire twice");
        let other = AutomationContext {
            hour: 8,
            minute: 31,
            ..ctx.clone()
        };
        let (fire3, _, _) = eval_automation_rule(&r, &other, false, &key);
        assert!(!fire3);
        let next_day = AutomationContext {
            day_key: "2026-12-19".into(),
            ..ctx
        };
        let (fire4, _, _) = eval_automation_rule(&r, &next_day, false, &key);
        assert!(fire4);
    }

    #[test]
    fn battery_rule_is_edge_triggered() {
        let r = rule("battery", "20", 3);
        let low = AutomationContext {
            battery: 18,
            ..Default::default()
        };
        let (fire, active, _) = eval_automation_rule(&r, &low, false, "");
        assert!(fire && active);
        let (fire2, active2, _) = eval_automation_rule(&r, &low, active, "");
        assert!(!fire2 && active2);
        let high = AutomationContext {
            battery: 55,
            ..Default::default()
        };
        let (fire3, active3, _) = eval_automation_rule(&r, &high, true, "");
        assert!(!fire3 && !active3);
        let unknown = AutomationContext {
            battery: -1,
            ..Default::default()
        };
        let (fire4, active4, _) = eval_automation_rule(&r, &unknown, false, "");
        assert!(!fire4 && !active4, "unknown battery must never fire");
    }

    #[test]
    fn charging_rule_requires_known_plug_state() {
        let r = rule("charging", "plugged", 1);
        let plugged = AutomationContext {
            plugged: Some(true),
            ..Default::default()
        };
        let (fire, active, _) = eval_automation_rule(&r, &plugged, false, "");
        assert!(fire && active);
        let (fire2, _, _) = eval_automation_rule(&r, &plugged, active, "");
        assert!(!fire2);
        let unknown = AutomationContext::default();
        let (fire3, active3, _) = eval_automation_rule(&r, &unknown, false, "");
        assert!(!fire3 && !active3);
        let unplug = rule("charging", "unplugged", 2);
        let unplugged = AutomationContext {
            plugged: Some(false),
            ..Default::default()
        };
        let (fire4, _, _) = eval_automation_rule(&unplug, &unplugged, false, "");
        assert!(fire4);
    }

    #[test]
    fn game_rule_never_fires_on_timer_but_matches_launch() {
        let rules = vec![rule("game", "any", 1)];
        let ctx = AutomationContext::default();
        let (fire, active, _) = eval_automation_rule(&rules[0], &ctx, false, "");
        assert!(!fire && !active);
        assert_eq!(
            matching_game_rule(&rules, "com.example.game"),
            Some((1, "Game starts → Performance".to_string()))
        );
        let specific = vec![rule("game", "com.example.game", 3)];
        assert!(matching_game_rule(&specific, "com.other.app").is_none());
        assert!(matching_game_rule(&specific, "com.example.game").is_some());
        let mut paused = specific.clone();
        paused[0].enabled = false;
        assert!(matching_game_rule(&paused, "com.example.game").is_none());
    }

    #[test]
    fn daemon_only_triggers_sanitize_and_describe() {
        let temp = rule("temp", "45", 2);
        assert_eq!(temp.trigger, "temp");
        assert_eq!(temp.value, "45");
        assert_eq!(rule_summary(&temp), "SoC at or above 45°C → Balanced");
        assert_eq!(rule_icon("temp"), "i-thermometer");
        assert!(sanitize_rule("temp", "19", 2).is_none());
        assert!(sanitize_rule("temp", "111", 2).is_none());

        let screen_on = rule("screen_on", "", 1);
        assert_eq!(screen_on.value, "on");
        assert_eq!(rule_summary(&screen_on), "Screen on → Performance");
        let screen_off = rule("screen_off", "anything", 3);
        assert_eq!(screen_off.value, "off");
        assert_eq!(rule_summary(&screen_off), "Screen off → Eco");
        assert_eq!(rule_icon("screen_off"), "i-power");

        let exit = rule("game_stop", "any", 2);
        assert_eq!(rule_summary(&exit), "Game closes → Balanced");
        let specific_exit = rule("game_stop", "com.example.game", 1);
        assert_eq!(
            rule_summary(&specific_exit),
            "com.example.game closes → Performance"
        );
        assert!(sanitize_rule("game_stop", "bad pkg", 2).is_none());

        // These triggers are evaluated by the daemon, not the app timer.
        let ctx = AutomationContext {
            temp: 45,
            ..Default::default()
        };
        assert_eq!(
            eval_automation_rule(&temp, &ctx, false, ""),
            (true, true, String::new())
        );
        let screen_rule = rule("screen_off", "", 3);
        assert!(!eval_automation_rule(&screen_rule, &ctx, false, "").0);
    }

    #[test]
    fn recorder_formatting_never_invents_missing_values() {
        assert_eq!(recorder_fps(-1.0), "—");
        assert_eq!(recorder_fps(59.94), "59.9 fps");
        assert_eq!(recorder_optional_fps(None), "—");
        assert_eq!(recorder_optional_fps(Some(0.0)), "0.0");
        assert_eq!(recorder_jank(None), "—");
        assert_eq!(recorder_jank(Some(0)), "0");
        assert_eq!(recorder_jank(Some(-1)), "—");
        assert_eq!(format_duration(0), "—");
        assert_eq!(format_duration(45), "45s");
        assert_eq!(format_duration(125), "2m 5s");
        assert_eq!(format_duration(3720), "1h 2m");
        assert_eq!(format_size(0), "No CSV");
        assert_eq!(format_size(1536), "1.5 KB");
    }
}
