//! End-of-game session summary sent by the AZenith daemon.
//!
//! `session_history.json` is the only source. Missing telemetry stays missing
//! (negative frame rates, null battery or low-frame values); the sheet never
//! substitutes placeholder numbers.

use std::collections::HashMap;

use gloo_timers::callback::Timeout;
use serde_json::Value;

use crate::dom;
use crate::state::{App, SessionRecord};

const MAX_SESSIONS: usize = 50;

fn text_field(obj: &serde_json::Map<String, Value>, key: &str, max: usize) -> String {
    obj.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("")
        .chars()
        .filter(|ch| !ch.is_control())
        .take(max)
        .collect()
}

fn uint_field(obj: &serde_json::Map<String, Value>, key: &str) -> u64 {
    match obj.get(key) {
        Some(Value::Number(number)) => number
            .as_u64()
            .or_else(|| number.as_f64().filter(|v| v.is_finite() && *v > 0.0).map(|v| v as u64))
            .unwrap_or(0),
        _ => 0,
    }
}

fn int_field(obj: &serde_json::Map<String, Value>, key: &str) -> i64 {
    match obj.get(key) {
        Some(Value::Number(number)) => number
            .as_i64()
            .or_else(|| number.as_f64().filter(|v| v.is_finite()).map(|v| v as i64))
            .unwrap_or(0),
        _ => 0,
    }
}

fn optional_uint(obj: &serde_json::Map<String, Value>, key: &str) -> Option<u64> {
    obj.get(key).and_then(|value| {
        if value.is_null() {
            None
        } else {
            value
                .as_u64()
                .or_else(|| value.as_f64().filter(|v| v.is_finite() && *v >= 0.0).map(|v| v as u64))
        }
    })
}

fn optional_int(obj: &serde_json::Map<String, Value>, key: &str) -> Option<i64> {
    obj.get(key).and_then(|value| {
        if value.is_null() {
            None
        } else {
            value
                .as_i64()
                .or_else(|| value.as_f64().filter(|v| v.is_finite()).map(|v| v as i64))
        }
    })
}

fn optional_fps(obj: &serde_json::Map<String, Value>, key: &str) -> Option<f64> {
    obj.get(key).and_then(|value| {
        if value.is_null() {
            return None;
        }
        let number = value.as_f64()?;
        (number.is_finite() && (0.0..=1000.0).contains(&number)).then_some(number)
    })
}

/// Parses the daemon's `sessions` array into sanitized records. Entries
/// without a package or a positive duration are dropped, as are malformed
/// values (never coerced into fake readings).
pub fn parse_sessions(value: &Value) -> Vec<SessionRecord> {
    let Some(items) = value.as_array() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in items.iter().take(MAX_SESSIONS) {
        let Some(obj) = item.as_object() else {
            continue;
        };
        let pkg = text_field(obj, "pkg", 160);
        if pkg.is_empty() {
            continue;
        }
        let started = uint_field(obj, "started");
        let ended = uint_field(obj, "ended");
        let mut duration = uint_field(obj, "duration");
        if duration == 0 && ended > started {
            duration = ended - started;
        }
        if duration == 0 {
            continue;
        }
        let label = {
            let raw = text_field(obj, "label", 64);
            if raw.is_empty() {
                pkg.clone()
            } else {
                raw
            }
        };
        let profile = text_field(obj, "profile", 32);
        let fps_avg = int_field(obj, "fps_avg");
        let fps_min = int_field(obj, "fps_min");
        let cpu_max = int_field(obj, "cpu_max");
        let bat_ok = |value: Option<i64>| value.filter(|v| (0..=100).contains(v));
        out.push(SessionRecord {
            pkg,
            label,
            started,
            ended,
            duration,
            profile,
            fps_avg: if fps_avg >= 0 { fps_avg.min(1000) } else { -1 },
            fps_min: if fps_min >= 0 { fps_min.min(1000) } else { -1 },
            low1: optional_fps(obj, "low1"),
            low01: optional_fps(obj, "low01"),
            jank: optional_uint(obj, "jank"),
            cpu_max: if cpu_max >= 0 {
                cpu_max.min(2000)
            } else {
                -1
            },
            bat_start: bat_ok(optional_int(obj, "bat_start")),
            bat_end: bat_ok(optional_int(obj, "bat_end")),
            bat_delta: optional_int(obj, "bat_delta").filter(|v| (-100..=100).contains(v)),
            boost_secs: uint_field(obj, "boost_secs"),
            ping_avg: optional_uint(obj, "ping_avg").and_then(|v| u32::try_from(v).ok()).filter(|v| *v <= 5000),
            ping_min: optional_uint(obj, "ping_min").and_then(|v| u32::try_from(v).ok()).filter(|v| *v <= 5000),
            ping_max: optional_uint(obj, "ping_max").and_then(|v| u32::try_from(v).ok()).filter(|v| *v <= 5000),
        });
    }
    out
}

