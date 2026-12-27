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
//! `{id, trigger, value, action, action_value, profile, priority,
//! lock_minutes, name, enabled}`. Older files without the action fields keep
//! working: they default to a profile switch.
//!
//! Supported triggers are time of day, battery threshold, charger state, game
//! start/stop, screen on/off and SoC temperature threshold. Actions can switch
//! profile, toggle charging bypass, set the refresh rate, toggle ThermalCore,
//! start or stop the FPS recorder, toggle Do Not Disturb or change one boolean
//! tweak key. Rules are evaluated by priority (highest first); when several
//! match on the same tick only the winner executes and the conflict is logged.
//! A profile switch with `lock_minutes` holds the profile and pauses other
//! rules until the timer expires.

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
    #[serde(default = "default_action")]
    pub action: String,
    #[serde(default)]
    pub action_value: String,
    #[serde(default)]
    pub priority: i32,
    #[serde(default)]
    pub lock_minutes: u32,
    #[serde(default)]
    pub name: String,
    #[serde(default = "default_enabled")]
    pub enabled: bool,
}

fn default_profile() -> u8 {
    2
}

fn default_action() -> String {
    "profile".into()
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
    #[serde(default)]
    pub action: String,
    #[serde(default)]
    pub action_value: String,
    #[serde(default)]
    pub priority: i32,
    pub summary: String,
}

#[derive(Clone, Debug, Serialize)]
struct AutomationLockStatus {
    rule_id: String,
    profile: u8,
    until: u64,
    remaining_secs: u64,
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
    lock: Option<AutomationLockStatus>,
}

#[derive(Clone, Debug)]
struct EngineLock {
    rule_id: String,
    profile: u8,
    until: u64,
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
    lock: Option<EngineLock>,
}

impl AutomationEngine {
    pub fn has_rules(&self) -> bool {
        !self.rules.is_empty()
    }

    fn lock_remaining_secs(&self) -> u64 {
        self.lock
            .as_ref()
            .map(|lock| lock.until.saturating_sub(now_epoch_secs()))
            .unwrap_or(0)
    }

