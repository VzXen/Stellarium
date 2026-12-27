// Copyright (C) 2026-2027 Zexshia
// Licensed under the Apache License, Version 2.0.
//! Read-only battery telemetry, charging session log/curve, battery health,
//! anomaly alerts and Battery Saver (Eco) statistics. All sysfs nodes are
//! probed at runtime and treated as optional; missing nodes report unavailable
//! instead of hardcoding values.

use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::core::{DaemonContext, ProfileMode};

const DIR: &str = "/data/adb/.config/AZenith";
const HISTORY: &str = "/data/adb/.config/AZenith/charge_history.json";
const CURVES: &str = "/data/adb/.config/AZenith/charge_curves";
const HEALTH: &str = "/data/adb/.config/AZenith/battery_health.json";
const ECO: &str = "/data/adb/.config/AZenith/eco_stats.json";

#[derive(Clone, Debug, Default)]
pub struct Sample {
    pub available: bool,
    pub percent: i32,
    pub voltage_mv: f64,
    pub current_ma: f64,
    pub watt: f64,
    pub temp_c: f64,
    pub charging: bool,
    pub charger_online: bool,
    pub status: String,
}

#[derive(Default)]
struct Active {
    start: i64,
    from_pct: i32,
    last_sample: i64,
    last_curve: i64,
    sum_w: f64,
    count: u32,
    max_w: f64,
    max_temp: f64,
    energy_wh: f64,
    csv: String,
}

#[derive(Default)]
struct Monitor {
    last_tick: Option<Instant>,
    last_health: Option<Instant>,
    active: Option<Active>,
    max_temp_ever: f64,
    eco_last: Option<i64>,
    eco_saved_today: f64,
}

static MON: Mutex<Option<Monitor>> = Mutex::new(None);
static ALERTS: Mutex<Option<BTreeMap<&'static str, i64>>> = Mutex::new(None);

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn read_trim(path: &str) -> Option<String> {
    fs::read_to_string(path).ok().map(|s| s.trim().to_string())
}

fn read_num(path: &str) -> Option<f64> {
    read_trim(path)?.parse::<f64>().ok()
}

/// Local calendar fields `(year, month, day, hour, minute)` using libc so the
/// schedule and daily stats follow the device timezone.
pub fn local_parts(epoch: i64) -> (i32, i32, i32, i32, i32) {
    unsafe {
        let t = epoch as libc::time_t;
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&t, &mut tm).is_null() {
            return (1970, 1, 1, 0, 0);
        }
        (
            tm.tm_year + 1900,
            tm.tm_mon + 1,
            tm.tm_mday,
            tm.tm_hour,
            tm.tm_min,
        )
    }
}

/// Unix timestamp of the next local occurrence of `HH:MM` (today if still in
/// the future, otherwise tomorrow).
pub fn next_time_epoch(hhmm: &str) -> i64 {
    let mut parts = hhmm.split(':');
    let hour: i32 = parts.next().and_then(|v| v.parse().ok()).unwrap_or(6);
    let minute: i32 = parts.next().and_then(|v| v.parse().ok()).unwrap_or(0);
    let now = now();
    let (y, m, d, _, _) = local_parts(now);
    unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        tm.tm_year = y - 1900;
        tm.tm_mon = m - 1;
        tm.tm_mday = d;
        tm.tm_hour = hour.clamp(0, 23);
        tm.tm_min = minute.clamp(0, 59);
        tm.tm_sec = 0;
        tm.tm_isdst = -1;
        let mut target = libc::mktime(&mut tm) as i64;
        if target <= now {
            target += 86400;
        }
        target
    }
}

fn today_key() -> String {
    let (y, m, d, _, _) = local_parts(now());
    format!("{y:04}-{m:02}-{d:02}")
}