/// Stable identity for a completed session so the summary is offered once.
pub fn session_key(record: &SessionRecord) -> String {
    format!(
        "{}|{}|{}|{}",
        record.pkg, record.started, record.ended, record.duration
    )
}

pub fn format_duration(seconds: u64) -> String {
    let hours = seconds / 3600;
    let minutes = (seconds % 3600) / 60;
    let secs = seconds % 60;
    if hours > 0 {
        if minutes > 0 {
            format!("{hours}h {minutes}m")
        } else {
            format!("{hours}h")
        }
    } else if minutes > 0 {
        if secs > 0 {
            format!("{minutes}m {secs}s")
        } else {
            format!("{minutes}m")
        }
    } else {
        format!("{secs}s")
    }
}

/// Peak SoC temperature from tenths of a degree Celsius; negative means the
/// daemon did not report a reading.
pub fn format_temp(tenths: i64) -> Option<String> {
    if tenths < 0 {
        None
    } else {
        Some(format!("{:.1} °C", tenths as f64 / 10.0))
    }
}

/// Battery percentage points consumed during a session (positive = drained).
/// Prefers the concrete start/end readings and only falls back to the
/// daemon's delta when one of them is missing.
pub fn session_battery_drop(record: &SessionRecord) -> Option<i64> {
    if let (Some(start), Some(end)) = (record.bat_start, record.bat_end) {
        return Some(start - end);
    }
    record.bat_delta.map(|delta| -delta)
}

/// True only when the daemon reported frame rate, peak temperature and
/// battery drain for the session. Missing readings are never treated as zero.
pub fn session_telemetry_complete(record: &SessionRecord) -> bool {
    record.fps_avg >= 0
        && record.fps_min >= 0
        && record.cpu_max >= 0
        && session_battery_drop(record).is_some()
}

pub fn format_fps_avg(value: f64) -> String {
    if !value.is_finite() {
        return "—".into();
    }
    let rounded = value.round();
    if (value - rounded).abs() < 0.05 {
        format!("{rounded:.0} fps")
    } else {
        format!("{value:.1} fps")
    }
}

/// Per-game rollup of the reported sessions. Only sessions present in the
/// daemon history contribute; averages skip sessions without readings and
/// stay absent when nothing was reported.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SessionTrend {
    pub pkg: String,
    pub label: String,
    pub sessions: usize,
    pub incomplete_sessions: usize,
    pub total_duration: u64,
    pub avg_fps: Option<f64>,
    pub worst_fps_min: Option<i64>,
    /// Peak SoC temperature in tenths of a degree Celsius.
    pub peak_temp: Option<i64>,
    /// Total battery drop in percentage points (positive = drained).
    pub battery_drop: Option<i64>,
    pub latest_started: u64,
}

