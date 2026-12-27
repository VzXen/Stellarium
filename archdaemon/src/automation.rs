// Copyright (C) 2026-2027 Zexshia
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
// http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

//! Daemon-side automation engine.
//!
//! Rules live in `/data/adb/.config/AZenith/automation.json`, so they keep
//! running while Stellarium is closed. The schema is shared with the app:
//! `{id, trigger, value, profile, enabled}`. Supported triggers are time of
//! day, battery threshold, charger state, game start/stop, screen on/off and
//! SoC temperature threshold. Each firing rule switches the device profile.
//!
//! Firing a rule switches the daemon to manual mode first (the same behaviour
//! as tapping a profile in Stellarium, because the daemon rejects profile
//! changes while Auto Mode owns the profile). A small status file records the
//! last firing and a rolling history for the Automation sheet.

use crate::bypass::is_plugged;
use crate::config::state::save_daemon_state;
use crate::core::{DaemonContext, ProfileMode, DAEMON_MODES, DAEMON_MODES_APP};
use crate::{log_info, log_warn};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

pub const AUTOMATION_FILE: &str = "/data/adb/.config/AZenith/automation.json";
pub const AUTOMATION_STATUS_FILE: &str = "/data/adb/.config/AZenith/automation_status.json";
const HISTORY_LIMIT: usize = 16;
const MAX_RULES: usize = 32;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AutomationRule {
    pub id: String,
    pub trigger: String,
    #[serde(default)]
    pub value: String,
    #[serde(default = "default_profile")]
    pub profile: u8,
    #[serde(default = "default_enabled")]
    pub enabled: bool,
}

fn default_profile() -> u8 {
    2
}

fn default_enabled() -> bool {
    true
}

#[derive(Deserialize)]
#[serde(untagged)]
enum RawAutomation {
    List(Vec<AutomationRule>),
    Wrapped { rules: Vec<AutomationRule> },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AutomationFire {
    pub at: u64,
    pub rule_id: String,
    pub trigger: String,
    pub value: String,
    pub profile: u8,
    pub summary: String,
}

#[derive(Clone, Debug, Serialize)]
struct AutomationStatusFile {
    running: bool,
    pid: u32,
    rule_count: usize,
    enabled_count: usize,
    updated_at: u64,
    last_fired: Option<AutomationFire>,
    history: Vec<AutomationFire>,
}

/// Runtime state for daemon automation. Kept inside `DaemonContext` so the
/// main loop and inotify reload share the same rule set and edge state.
#[derive(Clone, Debug, Default)]
pub struct AutomationEngine {
    rules: Vec<AutomationRule>,
    active: HashMap<String, bool>,
    fired: HashMap<String, String>,
    prev_screen_on: Option<bool>,
    prev_game: Option<String>,
    primed: bool,
    last_status_write_sec: u64,
    last_fired: Option<AutomationFire>,
    history: Vec<AutomationFire>,
}

impl AutomationEngine {
    pub fn has_rules(&self) -> bool {
        !self.rules.is_empty()
    }

    /// Upper bound for the main loop's poll timeout so time rules wake at the
    /// next minute boundary and sensor rules are sampled promptly.
    pub fn poll_timeout_ms(&self) -> Option<i32> {
        let enabled: Vec<&AutomationRule> = self.rules.iter().filter(|r| r.enabled).collect();
        if enabled.is_empty() {
            return None;
        }
        let has_time = enabled.iter().any(|r| r.trigger == "time");
        let has_other = enabled.iter().any(|r| r.trigger != "time");
        let mut cap: Option<i32> = if has_other { Some(2000) } else { None };
        if has_time {
            if let Some(ms) = ms_until_next_minute() {
                cap = Some(cap.map_or(ms, |current| current.min(ms)));
            }
        }
        cap
    }

    fn load_from_disk(&self) -> Option<Vec<AutomationRule>> {
        let raw = fs::read_to_string(AUTOMATION_FILE).ok()?;
        let parsed: RawAutomation = serde_json::from_str(&raw).ok()?;
        let raw_rules = match parsed {
            RawAutomation::List(rules) => rules,
            RawAutomation::Wrapped { rules } => rules,
        };
        Some(sanitize_loaded_rules(raw_rules))
    }

