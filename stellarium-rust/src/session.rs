//! End-of-game session summary sent by the AZenith daemon.
//!
//! `session_history.json` is the only source. Missing telemetry stays missing
//! (negative frame rates, null battery or low-frame values); the sheet never
//! substitutes placeholder numbers.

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
}