/// Groups sessions by package and sorts the trends by most recent session.
/// The label comes from the newest reported session for that game.
pub fn aggregate_sessions(records: &[SessionRecord]) -> Vec<SessionTrend> {
    let mut groups: HashMap<&str, Vec<&SessionRecord>> = HashMap::new();
    for record in records {
        groups.entry(record.pkg.as_str()).or_default().push(record);
    }
    let mut trends: Vec<SessionTrend> = groups
        .into_iter()
        .map(|(pkg, list)| {
            let mut trend = SessionTrend {
                pkg: pkg.to_string(),
                label: pkg.to_string(),
                ..Default::default()
            };
            let mut fps_sum = 0.0;
            let mut fps_count = 0usize;
            let mut worst_min: Option<i64> = None;
            let mut peak_temp: Option<i64> = None;
            let mut drop_sum = 0i64;
            let mut drop_any = false;
            let mut latest: Option<&SessionRecord> = None;
            for record in list {
                trend.sessions += 1;
                trend.total_duration = trend.total_duration.saturating_add(record.duration);
                if record.fps_avg >= 0 {
                    fps_sum += record.fps_avg as f64;
                    fps_count += 1;
                }
                if record.fps_min >= 0 {
                    worst_min = Some(worst_min.map_or(record.fps_min, |cur| cur.min(record.fps_min)));
                }
                if record.cpu_max >= 0 {
                    peak_temp = Some(peak_temp.map_or(record.cpu_max, |cur| cur.max(record.cpu_max)));
                }
                if let Some(drop) = session_battery_drop(record) {
                    drop_sum = drop_sum.saturating_add(drop);
                    drop_any = true;
                }
                if !session_telemetry_complete(record) {
                    trend.incomplete_sessions += 1;
                }
                if latest.is_none_or(|cur| record.started >= cur.started) {
                    latest = Some(record);
                }
            }
            if fps_count > 0 {
                trend.avg_fps = Some(fps_sum / fps_count as f64);
            }
            trend.worst_fps_min = worst_min;
            trend.peak_temp = peak_temp;
            trend.battery_drop = drop_any.then_some(drop_sum);
            if let Some(record) = latest {
                let label = record.label.trim();
                trend.label = if label.is_empty() {
                    record.pkg.clone()
                } else {
                    label.to_string()
                };
                trend.latest_started = record.started;
            }
            trend
        })
        .collect();
    trends.sort_by(|a, b| {
        b.latest_started
            .cmp(&a.latest_started)
            .then_with(|| a.label.to_lowercase().cmp(&b.label.to_lowercase()))
    });
    trends
}

/// Local-time label used only while rendering the history screen. Kept out of
/// the pure aggregation helpers so unit tests never touch the JS clock.
pub(crate) fn format_session_date(started: u64) -> String {
    if started == 0 {
        return "Unknown date".into();
    }
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let date = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(started as f64 * 1000.0));
    let month = MONTHS
        .get(date.get_month() as usize)
        .copied()
        .unwrap_or("Jan");
    format!(
        "{month} {} · {:02}:{:02}",
        date.get_date(),
        date.get_hours(),
        date.get_minutes()
    )
}

pub(crate) fn format_battery_change(drop: i64) -> String {
    if drop > 0 {
        format!("{drop}% drained")
    } else if drop < 0 {
        format!("{}% gained", -drop)
    } else {
        "0%".into()
    }
}

fn history_metric(label: &str, value: &str) -> String {
    format!(
        r##"<div class="history-metric"><small>{}</small><strong>{}</strong></div>"##,
        dom::html_escape(label),
        dom::html_escape(value)
    )
}

fn stat(icon: &str, label: &str, value: &str) -> String {
    format!(
        r##"<div class="session-stat">
  <span class="session-stat-icon"><svg class="i"><use href="#i-{icon}"/></svg></span>
  <span class="session-stat-copy"><small>{}</small><strong>{}</strong></span>
</div>"##,
        dom::html_escape(label),
        dom::html_escape(value)
    )
}

impl App {
    /// True unless the user turned the game session summary off. The daemon
    /// default is on, so an absent key counts as enabled.
    pub fn session_summary_enabled(&self) -> bool {
        self.parity
            .toggles
            .get("gameSessionSummary")
            .copied()
            .unwrap_or(true)
    }

    /// Applies the `sessions` array from a live root snapshot. The first live
    /// snapshot only seeds the seen set, so history from before this launch
    /// never opens the sheet; later unseen records pop it once.
    pub fn observe_sessions(&mut self, raw: Option<&Value>) {
        // Telemetry from older bridges may omit the key entirely; keep the
        // last history instead of clearing it to an empty list.
        let Some(raw) = raw else {
            return;
        };
        let records = parse_sessions(raw);
        self.host.sessions = records.clone();
        if !self.host.root {
            return;
        }
        if !self.session_baseline {
            for record in &records {
                self.session_seen.insert(session_key(record));
            }
            self.session_baseline = true;
            return;
        }
        let mut newest: Option<SessionRecord> = None;
        for record in &records {
            let key = session_key(record);
            if self.session_seen.insert(key) && newest.is_none() && record.duration > 0 {
                newest = Some(record.clone());
            }
        }
        let Some(record) = newest else {
            return;
        };
        if !self.session_summary_enabled() {
            return;
        }
        self.session_current = Some(record);
        self.open_session_summary();
    }