    fn write_status(&self) {
        let status = AutomationStatusFile {
            running: true,
            pid: std::process::id(),
            rule_count: self.rules.len(),
            enabled_count: self.rules.iter().filter(|r| r.enabled).count(),
            updated_at: now_epoch_secs(),
            last_fired: self.last_fired.clone(),
            history: self.history.clone(),
        };
        let Ok(bytes) = serde_json::to_vec(&status) else {
            return;
        };
        if let Err(error) =
            archconfig::write_atomic_in_dir(Path::new(AUTOMATION_STATUS_FILE), &bytes, 0o600)
        {
            log_warn!("automation", "failed to write status err={}", error);
        }
    }

    fn reload(&mut self) {
        match self.load_from_disk() {
            Some(rules) => {
                let count = rules.len();
                self.rules = rules;
                let ids: std::collections::HashSet<String> =
                    self.rules.iter().map(|rule| rule.id.clone()).collect();
                // Keep edge state for rules that survive a reload; otherwise a
                // battery/temperature rule that is already active would fire
                // again after an unrelated rule was added or edited.
                self.active.retain(|id, _| ids.contains(id));
                self.fired.retain(|id, _| ids.contains(id));
                log_info!("automation", "rules loaded count={}", count);
            }
            None => {
                // Missing file means no daemon rules; malformed JSON keeps the
                // previously loaded rules instead of disabling automation
                // because of a transient partial write.
                if Path::new(AUTOMATION_FILE).exists() {
                    log_warn!("automation", "automation.json is unreadable; keeping previous rules");
                    return;
                }
                self.rules.clear();
                self.active.clear();
                self.fired.clear();
                log_info!("automation", "rules file missing; daemon automation idle");
            }
        }
        self.write_status();
    }

    fn observe(&self, ctx: &DaemonContext) -> Observation {
        let need = |triggers: &[&str]| {
            self.rules
                .iter()
                .any(|rule| rule.enabled && triggers.contains(&rule.trigger.as_str()))
        };
        let (hour, minute, day_key) = local_time();
        let (battery, _) = if need(&["battery"]) {
            crate::guard::read_battery(ctx)
        } else {
            (-1, false)
        };
        let temp = if need(&["temp"]) {
            crate::guard::read_soc_temp_c()
        } else {
            None
        };
        let plugged = if need(&["charging"]) {
            Some(is_plugged())
        } else {
            None
        };
        Observation {
            hour,
            minute,
            day_key,
            battery,
            temp,
            plugged,
            screen_on: crate::profile::get_screenstate(&ctx.current_system_cache),
            game: ctx.game.gamestart.clone(),
        }
    }