/// Finds the battery power_supply directory without hardcoding a model path.
fn battery_dir() -> Option<String> {
    let base = "/sys/class/power_supply";
    if let Ok(entries) = fs::read_dir(base) {
        for entry in entries.flatten() {
            let path = entry.path();
            let ty = read_trim(&format!("{}/type", path.display())).unwrap_or_default();
            if ty.eq_ignore_ascii_case("battery") && path.join("capacity").exists() {
                return Some(path.display().to_string());
            }
        }
    }
    let fallback = format!("{base}/battery");
    if Path::new(&fallback).exists() {
        return Some(fallback);
    }
    None
}

fn charger_online() -> bool {
    for supply in ["ac", "usb", "wireless", "dc"] {
        let base = format!("/sys/class/power_supply/{supply}");
        if !Path::new(&base).exists() {
            continue;
        }
        let online = read_num(&format!("{base}/online"))
            .or_else(|| read_num(&format!("{base}/present")))
            .unwrap_or(0.0);
        if online > 0.5 {
            return true;
        }
    }
    // Some MediaTek kernels only expose the battery status.
    battery_dir()
        .and_then(|dir| read_trim(&format!("{dir}/status")))
        .map(|s| s.eq_ignore_ascii_case("Charging") || s.eq_ignore_ascii_case("Full"))
        .unwrap_or(false)
}

pub fn read_sample() -> Sample {
    let mut sample = Sample::default();
    let Some(dir) = battery_dir() else {
        return sample;
    };
    let percent = read_num(&format!("{dir}/capacity"));
    let status = read_trim(&format!("{dir}/status")).unwrap_or_default();
    let voltage_now = read_num(&format!("{dir}/voltage_now"));
    let current_now = read_num(&format!("{dir}/current_now"));
    let temp_raw = read_num(&format!("{dir}/temp"));
    let online = charger_online();
    sample.available = percent.is_some() || voltage_now.is_some() || temp_raw.is_some();
    sample.percent = percent.map(|v| v.round() as i32).unwrap_or(-1);
    sample.voltage_mv = voltage_now
        .map(|v| if v > 100_000.0 { v / 1000.0 } else { v })
        .unwrap_or(0.0);
    let current_ua = current_now.unwrap_or(0.0).abs();
    let current_ma = if current_ua > 1_000_000.0 {
        current_ua / 1000.0
    } else if current_ua > 30_000.0 {
        // already microamps below the 1 A threshold
        current_ua / 1000.0
    } else {
        current_ua
    };
    sample.current_ma = current_ma;
    sample.watt = if sample.voltage_mv > 100.0 && current_ma > 0.0 {
        (sample.voltage_mv / 1000.0) * (current_ma / 1000.0)
    } else {
        0.0
    };
    sample.temp_c = temp_raw
        .map(|t| if t > 120.0 { t / 10.0 } else { t })
        .unwrap_or(-1.0);
    sample.charger_online = online;
    sample.charging = status.eq_ignore_ascii_case("Charging")
        || (online && !status.eq_ignore_ascii_case("Full") && sample.current_ma > 30.0);
    sample.status = if status.is_empty() {
        if online { "Charging".into() } else { "Discharging".into() }
    } else {
        status
    };
    sample
}

fn write_atomic(path: &str, body: &str) {
    let tmp = format!("{path}.tmp");
    if fs::write(&tmp, body).is_ok() {
        let _ = fs::rename(&tmp, path);
    } else {
        let _ = fs::remove_file(&tmp);
    }
}

fn append_history(entry: &serde_json::Value) {
    let mut list: Vec<serde_json::Value> = fs::read_to_string(HISTORY)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();
    list.insert(0, entry.clone());
    list.truncate(50);
    write_atomic(HISTORY, &serde_json::Value::Array(list).to_string());
}