    /// Renders the per-game trends and recent list from the daemon records in
    /// `host.sessions`. Only reported sessions are shown; an empty history
    /// explains why instead of inventing sample rows.
    pub fn render_session_history(&self) {
        let records = &self.host.sessions;
        let trends = aggregate_sessions(records);
        let total = records.len();
        let games = trends.len();
        let sessions_word = if total == 1 { "session" } else { "sessions" };
        let games_word = if games == 1 { "game" } else { "games" };
        let summary_value = if total == 0 {
            if !crate::host::present() {
                "Needs Android app".to_string()
            } else if !self.host.root {
                "Root required".to_string()
            } else {
                "No sessions".to_string()
            }
        } else {
            format!("{total} {sessions_word} · {games} {games_word}")
        };
        dom::set_text("#historySummaryValue", &summary_value);
        dom::set_text(
            "#historyCount",
            &if total == 0 {
                "0 sessions".to_string()
            } else {
                format!("{total} {sessions_word} · {games} {games_word}")
            },
        );
        // The Settings summary updates on every poll, but the heavier list
        // markup only needs to be rebuilt while the history screen is open.
        if self.active_screen != "history" {
            return;
        }

        if records.is_empty() {
            let (title, body, icon) = if !crate::host::present() {
                (
                    "Android app required",
                    "Session history is read from the AZenith daemon's session_history.json. Open Stellarium on your phone to see it.",
                    "smartphone",
                )
            } else if !self.host.root {
                (
                    "Root access required",
                    "Grant root access so Stellarium can read the daemon's session history.",
                    "lock",
                )
            } else {
                (
                    "No completed sessions yet",
                    "Finish a game with the AZenith daemon running and its summary will appear here.",
                    "clock",
                )
            };
            let empty = format!(
                r##"<div class="empty-state history-empty"><svg class="i"><use href="#i-{icon}"/></svg><strong>{}</strong><p>{}</p></div>"##,
                dom::html_escape(title),
                dom::html_escape(body)
            );
            dom::set_html("#historySummary", &empty);
            dom::set_html("#historyTrends", "");
            dom::set_html("#historyList", "");
            dom::set_text("#historyTrendCount", "");
            dom::set_text("#historyRecentCount", "");
            crate::benchmark::render_history_bench(self);
            return;
        }

        let total_duration: u64 = records
            .iter()
            .fold(0u64, |acc, record| acc.saturating_add(record.duration));
        let incomplete_total = records
            .iter()
            .filter(|record| !session_telemetry_complete(record))
            .count();
        let overview = format!(
            r##"<div class="history-overview">
  <div class="history-tile"><small>Sessions</small><strong>{total}</strong></div>
  <div class="history-tile"><small>Games tracked</small><strong>{games}</strong></div>
  <div class="history-tile"><small>Total play time</small><strong>{}</strong></div>
  <div class="history-tile{}"><small>Incomplete telemetry</small><strong>{incomplete_total}</strong></div>
</div>"##,
            dom::html_escape(&format_duration(total_duration)),
            if incomplete_total > 0 { " is-warn" } else { "" },
        );
        dom::set_html("#historySummary", &overview);

        let mut trend_html = String::new();
        for trend in &trends {
            let avg = trend
                .avg_fps
                .map(format_fps_avg)
                .unwrap_or_else(|| "Not reported".into());
            let min = trend
                .worst_fps_min
                .map(|value| format!("{value} fps"))
                .unwrap_or_else(|| "Not reported".into());
            let temp = trend
                .peak_temp
                .and_then(format_temp)
                .unwrap_or_else(|| "Not reported".into());
            let battery = trend
                .battery_drop
                .map(format_battery_change)
                .unwrap_or_else(|| "Not reported".into());
            let sessions_word = if trend.sessions == 1 { "session" } else { "sessions" };
            let incomplete_chip = if trend.incomplete_sessions > 0 {
                format!(
                    r##"<span class="chip chip-dim history-chip-warn">{} of {} incomplete telemetry</span>"##,
                    trend.incomplete_sessions, trend.sessions
                )
            } else {
                String::new()
            };
            trend_html.push_str(&format!(
                r##"<article class="history-trend-card">
  <div class="history-trend-head">
    <span class="row-icon"><svg class="i"><use href="#i-gamepad"/></svg></span>
    <span class="history-trend-copy">
      <strong>{}</strong>
      <span class="pkg">{}</span>
    </span>
  </div>
  <div class="history-metrics">
    {}
    {}
    {}
    {}
  </div>
  <div class="history-trend-foot">
    <span>{} {} · {}</span>
    <span>Latest {}</span>
  </div>
  <div class="history-trend-chips">{incomplete_chip}</div>
</article>"##,
                dom::html_escape(&trend.label),
                dom::html_escape(&trend.pkg),
                history_metric("Avg FPS", &avg),
                history_metric("Lowest min FPS", &min),
                history_metric("Peak temp", &temp),
                history_metric("Battery", &battery),
                trend.sessions,
                sessions_word,
                dom::html_escape(&format_duration(trend.total_duration)),
                dom::html_escape(&format_session_date(trend.latest_started)),
            ));
        }
        dom::set_html("#historyTrends", &trend_html);
        dom::set_text("#historyTrendCount", &format!("{games} {games_word}"));

        let mut recent: Vec<&SessionRecord> = records.iter().collect();
        recent.sort_by(|a, b| b.started.cmp(&a.started));
        let shown = recent.len().min(5);
        let mut rows = String::new();
        for record in recent.iter().take(5) {
            let label = if record.label.trim().is_empty() {
                record.pkg.as_str()
            } else {
                record.label.trim()
            };
            let mut parts: Vec<String> = Vec::new();
            match (record.fps_avg >= 0, record.fps_min >= 0) {
                (true, true) => parts.push(format!("{} avg · {} min FPS", record.fps_avg, record.fps_min)),
                (true, false) => parts.push(format!("{} avg FPS", record.fps_avg)),
                (false, true) => parts.push(format!("{} min FPS", record.fps_min)),
                (false, false) => {}
            }
            if let Some(temp) = format_temp(record.cpu_max) {
                parts.push(temp);
            }
            if let Some(drop) = session_battery_drop(record) {
                parts.push(format_battery_change(drop));
            }
            if let Some(ping) = record.ping_avg {
                parts.push(format!("{ping} ms ping"));
            }
            let metrics = if parts.is_empty() {
                "Telemetry not reported".to_string()
            } else {
                parts.join(" · ")
            };
            let profile = record.profile.trim();
            let sub = if profile.is_empty() {
                format!(
                    "{} · {}",
                    format_session_date(record.started),
                    format_duration(record.duration)
                )
            } else {
                format!(
                    "{} · {} · {}",
                    format_session_date(record.started),
                    format_duration(record.duration),
                    profile
                )
            };
            let incomplete_chip = if session_telemetry_complete(record) {
                String::new()
            } else {
                r##"<span class="chip chip-dim">Incomplete telemetry</span>"##.to_string()
            };
            let pick_chips = crate::benchmark::session_pick_controls(self, record);
            rows.push_str(&format!(
                r##"<div class="history-row">
  <span class="history-row-icon"><svg class="i"><use href="#i-gamepad"/></svg></span>
  <span class="history-row-main">
    <span class="history-row-title">{}</span>
    <span class="history-row-sub">{}</span>
    <span class="history-row-metrics">{}</span>
    <span class="history-row-chips">{incomplete_chip}{pick_chips}</span>
  </span>
</div>"##,
                dom::html_escape(label),
                dom::html_escape(&sub),
                dom::html_escape(&metrics),
            ));
        }
        let earlier = recent.len().saturating_sub(shown);
        if earlier > 0 {
            let word = if earlier == 1 { "session" } else { "sessions" };
            rows.push_str(&format!(
                r##"<p class="history-more">+ {earlier} earlier {word}</p>"##
            ));
        }
        dom::set_html("#historyList", &rows);
        dom::set_text(
            "#historyRecentCount",
            &if earlier > 0 {
                format!("Last {shown} of {}", recent.len())
            } else {
                format!("{} {sessions_word}", recent.len())
            },
        );
        crate::benchmark::render_history_bench(self);
    }