    fn tick_inner(&mut self, ctx: &mut DaemonContext) {
        if self.rules.is_empty() {
            self.primed = true;
            return;
        }

        let obs = self.observe(ctx);
        let first_tick = !self.primed;
        let screen_changed = !first_tick && self.prev_screen_on != Some(obs.screen_on);
        let game_started: Option<String> = if !first_tick {
            match (&self.prev_game, &obs.game) {
                (Some(prev), Some(current)) if prev != current => Some(current.clone()),
                (None, Some(current)) => Some(current.clone()),
                _ => None,
            }
        } else {
            None
        };
        let game_stopped: Option<String> = if !first_tick {
            match (&self.prev_game, &obs.game) {
                (Some(prev), None) => Some(prev.clone()),
                (Some(prev), Some(current)) if prev != current => Some(prev.clone()),
                _ => None,
            }
        } else {
            None
        };

        let mut candidate: Option<AutomationRule> = None;
        for rule in &self.rules {
            if !rule.enabled {
                self.active.remove(&rule.id);
                continue;
            }
            let was_active = self.active.get(&rule.id).copied().unwrap_or(false);
            let last_fired = self.fired.get(&rule.id).cloned().unwrap_or_default();
            let (should_fire, new_active, new_fired) = eval_rule(
                rule,
                &obs,
                &EvalEdges {
                    first_tick,
                    screen_changed,
                    game_started: game_started.as_deref(),
                    game_stopped: game_stopped.as_deref(),
                },
                was_active,
                &last_fired,
            );
            self.active.insert(rule.id.clone(), new_active);
            if !new_fired.is_empty() {
                self.fired.insert(rule.id.clone(), new_fired);
            }
            if should_fire && candidate.is_none() {
                candidate = Some(rule.clone());
            }
        }

        self.prev_screen_on = Some(obs.screen_on);
        self.prev_game = obs.game;
        self.primed = true;

        let mut fired = false;
        if let Some(rule) = candidate {
            fired = true;
            let summary = rule_summary(&rule);
            let fire = AutomationFire {
                at: now_epoch_secs(),
                rule_id: rule.id.clone(),
                trigger: rule.trigger.clone(),
                value: rule.value.clone(),
                profile: rule.profile,
                summary: summary.clone(),
            };
            apply_profile(ctx, rule.profile, &summary);
            self.last_fired = Some(fire.clone());
            self.history.push(fire);
            if self.history.len() > HISTORY_LIMIT {
                let drop = self.history.len() - HISTORY_LIMIT;
                self.history.drain(0..drop);
            }
        }
        // The engine wakes every two seconds while sensor rules are armed;
        // rewriting the status file on every tick would be needless flash
        // wear. Write on a firing or as a one-minute heartbeat.
        let now = now_epoch_secs();
        if fired || now.saturating_sub(self.last_status_write_sec) >= 60 {
            self.last_status_write_sec = now;
            self.write_status();
        }
    }
}

struct Observation {
    hour: u32,
    minute: u32,
    day_key: String,
    battery: i32,
    temp: Option<i32>,
    plugged: Option<bool>,
    screen_on: bool,
    game: Option<String>,
}

struct EvalEdges<'a> {
    first_tick: bool,
    screen_changed: bool,
    game_started: Option<&'a str>,
    game_stopped: Option<&'a str>,
}

/// Evaluates one rule. Returns `(should_fire, new_active, new_fired_key)`.
fn eval_rule(
    rule: &AutomationRule,
    obs: &Observation,
    edges: &EvalEdges<'_>,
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
            let active = obs.hour == h && obs.minute == m;
            let key = format!("{}-{h:02}:{m:02}", obs.day_key);
            let fire = active && last_fired != key;
            let next_key = if active { key } else { last_fired.to_string() };
            (fire, false, next_key)
        }
        "battery" => {
            let Ok(threshold) = rule.value.parse::<i32>() else {
                return (false, false, last_fired.to_string());
            };
            let active = obs.battery >= 0 && obs.battery <= threshold;
            (active && !was_active, active, last_fired.to_string())
        }
        "charging" => {
            let active = match (rule.value.as_str(), obs.plugged) {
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
            let active = obs.temp.map(|value| value >= threshold).unwrap_or(false);
            (active && !was_active, active, last_fired.to_string())
        }
        "screen_on" => {
            let active = obs.screen_on;
            (
                !edges.first_tick && edges.screen_changed && active,
                active,
                last_fired.to_string(),
            )
        }
        "screen_off" => {
            let active = !obs.screen_on;
            (
                !edges.first_tick && edges.screen_changed && active,
                active,
                last_fired.to_string(),
            )
        }
        "game" => {
            let fire = edges
                .game_started
                .map(|pkg| rule.value == "any" || rule.value == pkg)
                .unwrap_or(false);
            (fire, false, last_fired.to_string())
        }
        "game_stop" => {
            let fire = edges
                .game_stopped
                .map(|pkg| rule.value == "any" || rule.value == pkg)
                .unwrap_or(false);
            (fire, false, last_fired.to_string())
        }
        _ => (false, false, last_fired.to_string()),
    }
}