    /// Upper bound for the main loop's poll timeout so time rules wake at the
    /// next minute boundary, sensor rules are sampled promptly and an expired
    /// profile lock wakes the engine even when no other rule is armed.
    pub fn poll_timeout_ms(&self) -> Option<i32> {
        let enabled: Vec<&AutomationRule> = self.rules.iter().filter(|r| r.enabled).collect();
        if enabled.is_empty() && self.lock.is_none() {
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
        if let Some(lock) = &self.lock {
            let remaining = lock.until.saturating_sub(now_epoch_secs());
            let ms = (remaining.saturating_mul(1000).min(i32::MAX as u64) as i32).max(200);
            cap = Some(cap.map_or(ms, |current| current.min(ms)));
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
        let now = now_epoch_secs();
        let lock = self.lock.as_ref().and_then(|lock| {
            let remaining = lock.until.saturating_sub(now);
            (remaining > 0).then(|| AutomationLockStatus {
                rule_id: lock.rule_id.clone(),
                profile: lock.profile,
                until: lock.until,
                remaining_secs: remaining,
            })
        });
        let status = AutomationStatusFile {
            running: true,
            pid: std::process::id(),
            rule_count: self.rules.len(),
            enabled_count: self.rules.iter().filter(|r| r.enabled).count(),
            updated_at: now,
            last_fired: self.last_fired.clone(),
            history: self.history.clone(),
            lock,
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
                if let Some(lock) = &self.lock {
                    if !ids.contains(&lock.rule_id) {
                        self.lock = None;
                    }
                }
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
                self.lock = None;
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
        let now = now_epoch_secs();
        let mut lock_expired = false;
        if let Some(lock) = &self.lock {
            if now >= lock.until {
                log_info!(
                    "automation",
                    "profile lock expired rule_id={} profile={}",
                    lock.rule_id,
                    lock.profile
                );
                self.lock = None;
                lock_expired = true;
            }
        }
        if self.rules.is_empty() {
            self.primed = true;
            if lock_expired {
                self.write_status();
            }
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

        let mut candidates: Vec<AutomationRule> = Vec::new();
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
            if should_fire {
                candidates.push(rule.clone());
            }
        }

        self.prev_screen_on = Some(obs.screen_on);
        self.prev_game = obs.game;
        self.primed = true;

        let mut fired = false;
        if !candidates.is_empty() {
            if let Some(lock) = &self.lock {
                let remaining = lock.until.saturating_sub(now);
                log_info!(
                    "automation",
                    "rules held by profile lock rule_id={} remaining={}s candidates={}",
                    lock.rule_id,
                    remaining,
                    candidates.len()
                );
            } else {
                candidates.sort_by(|a, b| b.priority.cmp(&a.priority));
                let winner = candidates[0].clone();
                if candidates.len() > 1 {
                    let losers: Vec<String> = candidates[1..]
                        .iter()
                        .map(|rule| format!("{}:p{}", rule.id, rule.priority))
                        .collect();
                    log_info!(
                        "automation",
                        "conflict winner={} priority={} losers=[{}]",
                        winner.id,
                        winner.priority,
                        losers.join(",")
                    );
                }
                let summary = rule_summary(&winner);
                let result = execute_action(ctx, &winner);
                fired = true;
                let action = canonical_action(&winner.action);
                let fire = AutomationFire {
                    at: now,
                    rule_id: winner.id.clone(),
                    trigger: winner.trigger.clone(),
                    value: winner.value.clone(),
                    profile: winner.profile,
                    action: action.to_string(),
                    action_value: winner.action_value.clone(),
                    priority: winner.priority,
                    summary: summary.clone(),
                };
                match &result {
                    Ok(()) => {
                        log_info!(
                            "automation",
                            "rule fired rule_id={} priority={} action={} value={} summary='{}'",
                            winner.id,
                            winner.priority,
                            action,
                            winner.action_value,
                            summary
                        );
                        crate::util::notify("Automation", &summary, false, 0, None);
                        if winner.action == "profile" && winner.lock_minutes > 0 {
                            let until = now + (winner.lock_minutes as u64) * 60;
                            self.lock = Some(EngineLock {
                                rule_id: winner.id.clone(),
                                profile: winner.profile,
                                until,
                            });
                            log_info!(
                                "automation",
                                "profile lock set rule_id={} profile={} minutes={} until={}",
                                winner.id,
                                winner.profile,
                                winner.lock_minutes,
                                until
                            );
                        }
                    }
                    Err(error) => {
                        log_warn!(
                            "automation",
                            "rule fired with error rule_id={} action={} err={}",
                            winner.id,
                            action,
                            error
                        );
                        crate::util::notify(
                            "Automation",
                            &format!("{} · failed: {}", summary, error),
                            false,
                            0,
                            None,
                        );
                    }
                }
                self.last_fired = Some(fire.clone());
                self.history.push(fire);
                if self.history.len() > HISTORY_LIMIT {
                    let drop = self.history.len() - HISTORY_LIMIT;
                    self.history.drain(0..drop);
                }
            }
        }
        // The engine wakes every two seconds while sensor rules are armed;
        // rewriting the status file on every tick would be needless flash
        // wear. Write on a firing, lock change, or as a one-minute heartbeat.
        if fired || lock_expired || now.saturating_sub(self.last_status_write_sec) >= 60 {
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

fn apply_profile(ctx: &mut DaemonContext, profile: u8) {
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
}

fn set_prev_ai_state(ctx: &mut DaemonContext, value: &str) {
    let bytes = value.as_bytes();
    let n = bytes.len().min(ctx.prev_ai_state.len() - 1);
    ctx.prev_ai_state[..n].copy_from_slice(&bytes[..n]);
    ctx.prev_ai_state[n] = 0;
}

fn canonical_action(action: &str) -> &'static str {
    match action {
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
    let Some(first) = chars.next() else {
        return false;
    };
    if !first.is_ascii_lowercase() {
        return false;
    }
    if key.len() > 48 || !chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_') {
        return false;
    }
    !matches!(key, "auto_mode" | "disable_tweak" | "bypass_path" | "bypass_chg")
}

/// Updates config.json with the automation audit source and applies the same
/// change through the daemon's config watcher so in-memory state stays in sync.
fn persist_action_config(
    ctx: &mut DaemonContext,
    mutator: impl FnOnce(&mut archconfig::AZenithConfig) -> Result<(), String>,
) -> Result<(), String> {
    let mut failure: Option<String> = None;
    let result = archconfig::update_with_source("automation", |cfg| {
        if let Err(error) = mutator(cfg) {
            failure = Some(error);
        }
    });
    if let Some(error) = failure {
        return Err(error);
    }
    result.map_err(|error| format!("write config: {}", error))?;
    crate::ipc::apply_config_change_from_automation(ctx);
    Ok(())
}

/// Runs the winning rule's action. Returns an error message for the log and
/// notification; the rule is still recorded as fired.
fn execute_action(ctx: &mut DaemonContext, rule: &AutomationRule) -> Result<(), String> {
    let action = canonical_action(&rule.action);
    match action {
        "profile" => {
            apply_profile(ctx, rule.profile);
            Ok(())
        }
        "bypass_on" => {
            // The config watcher applies bypass_chg through handle_dynamic_bypass
            // right after this write, including the plugged/unplugged check.
            persist_action_config(ctx, |cfg| {
                cfg.bypass_chg = true;
                Ok(())
            })?;
            log_info!("automation", "bypass charging enabled action=bypass_on");
            Ok(())
        }
        "bypass_off" => {
            persist_action_config(ctx, |cfg| {
                cfg.bypass_chg = false;
                Ok(())
            })?;
            log_info!("automation", "bypass charging disabled action=bypass_off");
            Ok(())
        }
        "refresh_rate" => {
            if rule.action_value == "auto" {
                crate::shell::systemv("settings delete system min_refresh_rate");
                crate::shell::systemv("settings delete system peak_refresh_rate");
                log_info!("automation", "refresh rate set to auto");
            } else {
                let rate: i32 = rule
                    .action_value
                    .parse()
                    .map_err(|_| "invalid refresh rate value".to_string())?;
                crate::config::refresh_rate::apply_dynamic_refresh_rate(rate);
                log_info!("automation", "refresh rate applied hz={}", rate);
            }
            Ok(())
        }
        "thermal_core_on" | "thermal_core_off" => {
            let on = action == "thermal_core_on";
            persist_action_config(ctx, move |cfg| {
                cfg.thermalcore = on;
                Ok(())
            })?;
            let rc = crate::shell::systemv(&format!(
                "sys.azenith-profilesettings setthermalcore {}",
                if on { 1 } else { 0 }
            ));
            if rc != 0 {
                log_warn!("automation", "setthermalcore {} exited rc={}", if on { 1 } else { 0 }, rc);
                return Err(format!("ThermalCore {} command exited {}", if on { "start" } else { "stop" }, rc));
            }
            log_info!("automation", "thermalcore toggled on={}", on);
            Ok(())
        }
        "recorder_start" => {
            crate::recorder::automation_action(ctx, "start");
            if ctx.recorder.is_active() {
                log_info!("automation", "recorder started action=recorder_start");
                Ok(())
            } else {
                Err("no active game to record".into())
            }
        }
        "recorder_stop" => {
            crate::recorder::automation_action(ctx, "stop");
            log_info!("automation", "recorder stopped action=recorder_stop");
            Ok(())
        }
        "dnd_on" | "dnd_off" => {
            let on = action == "dnd_on";
            persist_action_config(ctx, move |cfg| {
                cfg.dnd = on;
                Ok(())
            })?;
            crate::shell::systemv(&format!(
                "sys.azenith-profilesettings {}",
                if on { "enableDND" } else { "disableDND" }
            ));
            ctx.dnd_enabled = on;
            log_info!("automation", "dnd toggled on={}", on);
            Ok(())
        }
        "tweak_on" | "tweak_off" => {
            let key = rule.action_value.as_str();
            if !valid_tweak_key(key) {
                return Err(format!("tweak key '{}' is not allowed", key));
            }
            let on = action == "tweak_on";
            let current = archconfig::load().get_key(key).map_err(|error| error.to_string())?;
            if archconfig::parse_bool_flexible(&current).is_none() {
                return Err(format!("tweak '{}' is not a boolean setting", key));
            }
            let value = if on { "true" } else { "false" };
            persist_action_config(ctx, |cfg| cfg.set_key(key, value))?;
            log_info!("automation", "tweak set key={} value={}", key, value);
            Ok(())
        }
        _ => Err(format!("unsupported action '{}'", rule.action)),
    }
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

/// Canonicalizes one stored rule. Invalid rules are dropped. Rules without
/// action fields (older automation.json) become profile switches.
fn sanitize_rule(rule: &AutomationRule) -> Option<AutomationRule> {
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

    let action = canonical_action(rule.action.trim());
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
                if !(30..=240).contains(&hz) {
                    return None;
                }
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
        "bypass_on" | "bypass_off" | "thermal_core_on" | "thermal_core_off"
        | "recorder_start" | "recorder_stop" | "dnd_on" | "dnd_off" => {
            (2, String::new())
        }
        _ => return None,
    };

    let name: String = rule
        .name
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(48)
        .collect();
    Some(AutomationRule {
        id,
        trigger: trigger.to_string(),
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

/// Sanitizes and orders rules by explicit priority (highest first). The sort
/// is stable, so rules with the same priority keep their stored order.
fn sanitize_loaded_rules(raw: Vec<AutomationRule>) -> Vec<AutomationRule> {
    let mut rules: Vec<AutomationRule> = raw
        .into_iter()
        .take(MAX_RULES)
        .filter_map(|rule| sanitize_rule(&rule))
        .collect();
    rules.sort_by(|a, b| b.priority.cmp(&a.priority));
    rules
}

fn profile_label(profile: u8) -> &'static str {
    match profile {
        1 => "Performance",
        3 => "Eco",
        _ => "Balanced",
    }
}

fn action_label(rule: &AutomationRule) -> String {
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
        _ => profile_label(rule.profile).to_string(),
    }
}

fn rule_summary(rule: &AutomationRule) -> String {
    let target = action_label(rule);
    let base = match rule.trigger.as_str() {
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
    };
    if rule.lock_minutes > 0 {
        format!("{} · locks {}m", base, rule.lock_minutes)
    } else {
        base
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

    fn base_rule(trigger: &str, value: &str) -> AutomationRule {
        AutomationRule {
            id: "rule-1".into(),
            trigger: trigger.into(),
            value: value.into(),
            profile: 2,
            action: default_action(),
            action_value: String::new(),
            priority: 0,
            lock_minutes: 0,
            name: String::new(),
            enabled: true,
        }
    }

    fn rule(trigger: &str, value: &str, profile: u8) -> AutomationRule {
        let mut raw = base_rule(trigger, value);
        raw.profile = profile;
        sanitize_rule(&raw).unwrap()
    }

    fn action_rule(trigger: &str, value: &str, action: &str, action_value: &str) -> AutomationRule {
        let mut raw = base_rule(trigger, value);
        raw.action = action.into();
        raw.action_value = action_value.into();
        sanitize_rule(&raw).unwrap()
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
        assert!(sanitize_rule(&{
            let mut bad = base_rule("temp", "10");
            bad.id = "bad".into();
            bad
        })
        .is_none());
        assert!(sanitize_rule(&{
            let mut bad = base_rule("game", "bad pkg");
            bad.id = "bad".into();
            bad
        })
        .is_none());
    }

    #[test]
    fn legacy_profile_rules_default_to_profile_action() {
        let raw: AutomationRule = serde_json::from_str(
            r#"{"id":"legacy","trigger":"time","value":"22:00","profile":3,"enabled":true}"#,
        )
        .unwrap();
        let clean = sanitize_rule(&raw).unwrap();
        assert_eq!(clean.action, "profile");
        assert_eq!(clean.action_value, "3");
        assert_eq!(clean.profile, 3);
        assert_eq!(rule_summary(&clean), "At 22:00 → Eco");
    }

    #[test]
    fn validates_actions_and_sorts_by_priority() {
        assert_eq!(
            action_rule("charging", "plugged", "bypass_on", "").action,
            "bypass_on"
        );
        assert_eq!(
            action_rule("screen_on", "on", "refresh_rate", "120").action_value,
            "120"
        );
        assert_eq!(
            action_rule("temp", "45", "refresh_rate", "auto").action_value,
            "auto"
        );
        assert_eq!(
            action_rule("game", "any", "tweak_on", "thermal_guard").action,
            "tweak_on"
        );
        assert_eq!(
            rule_summary(&action_rule("charging", "plugged", "bypass_on", "")),
            "Charger plugged in → Bypass charging on"
        );
        let mut low = base_rule("time", "22:00");
        low.id = "low".into();
        low.priority = 0;
        let mut high = base_rule("time", "22:00");
        high.id = "high".into();
        high.priority = 20;
        let sorted = sanitize_loaded_rules(vec![low, high]);
        assert_eq!(sorted[0].id, "high");
        assert_eq!(sorted[1].id, "low");
        let mut bad_key = base_rule("time", "22:00");
        bad_key.id = "bad".into();
        bad_key.action = "tweak_on".into();
        bad_key.action_value = "auto_mode".into();
        assert!(sanitize_rule(&bad_key).is_none());
        let mut bad_rate = base_rule("time", "22:00");
        bad_rate.id = "bad".into();
        bad_rate.action = "refresh_rate".into();
        bad_rate.action_value = "500".into();
        assert!(sanitize_rule(&bad_rate).is_none());
    }

    #[test]
    fn lock_suffix_is_included_in_summary() {
        let mut raw = base_rule("temp", "45");
        raw.lock_minutes = 10;
        let clean = sanitize_rule(&raw).unwrap();
        assert_eq!(clean.lock_minutes, 10);
        assert_eq!(
            rule_summary(&clean),
            "SoC at or above 45°C → Balanced · locks 10m"
        );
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
        o.temp = Some(30);
        let (fire4, active4, _) = eval_rule(&hot, &o, &edges(), active3, "");
        assert!(!fire4 && !active4);
    }

    #[test]
    fn screen_and_game_rules_need_edges() {
        let screen_on = rule("screen_on", "on", 1);
        let mut o = obs();
        o.screen_on = false;
        let (fire, _, _) = eval_rule(&screen_on, &o, &edges(), false, "");
        assert!(!fire);
        o.screen_on = true;
        let changed = EvalEdges {
            first_tick: false,
            screen_changed: true,
            game_started: Some("com.example.game"),
            game_stopped: None,
        };
        let (fire2, _, _) = eval_rule(&screen_on, &o, &changed, false, "");
        assert!(fire2);
        let game = rule("game", "any", 1);
        let (fire3, _, _) = eval_rule(&game, &o, &changed, false, "");
        assert!(fire3);
        let other = rule("game", "com.other.game", 1);
        let (fire4, _, _) = eval_rule(&other, &o, &changed, false, "");
        assert!(!fire4);
    }
}