    pub fn render_session_summary(&self) {
        let Some(record) = &self.session_current else {
            dom::set_html("#sessionBody", "");
            return;
        };
        let label = if record.label.trim().is_empty() {
            record.pkg.as_str()
        } else {
            record.label.trim()
        };
        dom::set_text("#sessionSubtitle", &format!("{label} · {}", record.pkg));

        let mut stats = String::new();
        stats.push_str(&stat("clock", "Duration", &format_duration(record.duration)));
        if !record.profile.trim().is_empty() {
            stats.push_str(&stat("sliders", "Profile", record.profile.trim()));
        }
        let mut telemetry_reported = false;
        let avg = (record.fps_avg >= 0).then_some(record.fps_avg);
        let min = (record.fps_min >= 0).then_some(record.fps_min);
        if avg.is_some() || min.is_some() {
            telemetry_reported = true;
            let value = match (avg, min) {
                (Some(a), Some(m)) => format!("{a} avg · {m} min"),
                (Some(a), None) => format!("{a} avg"),
                (None, Some(m)) => format!("{m} min"),
                (None, None) => String::new(),
            };
            stats.push_str(&stat("gauge", "FPS", &value));
        }
        if let Some(low1) = record.low1 {
            telemetry_reported = true;
            stats.push_str(&stat("gauge", "1% low", &format!("{low1:.1} fps")));
        }
        if let Some(low01) = record.low01 {
            telemetry_reported = true;
            stats.push_str(&stat("gauge", "0.1% low", &format!("{low01:.1} fps")));
        }
        if let Some(jank) = record.jank {
            telemetry_reported = true;
            stats.push_str(&stat("wind", "Jank frames", &jank.to_string()));
        }
        if let Some(temp) = format_temp(record.cpu_max) {
            telemetry_reported = true;
            stats.push_str(&stat("thermometer", "Peak temp", &temp));
        }
        match (record.bat_start, record.bat_end) {
            (Some(start), Some(end)) => {
                telemetry_reported = true;
                let delta = record.bat_delta.filter(|value| *value != 0);
                let value = match delta {
                    Some(delta) => format!("{start}% → {end}% ({delta:+}%)"),
                    None => format!("{start}% → {end}%"),
                };
                stats.push_str(&stat("battery", "Battery", &value));
            }
            (None, Some(end)) => {
                telemetry_reported = true;
                stats.push_str(&stat("battery", "Battery", &format!("{end}% left")));
            }
            (Some(start), None) => {
                telemetry_reported = true;
                stats.push_str(&stat("battery", "Battery", &format!("{start}% at start")));
            }
            (None, None) => {}
        }
        if record.boost_secs > 0 {
            telemetry_reported = true;
            stats.push_str(&stat(
                "zap",
                "Launch boost",
                &format_duration(record.boost_secs),
            ));
        }

        let note = if telemetry_reported {
            "Reported by the AZenith daemon for this game session.".to_string()
        } else {
            "Frame rate, temperature and battery were not reported by the daemon for this session."
                .to_string()
        };
        let profile_chip = if record.profile.trim().is_empty() {
            String::new()
        } else {
            format!(
                r#"<span class="chip chip-accent">{}</span>"#,
                dom::html_escape(record.profile.trim())
            )
        };
        let body = format!(
            r##"<div class="session-hero">
  {}
  <div class="session-hero-copy">
    <strong>{}</strong>
    <span class="pkg">{}</span>
    <span class="session-hero-chips">{profile_chip}</span>
  </div>
</div>
<div class="session-stats">{stats}</div>
<p class="session-note">{note}</p>"##,
            dom::mascot_svg("happy", "session-mascot"),
            dom::html_escape(label),
            dom::html_escape(&record.pkg),
        );
        dom::set_html("#sessionBody", &body);
    }