fn apply_profile(ctx: &mut DaemonContext, profile: u8, summary: &str) {
    if ctx.config.auto_mode {
        match archconfig::update_with_source("automation", |cfg| {
            cfg.auto_mode = false;
        }) {
            Ok(new_cfg) => {
                ctx.config = new_cfg;
                let _ = crate::io::write2file(DAEMON_MODES, false, false, "0\n");
                let _ = crate::io::write2file(DAEMON_MODES_APP, false, false, "0\n");
                set_prev_ai_state(ctx, "0");
                log_info!("automation", "auto mode disabled for profile rule");
            }
            Err(error) => {
                log_warn!(
                    "automation",
                    "could not persist auto_mode=false err={}",
                    error
                );
                // Keep in-memory mode consistent so the profile still applies.
                ctx.config.auto_mode = false;
                let _ = crate::io::write2file(DAEMON_MODES, false, false, "0\n");
                let _ = crate::io::write2file(DAEMON_MODES_APP, false, false, "0\n");
                set_prev_ai_state(ctx, "0");
            }
        }
    }
    ctx.profile.cur_mode = ProfileMode::from_i32(profile as i32);
    ctx.need_profile_checkup = false;
    crate::profile::run_profiler(profile as i32, ctx);
    save_daemon_state(ctx);
    log_info!(
        "automation",
        "rule fired summary='{}' profile={}",
        summary,
        profile
    );
    crate::util::notify("Automation", summary, false, 0, None);
}

fn set_prev_ai_state(ctx: &mut DaemonContext, value: &str) {
    let bytes = value.as_bytes();
    let n = bytes.len().min(ctx.prev_ai_state.len() - 1);
    ctx.prev_ai_state[..n].copy_from_slice(&bytes[..n]);
    ctx.prev_ai_state[n] = 0;
}

/// Validates a `HH:MM` 24-hour clock string and returns `(hour, minute)`.
fn parse_hhmm(raw: &str) -> Option<(u32, u32)> {
    let value = raw.trim();
    let (h, m) = value.split_once(':')?;
    if h.is_empty() || h.len() > 2 || m.is_empty() || m.len() > 2 {
        return None;
    }
    if !h.bytes().all(|b| b.is_ascii_digit()) || !m.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let hour: u32 = h.parse().ok()?;
    let minute: u32 = m.parse().ok()?;
    (hour <= 23 && minute <= 59).then_some((hour, minute))
}

fn valid_package(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 100
        && value.contains('.')
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'_')
}

/// Canonicalizes one stored rule. Invalid rules are dropped.
fn sanitize_rule(rule: &AutomationRule) -> Option<AutomationRule> {
    if !(1..=3).contains(&rule.profile) {
        return None;
    }
    let id: String = rule
        .id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(48)
        .collect();
    if id.is_empty() {
        return None;
    }
    let trigger = rule.trigger.trim();
    let raw_value = rule.value.trim();
    let value = match trigger {
        "time" => {
            let (h, m) = parse_hhmm(raw_value)?;
            format!("{h:02}:{m:02}")
        }
        "battery" => {
            let level: u32 = raw_value.parse().ok()?;
            if !(1..=100).contains(&level) {
                return None;
            }
            level.to_string()
        }
        "charging" => match raw_value {
            "plugged" | "unplugged" => raw_value.to_string(),
            _ => return None,
        },
        "temp" => {
            let threshold: i32 = raw_value.parse().ok()?;
            if !(20..=110).contains(&threshold) {
                return None;
            }
            threshold.to_string()
        }
        "game" | "game_stop" => {
            if raw_value.is_empty() || raw_value.eq_ignore_ascii_case("any") {
                "any".into()
            } else if valid_package(raw_value) {
                raw_value.to_string()
            } else {
                return None;
            }
        }
        "screen_on" => "on".into(),
        "screen_off" => "off".into(),
        _ => return None,
    };
    Some(AutomationRule {
        id,
        trigger: trigger.to_string(),
        value,
        profile: rule.profile,
        enabled: rule.enabled,
    })
}

fn sanitize_loaded_rules(raw: Vec<AutomationRule>) -> Vec<AutomationRule> {
    raw.into_iter()
        .take(MAX_RULES)
        .filter_map(|rule| sanitize_rule(&rule))
        .collect()
}