fn finalize_active(active: Active, to_pct: i32) {
    let duration = (active.last_sample - active.start).max(0);
    let avg_w = if active.count > 0 {
        active.sum_w / active.count as f64
    } else {
        0.0
    };
    let entry = serde_json::json!({
        "start": active.start,
        "end": active.last_sample,
        "duration_s": duration,
        "from_pct": active.from_pct,
        "to_pct": to_pct,
        "avg_w": (avg_w * 100.0).round() / 100.0,
        "max_w": (active.max_w * 100.0).round() / 100.0,
        "max_temp_c": (active.max_temp * 10.0).round() / 10.0,
        "energy_wh": (active.energy_wh * 1000.0).round() / 1000.0,
        "samples": active.count,
        "curve": if active.csv.is_empty() { String::new() } else {
            Path::new(&active.csv).file_name().and_then(|n| n.to_str()).unwrap_or("").to_string()
        }
    });
    append_history(&entry);
    crate::log_info!(
        "battery",
        "charging session saved duration={}s from={} to={} avg_w={:.2} max_temp={:.1}",
        duration,
        active.from_pct,
        to_pct,
        avg_w,
        active.max_temp
    );
    prune_curves();
}

fn prune_curves() {
    let Ok(entries) = fs::read_dir(CURVES) else { return };
    let mut files: Vec<(std::time::SystemTime, std::path::PathBuf)> = entries
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            if path.extension().and_then(|x| x.to_str()) == Some("csv") {
                let modified = e.metadata().ok()?.modified().ok()?;
                Some((modified, path))
            } else {
                None
            }
        })
        .collect();
    files.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, path) in files.into_iter().skip(30) {
        let _ = fs::remove_file(path);
    }
}

fn update_health(sample: &Sample, force: bool) {
    let mut doc: serde_json::Value = fs::read_to_string(HEALTH)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_else(|| serde_json::json!({}));
    let obj = doc.as_object_mut().unwrap();
    let prev_max = obj
        .get("max_temp_c")
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0);
    let max_temp = if sample.temp_c > prev_max {
        sample.temp_c
    } else {
        prev_max
    };
    obj.insert("max_temp_c".into(), serde_json::json!(max_temp));
    if let Some(dir) = battery_dir() {
        let cycles = read_num(&format!("{dir}/cycle_count"));
        let full = read_num(&format!("{dir}/charge_full"));
        let design = read_num(&format!("{dir}/charge_full_design"));
        let health = read_trim(&format!("{dir}/health"));
        if let Some(v) = cycles {
            obj.insert("cycle_count".into(), serde_json::json!(v.round() as i64));
        }
        if let Some(v) = full {
            obj.insert("charge_full".into(), serde_json::json!(v));
        }
        if let Some(v) = design {
            obj.insert("charge_full_design".into(), serde_json::json!(v));
        }
        if let Some(v) = health {
            obj.insert("battery_health".into(), serde_json::json!(v));
        }
        let soh = match (full, design) {
            (Some(f), Some(d)) if f > 0.0 && d > 0.0 && f / d <= 2.0 && f / d >= 0.2 => {
                Some((f / d * 100.0 * 10.0).round() / 10.0)
            }
            _ => None,
        };
        if let Some(soh) = soh {
            obj.insert("soh_pct".into(), serde_json::json!(soh));
            let today = today_key();
            let mut trend = obj
                .get("trend")
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default();
            if let Some(last) = trend.last_mut() {
                if last.get("date").and_then(|v| v.as_str()) == Some(today.as_str()) {
                    last["soh_pct"] = serde_json::json!(soh);
                    if let Some(v) = cycles {
                        last["cycle_count"] = serde_json::json!(v.round() as i64);
                    }
                } else {
                    trend.push(serde_json::json!({"date": today, "soh_pct": soh, "cycle_count": cycles.map(|v| v.round() as i64).unwrap_or(-1)}));
                }
            } else {
                trend.push(serde_json::json!({"date": today, "soh_pct": soh, "cycle_count": cycles.map(|v| v.round() as i64).unwrap_or(-1)}));
            }
            if trend.len() > 30 {
                let drain = trend.len() - 30;
                trend.drain(0..drain);
            }
            obj.insert("trend".into(), serde_json::Value::Array(trend));
        }
    }
    obj.insert("updated".into(), serde_json::json!(now()));
    if force || obj.contains_key("soh_pct") {
        write_atomic(HEALTH, &doc.to_string());
    }
}