    pub fn open_session_summary(&mut self) {
        if self.session_current.is_none() {
            return;
        }
        self.render_session_summary();
        if !self.layer_open("sessionLayer") {
            self.open_layer("sessionLayer");
        }
        Timeout::new(20, || {
            if let Some(target) = dom::qs("#sessionLayer .session-actions .btn-primary")
                .or_else(|| dom::qs("#sessionLayer .sheet button"))
            {
                dom::focus_el(&target);
            }
        })
        .forget();
    }

    pub fn close_session_summary(&mut self) {
        self.session_current = None;
        self.close_layer("sessionLayer");
    }

    /// Opens the Stellarium profile matching the finished game, or says so
    /// honestly when this device has no matching profile.
    pub fn tune_session_profile(&mut self) {
        let Some(record) = self.session_current.clone() else {
            return;
        };
        let found = self
            .apps
            .iter()
            .find(|app| app.pkg == record.pkg)
            .map(|app| (app.id.clone(), app.name.clone()));
        match found {
            Some((id, name)) => {
                self.close_session_summary();
                self.open_app(&id);
                self.toast(&format!("Tuning {name}"), "sliders");
            }
            None => {
                self.toast("No Stellarium profile matches that game", "alert");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_daemon_records_and_keeps_missing_values() {
        let raw = json!([
            {
                "pkg": "com.game.one",
                "label": "Game One",
                "started": 1700000000u64,
                "ended": 1700003600u64,
                "duration": 3600u64,
                "profile": "Performance",
                "fps_avg": 58,
                "fps_min": 41,
                "low1": 39.5,
                "low01": 28.25,
                "jank": 4u64,
                "cpu_max": 432,
                "bat_start": 90,
                "bat_end": 74,
                "bat_delta": -16,
                "boost_secs": 25u64
            },
            {
                "pkg": "com.game.two",
                "label": "",
                "started": 100,
                "ended": 160,
                "duration": 60,
                "profile": "",
                "fps_avg": -1,
                "fps_min": -1,
                "low1": null,
                "cpu_max": -1,
                "bat_start": null,
                "bat_end": null,
                "bat_delta": null,
                "boost_secs": 0
            }
        ]);
        let records = parse_sessions(&raw);
        assert_eq!(records.len(), 2);
        let first = &records[0];
        assert_eq!(first.label, "Game One");
        assert_eq!(first.profile, "Performance");
        assert_eq!(first.fps_avg, 58);
        assert_eq!(first.low1, Some(39.5));
        assert_eq!(first.low01, Some(28.25));
        assert_eq!(first.jank, Some(4));
        assert_eq!(first.cpu_max, 432);
        assert_eq!(first.bat_delta, Some(-16));
        assert_eq!(first.boost_secs, 25);
        let second = &records[1];
        assert_eq!(second.label, "com.game.two");
        assert_eq!(second.fps_avg, -1);
        assert_eq!(second.low1, None);
        assert_eq!(second.cpu_max, -1);
        assert_eq!(second.bat_start, None);
    }

    #[test]
    fn rejects_malformed_entries_and_clamps_numbers() {
        let raw = json!([
            {"pkg": "", "duration": 50},
            {"pkg": "no.duration"},
            {
                "pkg": "com.ok",
                "label": "Ok",
                "started": 10,
                "ended": 70,
                "duration": 0,
                "fps_avg": 99999,
                "fps_min": -50,
                "cpu_max": 99999,
                "low1": -3,
                "low01": "nope",
                "jank": -2,
                "bat_start": 200,
                "bat_end": 50,
                "bat_delta": 900,
                "boost_secs": 10
            },
            "not an object"
        ]);
        let records = parse_sessions(&raw);
        assert_eq!(records.len(), 1);
        let record = &records[0];
        assert_eq!(record.duration, 60);
        assert_eq!(record.fps_avg, 1000);
        assert_eq!(record.fps_min, -1);
        assert_eq!(record.cpu_max, 2000);
        assert_eq!(record.low1, None);
        assert_eq!(record.low01, None);
        assert_eq!(record.jank, None);
        assert_eq!(record.bat_start, None);
        assert_eq!(record.bat_end, Some(50));
        assert_eq!(record.bat_delta, None);
    }

    #[test]
    fn non_array_payload_is_empty() {
        assert!(parse_sessions(&json!({})).is_empty());
        assert!(parse_sessions(&json!(null)).is_empty());
        assert!(parse_sessions(&json!("sessions")).is_empty());
    }

    #[test]
    fn formats_durations_and_temps() {
        assert_eq!(format_duration(9), "9s");
        assert_eq!(format_duration(60), "1m");
        assert_eq!(format_duration(125), "2m 5s");
        assert_eq!(format_duration(3600), "1h");
        assert_eq!(format_duration(3600 + 12 * 60), "1h 12m");
        assert_eq!(format_temp(-1), None);
        assert_eq!(format_temp(0).as_deref(), Some("0.0 °C"));
        assert_eq!(format_temp(432).as_deref(), Some("43.2 °C"));
    }

    #[test]
    fn session_key_is_stable_and_distinct() {
        let mut a = SessionRecord {
            pkg: "com.game".into(),
            started: 10,
            ended: 80,
            duration: 70,
            ..Default::default()
        };
        let b = a.clone();
        assert_eq!(session_key(&a), session_key(&b));
        a.ended = 90;
        a.duration = 80;
        assert_ne!(session_key(&a), session_key(&b));
    }

    fn record(
        pkg: &str,
        label: &str,
        started: u64,
        duration: u64,
        fps_avg: i64,
        fps_min: i64,
        cpu_max: i64,
        bat_start: Option<i64>,
        bat_end: Option<i64>,
        bat_delta: Option<i64>,
    ) -> SessionRecord {
        SessionRecord {
            pkg: pkg.into(),
            label: label.into(),
            started,
            duration,
            fps_avg,
            fps_min,
            cpu_max,
            bat_start,
            bat_end,
            bat_delta,
            ..Default::default()
        }
    }

    #[test]
    fn battery_drop_prefers_readings_and_falls_back_to_delta() {
        let readings = record("a", "A", 1, 10, 60, 50, 400, Some(90), Some(75), Some(-99));
        assert_eq!(session_battery_drop(&readings), Some(15));
        let delta_only = record("a", "A", 1, 10, 60, 50, 400, None, None, Some(-12));
        assert_eq!(session_battery_drop(&delta_only), Some(12));
        let partial = record("a", "A", 1, 10, 60, 50, 400, Some(80), None, Some(-4));
        assert_eq!(session_battery_drop(&partial), Some(4));
        let missing = record("a", "A", 1, 10, 60, 50, 400, None, Some(70), None);
        assert_eq!(session_battery_drop(&missing), None);
    }

    #[test]
    fn telemetry_complete_requires_every_reading() {
        let complete = record("a", "A", 1, 10, 60, 50, 400, Some(90), Some(80), None);
        assert!(session_telemetry_complete(&complete));
        let mut incomplete = complete.clone();
        incomplete.fps_min = -1;
        assert!(!session_telemetry_complete(&incomplete));
        let mut no_battery = complete.clone();
        no_battery.bat_start = None;
        no_battery.bat_end = Some(85);
        assert!(!session_telemetry_complete(&no_battery));
        let mut no_temp = complete;
        no_temp.cpu_max = -1;
        assert!(!session_telemetry_complete(&no_temp));
    }

    #[test]
    fn aggregates_trends_per_game_and_skips_missing_readings() {
        let records = vec![
            record("com.a", "Old A", 100, 60, 60, 40, 420, Some(90), Some(80), Some(-10)),
            record("com.a", "Game A", 200, 120, 50, 30, 450, None, None, Some(-12)),
            record("com.a", "", 150, 30, -1, -1, -1, None, None, None),
            record("com.b", "Game B", 300, 300, 120, 90, 380, Some(50), Some(45), None),
        ];
        let trends = aggregate_sessions(&records);
        assert_eq!(trends.len(), 2);
        assert_eq!(trends[0].pkg, "com.b");
        assert_eq!(trends[0].label, "Game B");
        assert_eq!(trends[0].sessions, 1);
        assert_eq!(trends[0].incomplete_sessions, 0);
        assert_eq!(trends[0].avg_fps, Some(120.0));
        assert_eq!(trends[0].worst_fps_min, Some(90));
        assert_eq!(trends[0].peak_temp, Some(380));
        assert_eq!(trends[0].battery_drop, Some(5));

        let a = &trends[1];
        assert_eq!(a.pkg, "com.a");
        assert_eq!(a.label, "Game A");
        assert_eq!(a.sessions, 3);
        assert_eq!(a.incomplete_sessions, 1);
        assert_eq!(a.total_duration, 210);
        assert_eq!(a.avg_fps, Some(55.0));
        assert_eq!(a.worst_fps_min, Some(30));
        assert_eq!(a.peak_temp, Some(450));
        assert_eq!(a.battery_drop, Some(22));
        assert_eq!(a.latest_started, 200);
    }

    #[test]
    fn aggregate_keeps_missing_metrics_absent() {
        let records = vec![record("com.c", "", 10, 45, -1, -1, -1, None, None, None)];
        let trends = aggregate_sessions(&records);
        assert_eq!(trends.len(), 1);
        let trend = &trends[0];
        assert_eq!(trend.label, "com.c");
        assert_eq!(trend.avg_fps, None);
        assert_eq!(trend.worst_fps_min, None);
        assert_eq!(trend.peak_temp, None);
        assert_eq!(trend.battery_drop, None);
        assert_eq!(trend.incomplete_sessions, 1);
        assert!(aggregate_sessions(&[]).is_empty());
    }

    #[test]
    fn formats_average_fps_honestly() {
        assert_eq!(format_fps_avg(60.0), "60 fps");
        assert_eq!(format_fps_avg(59.97), "60 fps");
        assert_eq!(format_fps_avg(55.5), "55.5 fps");
        assert_eq!(format_fps_avg(f64::NAN), "—");
    }
}