fn profile_label(profile: u8) -> &'static str {
    match profile {
        1 => "Performance",
        3 => "Eco",
        _ => "Balanced",
    }
}

fn rule_summary(rule: &AutomationRule) -> String {
    let target = profile_label(rule.profile);
    match rule.trigger.as_str() {
        "time" => format!("At {} → {}", rule.value, target),
        "battery" => format!("Battery at or below {}% → {}", rule.value, target),
        "charging" => format!(
            "Charger {} → {}",
            if rule.value == "unplugged" {
                "unplugged"
            } else {
                "plugged in"
            },
            target
        ),
        "temp" => format!("SoC at or above {}°C → {}", rule.value, target),
        "screen_on" => format!("Screen on → {}", target),
        "screen_off" => format!("Screen off → {}", target),
        "game" => {
            if rule.value == "any" {
                format!("Game launched → {}", target)
            } else {
                format!("Launch {} → {}", rule.value, target)
            }
        }
        "game_stop" => {
            if rule.value == "any" {
                format!("Game closed → {}", target)
            } else {
                format!("{} closes → {}", rule.value, target)
            }
        }
        _ => format!("Rule → {}", target),
    }
}

fn now_epoch_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn local_time() -> (u32, u32, String) {
    let secs = now_epoch_secs() as libc::time_t;
    unsafe {
        let mut tm = std::mem::zeroed::<libc::tm>();
        if libc::localtime_r(&secs, &mut tm).is_null() {
            return (0, 0, "1970-01-01".into());
        }
        (
            tm.tm_hour.clamp(0, 23) as u32,
            tm.tm_min.clamp(0, 59) as u32,
            format!(
                "{:04}-{:02}-{:02}",
                tm.tm_year + 1900,
                tm.tm_mon + 1,
                tm.tm_mday
            ),
        )
    }
}

fn ms_until_next_minute() -> Option<i32> {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?;
    let ms = now.as_millis() as u64;
    let in_minute = ms % 60_000;
    let remaining = 60_000u64.saturating_sub(in_minute).max(50) as i32;
    Some(remaining)
}

// ---------------------------------------------------------------------------
// DaemonContext integration (free functions avoid borrow conflicts)
// ---------------------------------------------------------------------------

pub fn load_initial(ctx: &mut DaemonContext) {
    let mut engine = std::mem::take(&mut ctx.automation);
    engine.reload();
    ctx.automation = engine;
}

pub fn reload(ctx: &mut DaemonContext) {
    let mut engine = std::mem::take(&mut ctx.automation);
    engine.reload();
    ctx.automation = engine;
}

pub fn tick(ctx: &mut DaemonContext) {
    let mut engine = std::mem::take(&mut ctx.automation);
    engine.tick_inner(ctx);
    ctx.automation = engine;
}

pub fn handle_file_event(ctx: &mut DaemonContext) {
    reload(ctx);
}