fn update_eco(elapsed_s: i64, is_eco: bool) {
    let mut doc: serde_json::Value = fs::read_to_string(ECO)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_else(|| serde_json::json!({"days": {}, "saved_mah": 0.0}));
    let obj = doc.as_object_mut().unwrap();
    let today = today_key();
    let days = obj
        .entry("days".to_string())
        .or_insert_with(|| serde_json::json!({}));
    let has_today = days
        .as_object()
        .map(|map| map.contains_key(&today))
        .unwrap_or(false);
    if is_eco {
        if let Some(map) = days.as_object_mut() {
            let prev = map.get(&today).and_then(|v| v.as_f64()).unwrap_or(0.0);
            map.insert(today.clone(), serde_json::json!(prev + elapsed_s.max(0) as f64));
            if map.len() > 60 {
                let mut keys: Vec<String> = map.keys().cloned().collect();
                keys.sort();
                for key in keys.into_iter().take(map.len() - 60) {
                    map.remove(&key);
                }
            }
        }
        // Battery Saver estimate: Eco draws roughly 250 mA less than Balanced.
        let saved = obj.get("saved_mah").and_then(|v| v.as_f64()).unwrap_or(0.0);
        let add = (elapsed_s.max(0) as f64) / 3600.0 * 250.0;
        obj.insert("saved_mah".into(), serde_json::json!(saved + add));
        write_atomic(ECO, &doc.to_string());
    } else if !has_today {
        if let Some(map) = days.as_object_mut() {
            map.insert(today.clone(), serde_json::json!(0.0));
        }
        write_atomic(ECO, &doc.to_string());
    }
}

fn alert_locked(key: &'static str, cooldown_s: i64) -> bool {
    let Ok(mut guard) = ALERTS.lock() else { return false };
    let map = guard.get_or_insert_with(BTreeMap::new);
    let now = now();
    if let Some(last) = map.get(key) {
        if now - *last < cooldown_s {
            return false;
        }
    }
    map.insert(key, now);
    true
}

fn check_alerts(ctx: &DaemonContext, sample: &Sample) {
    if !ctx.config.battery_alerts || !sample.available {
        return;
    }
    let threshold = ctx.config.battery_alert_temp.clamp(35, 60) as f64;
    if sample.charging && sample.temp_c >= 0.0 && sample.temp_c >= threshold {
        if alert_locked("high_temp", 900) {
            let msg = format!(
                "Battery temperature {:.1} C while charging (limit {} C).",
                sample.temp_c, threshold as i32
            );
            crate::log_warn!("battery", "alert high_temp={:.1} limit={}", sample.temp_c, threshold);
            crate::util::notify("Battery temperature high", &msg, false, 0, None);
        }
    }
    if sample.charging && sample.charger_online && sample.percent < 95 && sample.current_ma > 0.0 && sample.current_ma < 450.0 {
        if alert_locked("slow_charger", 900) {
            let msg = format!(
                "Charging current is only {:.0} mA at {}%.",
                sample.current_ma, sample.percent
            );
            crate::log_warn!("battery", "alert slow_charger current_ma={:.0} pct={}", sample.current_ma, sample.percent);
            crate::util::notify("Slow charging detected", &msg, false, 0, None);
        }
    }
    let bypass_path_ready = !ctx.config.bypass_path.is_empty()
        && !ctx.config.bypass_path.eq_ignore_ascii_case("NEED_SETUP")
        && !ctx.config.bypass_path.eq_ignore_ascii_case("UNSUPPORTED");
    if ctx.config.bypass_chg
        && bypass_path_ready
        && sample.charger_online
        && (!ctx.config.bypass_chg_threshold_enabled || sample.percent >= ctx.config.bypass_chg_threshold)
        && !ctx.bypass.bypass_applied
    {
        if alert_locked("bypass_not_active", 900) {
            let msg = "Charging bypass condition is met but bypass is not active.";
            crate::log_warn!("battery", "alert bypass_not_active pct={}", sample.percent);
            crate::util::notify("Bypass not active", msg, false, 0, None);
        }
    }
}

