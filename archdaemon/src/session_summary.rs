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

//! End-of-game session summary.
//!
//! A lightweight, in-memory sampler runs for the whole time a game is in the
//! foreground and posts one notification when the session ends: duration,
//! average FPS, 1% low, peak SoC temperature, battery delta, and how long the
//! launch boost was active. It reuses the recorder sampler (including the
//! frametime histogram) but never writes a CSV recording and never touches
//! `record_state`, so it cannot interfere with a manual recording.
//!
//! Completed sessions are also appended to a small JSON history file that the
//! manager reads for the "Recent sessions" card in Game Space.

use crate::core::DaemonContext;
use crate::recorder::{frametime, sampler, Session};
use crate::log_info;
use std::time::{Duration, Instant};

/// Do not notify for accidental launches.
const MIN_SUMMARY_SECS: u64 = 30;
/// Keep even short gameplay bursts in the history, but skip app-switch noise.
const MIN_HISTORY_SECS: u64 = 10;
const HISTORY_LIMIT: usize = 50;
const HISTORY_PATH: &str = "/data/adb/.config/AZenith/API/session_history.json";
const HISTORY_APP_PATH: &str = "/data/data/zx.azenith/API/session_history.json";
const BATTERY_CAPACITY: &str = "/sys/class/power_supply/battery/capacity";
const PING_INTERVAL: Duration = Duration::from_secs(15);

pub struct SessionSummary {
    session: Option<Session>,
    pkg: String,
    label: String,
    battery_start: i64,
    boost_ms: u64,
    /// Wall-clock of the previous tick, used to add only the time the boost
    /// was actually active instead of assuming one second per sample.
    last_tick: Instant,
    next_sample: Instant,
    /// A manual recorder ran during this session; its own "Record saved"
    /// notification already covers the result, so stay quiet.
    recorder_seen: bool,
    ping_sum_ms: u64,
    ping_min_ms: i64,
    ping_max_ms: i64,
    ping_samples: u32,
    next_ping: Instant,
}

impl SessionSummary {
    pub fn new() -> Self {
        let now = Instant::now();
        Self {
            session: None,
            pkg: String::new(),
            label: String::new(),
            battery_start: -1,
            boost_ms: 0,
            last_tick: now,
            next_sample: now,
            recorder_seen: false,
            ping_sum_ms: 0,
            ping_min_ms: -1,
            ping_max_ms: -1,
            ping_samples: 0,
            next_ping: now + Duration::from_secs(5),
        }
    }

    pub fn is_active(&self) -> bool {
        self.session.is_some()
    }

    /// Wake the daemon at the next one-second sample while a session is open.
    pub fn ms_until_next_sample(&self) -> Option<i32> {
        if self.session.is_none() {
            return None;
        }
        let left = self.next_sample.saturating_duration_since(Instant::now());
        Some((left.as_micros().div_ceil(1000)).clamp(1, 1000) as i32)
    }

    /// Drive the state machine. Called once per daemon loop, before any
    /// `continue` path, so a game that closes is always finalized.
    pub fn tick(&mut self, ctx: &DaemonContext, recorder_active: bool) {
        self.recorder_seen |= recorder_active;

        let current = ctx.game.gamestart.clone();
        let enabled = ctx.config.session_summary && !ctx.config.disable_tweak;

        if self.session.is_none() {
            if !enabled {
                return;
            }
            if let Some(pkg) = current {
                self.start(ctx, &pkg);
            }
            return;
        }

        // A setting turned off mid-session ends it without a notification.
        if !enabled {
            self.finish(ctx, "disabled", false);
            return;
        }

        if current.as_deref() != Some(self.pkg.as_str()) {
            let reason = if current.is_none() { "game_ended" } else { "game_changed" };
            self.finish(ctx, reason, true);
            if let Some(pkg) = current {
                self.start(ctx, &pkg);
            }
            return;
        }

        // The app label is filled in a little after the package is detected.
        if let Some(name) = ctx.game.active_app_name.as_deref() {
            if !name.is_empty() && name != self.pkg {
                self.label = name.to_string();
            }
        }

        let now = Instant::now();
        let dt = now.saturating_duration_since(self.last_tick);
        if ctx.boost.active {
            self.boost_ms = self.boost_ms.saturating_add(dt.as_millis() as u64);
        }
        self.last_tick = now;

        if now < self.next_sample {
            return;
        }
        self.next_sample = now + Duration::from_secs(1);

        let t = self
            .session
            .as_ref()
            .map(|s| s.began_at.elapsed().as_secs() as i64)
            .unwrap_or(0);
        if let Some(sess) = self.session.as_mut() {
            sampler::sample_once(sess, t);
            sess.last_written_t = t;
        }
        if now >= self.next_ping {
            self.next_ping = now + PING_INTERVAL;
            if let Some(ms) = probe_ping_ms() {
                self.ping_sum_ms = self.ping_sum_ms.saturating_add(ms);
                self.ping_samples = self.ping_samples.saturating_add(1);
                let ms_i = ms as i64;
                if self.ping_min_ms < 0 || ms_i < self.ping_min_ms {
                    self.ping_min_ms = ms_i;
                }
                if ms_i > self.ping_max_ms {
                    self.ping_max_ms = ms_i;
                }
            }
        }
    }