/// CLI diagnostics: prints the rule file and daemon status as JSON.
pub fn handle_status() -> i32 {
    let rules = match fs::read_to_string(AUTOMATION_FILE) {
        Ok(raw) => serde_json::from_str::<serde_json::Value>(&raw)
            .unwrap_or_else(|_| serde_json::json!([])),
        Err(_) => serde_json::json!([]),
    };
    let status = fs::read_to_string(AUTOMATION_STATUS_FILE)
        .ok()
        .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
        .unwrap_or(serde_json::Value::Null);
    let out = serde_json::json!({
        "ok": true,
        "rules": rules,
        "status": status,
    });
    println!("{}", out);
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(trigger: &str, value: &str, profile: u8) -> AutomationRule {
        sanitize_rule(&AutomationRule {
            id: "rule-1".into(),
            trigger: trigger.into(),
            value: value.into(),
            profile,
            enabled: true,
        })
        .unwrap()
    }

    fn obs() -> Observation {
        Observation {
            hour: 8,
            minute: 30,
            day_key: "2026-12-27".into(),
            battery: 50,
            temp: Some(45),
            plugged: Some(false),
            screen_on: true,
            game: None,
        }
    }

    fn edges() -> EvalEdges<'static> {
        EvalEdges {
            first_tick: false,
            screen_changed: false,
            game_started: None,
            game_stopped: None,
        }
    }

    #[test]
    fn sanitizes_supported_triggers() {
        assert_eq!(rule("time", "7:5", 1).value, "07:05");
        assert_eq!(rule("battery", "020", 3).value, "20");
        assert_eq!(rule("temp", "45", 2).value, "45");
        assert_eq!(rule("screen_off", "", 2).value, "off");
        assert_eq!(rule("game_stop", "any", 2).value, "any");
        assert_eq!(rule("game", "com.example.game", 1).value, "com.example.game");
        assert_eq!(rule_summary(&rule("temp", "45", 2)), "SoC at or above 45°C → Balanced");
        assert!(sanitize_rule(&AutomationRule {
            id: "bad".into(),
            trigger: "temp".into(),
            value: "10".into(),
            profile: 2,
            enabled: true,
        })
        .is_none());
        assert!(sanitize_rule(&AutomationRule {
            id: "bad".into(),
            trigger: "game".into(),
            value: "bad pkg".into(),
            profile: 2,
            enabled: true,
        })
        .is_none());
    }

    #[test]
    fn time_fires_once_per_matching_minute() {
        let r = rule("time", "08:30", 1);
        let o = obs();
        let (fire, _, key) = eval_rule(&r, &o, &edges(), false, "");
        assert!(fire);
        assert_eq!(key, "2026-12-27-08:30");
        let (fire2, _, _) = eval_rule(&r, &o, &edges(), false, &key);
        assert!(!fire2);
    }

    #[test]
    fn battery_and_temp_are_edge_triggered() {
        let low = rule("battery", "20", 3);
        let mut o = obs();
        o.battery = 15;
        let (fire, active, _) = eval_rule(&low, &o, &edges(), false, "");
        assert!(fire && active);
        let (fire2, _, _) = eval_rule(&low, &o, &edges(), active, "");
        assert!(!fire2);

        let hot = rule("temp", "40", 2);
        let (fire3, active3, _) = eval_rule(&hot, &o, &edges(), false, "");
        assert!(fire3 && active3);
        o.temp = Some(39);
        let (fire4, active4, _) = eval_rule(&hot, &o, &edges(), active3, "");
        assert!(!fire4 && !active4);
    }

    #[test]
    fn screen_edges_ignore_first_tick() {
        let off = rule("screen_off", "", 3);
        let mut o = obs();
        o.screen_on = false;
        let first = EvalEdges {
            first_tick: true,
            ..edges()
        };
        let (fire, _, _) = eval_rule(&off, &o, &first, false, "");
        assert!(!fire);
        let changed = EvalEdges {
            screen_changed: true,
            ..edges()
        };
        let (fire2, _, _) = eval_rule(&off, &o, &changed, false, "");
        assert!(fire2);
    }

    #[test]
    fn game_rules_fire_on_start_and_stop() {
        let any = rule("game", "any", 1);
        let specific = rule("game", "com.example.game", 2);
        let stop = rule("game_stop", "any", 3);
        let started = EvalEdges {
            game_started: Some("com.example.game"),
            ..edges()
        };
        assert!(eval_rule(&any, &obs(), &started, false, "").0);
        assert!(eval_rule(&specific, &obs(), &started, false, "").0);
        let stopped = EvalEdges {
            game_stopped: Some("com.example.game"),
            ..edges()
        };
        assert!(eval_rule(&stop, &obs(), &stopped, false, "").0);
        assert!(!eval_rule(&stop, &obs(), &edges(), false, "").0);
    }

    #[test]
    fn poll_timeout_tracks_active_rules() {
        let mut engine = AutomationEngine::default();
        assert_eq!(engine.poll_timeout_ms(), None);
        engine.rules.push(rule("time", "08:30", 1));
        let ms = engine.poll_timeout_ms().unwrap();
        assert!(ms > 0 && ms <= 60_000);
        engine.rules.push(rule("temp", "45", 2));
        assert!(engine.poll_timeout_ms().unwrap() <= 2000);
    }
}