fn tick_inner(ctx: &DaemonContext, sample: &Sample) {
    let now = now();
    let mut guard = match MON.lock() {
        Ok(g) => g,
        Err(_) => return,
    };
    let mon = guard.get_or_insert_with(Monitor::default);

    // Battery health every 60 seconds and whenever the max temperature rises.
    let health_due = mon
        .last_health
        .map(|at| at.elapsed() >= Duration::from_secs(60))
        .unwrap_or(true);
    if health_due {
        mon.last_health = Some(Instant::now());
        let prev_max = mon.max_temp_ever;
        mon.max_temp_ever = mon.max_temp_ever.max(sample.temp_c);
        let _ = prev_max;
        update_health(sample, true);
    }

    // Eco / Battery Saver active time estimate.
    if sample.available || ctx.profile.cur_mode == ProfileMode::EcoMode {
        let prev = mon.eco_last.unwrap_or(now);
        let elapsed = (now - prev).clamp(0, 30);
        mon.eco_last = Some(now);
        if ctx.profile.cur_mode == ProfileMode::EcoMode {
            update_eco(elapsed, true);
        } else if elapsed > 0 {
            // Still refresh the day key lazily so the map keeps today's entry.
            update_eco(0, false);
        }
    }

    if !sample.available {
        check_alerts(ctx, sample);
        return;
    }

    if sample.charging {
        if mon.active.is_none() {
            let start = now;
            let _ = fs::create_dir_all(CURVES);
            let csv = format!("{CURVES}/charge-{start}.csv");
            let _ = fs::write(&csv, "t,percent,voltage_mv,current_ma,watt,temp_c\n");
            mon.active = Some(Active {
                start,
                from_pct: sample.percent,
                last_sample: start,
                last_curve: 0,
                csv,
                ..Default::default()
            });
            crate::log_info!("battery", "charging session started pct={} status={}", sample.percent, sample.status);
        }
        if let Some(active) = mon.active.as_mut() {
            let dt = (now - active.last_sample).clamp(0, 60) as f64;
            active.sum_w += sample.watt;
            active.count += 1;
            active.max_w = active.max_w.max(sample.watt);
            if sample.temp_c > 0.0 {
                active.max_temp = active.max_temp.max(sample.temp_c);
            }
            active.energy_wh += sample.watt * dt / 3600.0;
            active.last_sample = now;
            if now - active.last_curve >= 5 {
                active.last_curve = now;
                if let Ok(mut file) = OpenOptions::new().append(true).open(&active.csv) {
                    let _ = writeln!(
                        file,
                        "{},{},{:.0},{:.0},{:.2},{:.1}",
                        now,
                        sample.percent,
                        sample.voltage_mv,
                        sample.current_ma,
                        sample.watt,
                        sample.temp_c
                    );
                }
            }
        }
    } else if let Some(active) = mon.active.take() {
        finalize_active(active, sample.percent);
    }

    check_alerts(ctx, sample);
}

/// Called every daemon loop iteration; work is throttled to once every 2 s.
pub fn tick(ctx: &DaemonContext) {
    let due = {
        let Ok(mut guard) = MON.lock() else { return };
        let mon = guard.get_or_insert_with(Monitor::default);
        let due = mon
            .last_tick
            .map(|at| at.elapsed() >= Duration::from_secs(2))
            .unwrap_or(true);
        if due {
            mon.last_tick = Some(Instant::now());
        }
        due
    };
    if !due {
        return;
    }
    let sample = read_sample();
    tick_inner(ctx, &sample);
}

/// Finalize an in-progress charging session when the daemon exits.
pub fn shutdown() {
    let Ok(mut guard) = MON.lock() else { return };
    if let Some(mon) = guard.as_mut() {
        if let Some(active) = mon.active.take() {
            let pct = read_sample().percent;
            finalize_active(active, pct);
        }
    }
}