    fn start(&mut self, ctx: &DaemonContext, pkg: &str) {
        let profile = crate::profile::profile_mode_name(ctx.profile.cur_mode).to_string();
        match Session::headless(pkg, &profile) {
            Ok(sess) => {
                let cached = ctx.current_system_cache.battery_level as i64;
                self.battery_start = read_battery().unwrap_or(if cached > 0 { cached } else { -1 });
                self.label = ctx
                    .game
                    .active_app_name
                    .clone()
                    .filter(|s| !s.is_empty() && s != pkg)
                    .unwrap_or_else(|| pkg.to_string());
                self.pkg = pkg.to_string();
                self.boost_ms = 0;
                self.recorder_seen = false;
                self.ping_sum_ms = 0;
                self.ping_min_ms = -1;
                self.ping_max_ms = -1;
                self.ping_samples = 0;
                let now = Instant::now();
                self.next_ping = now + Duration::from_secs(5);
                self.last_tick = now;
                self.next_sample = now + Duration::from_secs(1);
                self.session = Some(sess);
                log_info!("session", "summary started pkg={} label={}", pkg, self.label);
            }
            Err(e) => {
                crate::log_warn!("session", "summary start failed pkg={} err={}", pkg, e);
            }
        }
    }

    fn finish(&mut self, ctx: &DaemonContext, reason: &str, allow_notify: bool) {
        let Some(mut sess) = self.session.take() else {
            return;
        };

        let now = Instant::now();
        let dt = now.saturating_duration_since(self.last_tick);
        if ctx.boost.active {
            self.boost_ms = self.boost_ms.saturating_add(dt.as_millis() as u64);
        }

        // Final sample so duration and the last battery/temperature reading
        // match the elapsed time.
        let t = sess.began_at.elapsed().as_secs() as i64;
        if t > sess.last_written_t {
            sampler::sample_once(&mut sess, t);
        }

        let duration = sess.began_at.elapsed().as_secs();
        let st = sess.sample_accum.to_stats();
        let ft = frametime::summarize(
            &sess.session_hist,
            sess.session_frames,
            sess.session_jank,
            sess.has_frametime,
            sess.session_jank_known,
        );
        let battery_end = read_battery().unwrap_or(-1);
        let battery_delta = if self.battery_start >= 0 && battery_end >= 0 {
            Some(battery_end - self.battery_start)
        } else {
            None
        };
        let boost_secs = self.boost_ms / 1000;
        let ping_avg = if self.ping_samples > 0 {
            Some(((self.ping_sum_ms as f64) / (self.ping_samples as f64)).round() as i64)
        } else {
            None
        };
        let ping_min = if self.ping_samples > 0 { Some(self.ping_min_ms) } else { None };
        let ping_max = if self.ping_samples > 0 { Some(self.ping_max_ms) } else { None };

        log_info!(
            "session",
            "summary pkg={} reason={} duration={}s fps_avg={} fps_min={} low1={} cpu_max={} battery_delta={} boost={}s",
            sess.pkg,
            reason,
            duration,
            st.fps_active_avg,
            st.fps_active_min,
            ft.low1.map(|v| format!("{v:.1}")).unwrap_or_else(|| "null".to_string()),
            st.cpu_max,
            battery_delta.map(|v| v.to_string()).unwrap_or_else(|| "null".to_string()),
            boost_secs
        );

        if ctx.config.session_summary && duration >= MIN_HISTORY_SECS {
            append_history(serde_json::json!({
                "pkg": &sess.pkg,
                "label": &self.label,
                "started": sess.start_epoch,
                "ended": crate::recorder::now_epoch_sec(),
                "duration": duration,
                "profile": &sess.profile,
                "fps_avg": st.fps_active_avg,
                "fps_min": st.fps_active_min,
                "low1": ft.low1,
                "low01": ft.low01,
                "jank": ft.jank,
                "cpu_max": st.cpu_max,
                "bat_start": if self.battery_start >= 0 { Some(self.battery_start) } else { None },
                "bat_end": if battery_end >= 0 { Some(battery_end) } else { None },
                "bat_delta": battery_delta,
                "boost_secs": boost_secs,
                "ping_avg": ping_avg,
                "ping_min": ping_min,
                "ping_max": ping_max,
            }));
        }

        if allow_notify
            && duration >= MIN_SUMMARY_SECS
            && ctx.config.session_summary
            && !self.recorder_seen
        {
            let body = build_body(
                &self.label,
                duration,
                st.fps_active_avg,
                ft.low1,
                st.cpu_max,
                battery_delta,
                boost_secs,
                ping_avg,
            );
            crate::util::notify("Game Session", &body, false, 0, None);
        }

        self.pkg.clear();
        self.label.clear();
        self.battery_start = -1;
        self.boost_ms = 0;
        self.recorder_seen = false;
        self.ping_sum_ms = 0;
        self.ping_min_ms = -1;
        self.ping_max_ms = -1;
        self.ping_samples = 0;
    }
}

fn probe_ping_ms() -> Option<u64> {
    use std::net::{SocketAddr, TcpStream};
    let addr = SocketAddr::from(([1, 1, 1, 1], 443));
    let started = Instant::now();
    match TcpStream::connect_timeout(&addr, Duration::from_millis(250)) {
        Ok(_) => Some(started.elapsed().as_millis().max(1) as u64),
        Err(_) => None,
    }
}

fn read_battery() -> Option<i64> {
    std::fs::read_to_string(BATTERY_CAPACITY)
        .ok()?
        .trim()
        .parse::<i64>()
        .ok()
}

/// Prepend one record to the rolling history file. The list is capped so the
/// file stays tiny; a corrupt/missing file simply starts a fresh list.
fn append_history(record: serde_json::Value) {
    let mut items = std::fs::read_to_string(HISTORY_PATH)
        .ok()
        .and_then(|raw| serde_json::from_str::<Vec<serde_json::Value>>(raw.trim()).ok())
        .unwrap_or_default();
    items.insert(0, record);
    items.truncate(HISTORY_LIMIT);

    let Ok(text) = serde_json::to_string(&items) else {
        return;
    };
    write_history_file(HISTORY_PATH, &text);
    write_history_file(HISTORY_APP_PATH, &text);
}

fn write_history_file(path: &str, text: &str) {
    use std::os::unix::fs::PermissionsExt;

    let tmp = format!("{path}.tmp");
    // Start from a clean temp file so a stale permission mask cannot make the
    // mirror unreadable for the app.
    let _ = std::fs::remove_file(&tmp);
    if crate::io::write2file(&tmp, false, false, text) != 0 {
        return;
    }
    let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o644));
    if std::fs::rename(&tmp, path).is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
}

fn duration_text(secs: u64) -> String {
    if secs >= 3600 {
        format!("{}h {:02}m", secs / 3600, (secs % 3600) / 60)
    } else if secs >= 60 {
        format!("{}m {:02}s", secs / 60, secs % 60)
    } else {
        format!("{}s", secs)
    }
}

fn build_body(
    label: &str,
    duration: u64,
    fps_avg: i64,
    low1: Option<f64>,
    cpu_max_tenths: i64,
    battery_delta: Option<i64>,
    boost_secs: u64,
    ping_avg_ms: Option<i64>,
) -> String {
    let mut parts = Vec::new();
    parts.push(label.to_string());
    parts.push(duration_text(duration));
    if fps_avg >= 0 {
        parts.push(format!("Avg {fps_avg} FPS"));
    }
    if let Some(v) = low1 {
        parts.push(format!("1% low {v:.0} FPS"));
    }
    if cpu_max_tenths >= 0 {
        parts.push(format!("Max {}°C", crate::recorder::temp_csv(cpu_max_tenths)));
    }
    if let Some(v) = battery_delta {
        parts.push(format!("Battery {v:+}%"));
    }
    if boost_secs > 0 {
        parts.push(format!("Boost {boost_secs}s"));
    }
    if let Some(avg) = ping_avg_ms {
        parts.push(format!("Ping {avg} ms"));
    }
    parts.join(" • ")
}
