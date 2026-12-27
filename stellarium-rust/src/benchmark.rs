//! Benchmark & analytics for completed game sessions and recorder CSVs.
//!
//! Everything here is derived from the daemon's `session_history.json` and
//! the recorder CSV files in `frameratedata/`. Missing readings stay missing;
//! no metric is invented for a session that did not report it.

use std::collections::HashMap;

use gloo_timers::callback::Timeout;

use crate::dom;
use crate::host;
use crate::session::{
    format_duration, format_fps_avg, format_session_date, session_battery_drop, session_key,
};
use crate::state::{App, RecorderRecording, SessionRecord};

const WEEK_SECS: u64 = 7 * 24 * 60 * 60;

fn now_secs() -> u64 {
    (js_sys::Date::now() / 1000.0).max(0.0) as u64
}

fn esc(value: &str) -> String {
    dom::html_escape(value)
}

fn record_label(record: &SessionRecord) -> &str {
    let label = record.label.trim();
    if label.is_empty() {
        record.pkg.as_str()
    } else {
        label
    }
}

/* ------------------------------------------------------------------ */
/* Timeline CSV parsing                                               */
/* ------------------------------------------------------------------ */

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TimelineSample {
    pub t: f64,
    pub fps: Option<f64>,
    pub cpu_temp: Option<f64>,
    pub bat_temp: Option<f64>,
    pub power_w: Option<f64>,
    pub bat_lvl: Option<f64>,
}

#[derive(Clone, Debug, Default)]
pub struct TimelineData {
    pub name: String,
    pub pkg: String,
    pub profile: String,
    pub duration: u64,
    pub samples: Vec<TimelineSample>,
}

fn parse_num(field: Option<&str>) -> Option<f64> {
    let raw = field?.trim();
    if raw.is_empty() {
        return None;
    }
    let value = raw.parse::<f64>().ok()?;
    (value.is_finite() && value >= 0.0 && value < 1_000_000_000.0).then_some(value)
}

fn column_index(header: &[&str], name: &str) -> Option<usize> {
    header
        .iter()
        .position(|column| column.trim().eq_ignore_ascii_case(name))
}

/// Parses the fixed recorder CSV header (`t,fps,refresh_hz,...`). Columns
/// are matched by name so a future column order change cannot shift values.
pub fn parse_recorder_csv(csv: &str) -> Vec<TimelineSample> {
    let mut lines = csv.lines();
    let header_line = lines.next().unwrap_or("");
    let header: Vec<&str> = header_line.trim().trim_start_matches('\u{feff}').split(',').collect();
    let Some(t_i) = column_index(&header, "t") else {
        return Vec::new();
    };
    let fps_i = column_index(&header, "fps");
    let cpu_i = column_index(&header, "cpu_temp");
    let bat_temp_i = column_index(&header, "bat_temp");
    let ma_i = column_index(&header, "ma");
    let mv_i = column_index(&header, "mv");
    let bat_i = column_index(&header, "bat_lvl");
    let max_i = [Some(t_i), fps_i, cpu_i, bat_temp_i, ma_i, mv_i, bat_i]
        .into_iter()
        .flatten()
        .max()
        .unwrap_or(t_i);

    let mut samples = Vec::new();
    for line in lines {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let fields: Vec<&str> = line.split(',').collect();
        if fields.len() <= max_i {
            continue;
        }
        let Some(t) = parse_num(fields.get(t_i).copied()) else {
            continue;
        };
        let fps = fps_i.and_then(|i| parse_num(fields.get(i).copied())).filter(|v| *v > 0.0);
        let cpu_temp = cpu_i.and_then(|i| parse_num(fields.get(i).copied()));
        let bat_temp = bat_temp_i.and_then(|i| parse_num(fields.get(i).copied()));
        let bat_lvl = bat_i
            .and_then(|i| parse_num(fields.get(i).copied()))
            .filter(|v| *v <= 100.0);
        let power_w = match (
            ma_i.and_then(|i| parse_num(fields.get(i).copied())),
            mv_i.and_then(|i| parse_num(fields.get(i).copied())),
        ) {
            (Some(ma), Some(mv)) if mv > 0.0 => Some((ma.abs() * mv) / 1_000_000.0),
            _ => None,
        };
        samples.push(TimelineSample {
            t,
            fps,
            cpu_temp,
            bat_temp,
            power_w,
            bat_lvl,
        });
    }
    samples
}

fn mean(values: &[f64]) -> Option<f64> {
    if values.is_empty() {
        None
    } else {
        Some(values.iter().sum::<f64>() / values.len() as f64)
    }
}

fn fps_values(samples: &[TimelineSample]) -> Vec<f64> {
    samples.iter().filter_map(|sample| sample.fps).collect()
}

fn avg_fps(samples: &[TimelineSample]) -> Option<f64> {
    mean(&fps_values(samples))
}

fn max_cpu_temp(samples: &[TimelineSample]) -> Option<f64> {
    samples
        .iter()
        .filter_map(|sample| sample.cpu_temp)
        .fold(None, |acc: Option<f64>, value| {
            Some(match acc {
                Some(current) => current.max(value),
                None => value,
            })
        })
}

fn avg_temp(samples: &[TimelineSample]) -> Option<f64> {
    mean(&samples.iter().filter_map(|sample| sample.cpu_temp).collect::<Vec<_>>())
}

fn avg_power(samples: &[TimelineSample]) -> Option<f64> {
    mean(&samples.iter().filter_map(|sample| sample.power_w).collect::<Vec<_>>())
}

fn battery_range(samples: &[TimelineSample]) -> Option<(f64, f64)> {
    let values: Vec<f64> = samples.iter().filter_map(|sample| sample.bat_lvl).collect();
    let first = *values.first()?;
    let last = *values.last()?;
    Some((first, last))
}

fn window_avg_fps(samples: &[TimelineSample], tail: bool) -> Option<f64> {
    let valid: Vec<(f64, f64)> = samples
        .iter()
        .filter_map(|sample| sample.fps.map(|fps| (sample.t, fps)))
        .collect();
    if valid.is_empty() {
        return None;
    }
    let first_t = valid.first()?.0;
    let last_t = valid.last()?.0;
    let span = (last_t - first_t).max(0.001);
    let edge = span * 0.2;
    let selected: Vec<f64> = valid
        .iter()
        .filter(|(t, _)| {
            if tail {
                *t >= last_t - edge
            } else {
                *t <= first_t + edge
            }
        })
        .map(|(_, fps)| *fps)
        .collect();
    mean(&selected)
}

/// Counts contiguous 2+ second stretches where FPS sits below 72% of the
/// session average. Used as the throttle/drop episode count for soak tests.
fn count_drop_episodes(samples: &[TimelineSample]) -> u32 {
    let Some(baseline) = avg_fps(samples) else {
        return 0;
    };
    if baseline <= 0.0 {
        return 0;
    }
    let threshold = baseline * 0.72;
    let mut episodes = 0u32;
    let mut run = 0u32;
    for sample in samples {
        match sample.fps {
            Some(fps) if fps < threshold => {
                run += 1;
                if run == 2 {
                    episodes += 1;
                }
            }
            Some(_) => run = 0,
            None => {}
        }
    }
    episodes
}

/// Low-frame estimate from the per-second FPS samples (1% of samples).
fn low_fps_estimate(samples: &[TimelineSample]) -> Option<f64> {
    let mut fps = fps_values(samples);
    if fps.len() < 3 {
        return None;
    }
    fps.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let index = ((fps.len() as f64) * 0.01).floor() as usize;
    fps.get(index.min(fps.len() - 1)).copied()
}

/* ------------------------------------------------------------------ */
/* Soak / stability analysis                                          */
/* ------------------------------------------------------------------ */

#[derive(Clone, Debug, Default)]
pub struct SoakResult {
    pub recording: String,
    pub duration_secs: u64,
    pub avg_fps: f64,
    pub fps_start: f64,
    pub fps_end: f64,
    pub fps_delta_pct: f64,
    pub throttle_events: u32,
    pub max_temp: f64,
    pub avg_temp: f64,
    pub avg_power_w: f64,
    pub watt_per_fps: f64,
    pub low1_est: Option<f64>,
    pub score: u32,
    pub grade: &'static str,
    pub provisional: bool,
    pub samples: usize,
}

/// Computes the stability score from a recording's CSV samples. Returns
/// `None` when the CSV has no usable FPS readings.
pub fn analyze_soak(recording: &str, samples: &[TimelineSample]) -> Option<SoakResult> {
    let fps_avg = avg_fps(samples)?;
    if samples.len() < 2 {
        return None;
    }
    let first_t = samples.first().map(|s| s.t).unwrap_or(0.0);
    let last_t = samples.last().map(|s| s.t).unwrap_or(0.0);
    let duration_secs = (last_t - first_t).max(0.0) as u64;
    let fps_start = window_avg_fps(samples, false).unwrap_or(fps_avg);
    let fps_end = window_avg_fps(samples, true).unwrap_or(fps_avg);
    let fps_delta_pct = if fps_start > 0.0 {
        ((fps_end - fps_start) / fps_start) * 100.0
    } else {
        0.0
    };
    let throttle_events = count_drop_episodes(samples);
    let max_temp = max_cpu_temp(samples).unwrap_or(-1.0);
    let avg_temp = avg_temp(samples).unwrap_or(-1.0);
    let avg_power_w = avg_power(samples).unwrap_or(-1.0);
    let watt_per_fps = if avg_power_w >= 0.0 && fps_avg > 0.0 {
        avg_power_w / fps_avg
    } else {
        -1.0
    };
    let low1_est = low_fps_estimate(samples);

    let mut score = 100.0_f64;
    if fps_delta_pct < 0.0 {
        score -= (-fps_delta_pct * 2.0).min(30.0);
    }
    score -= (throttle_events as f64 * 6.0).min(30.0);
    if max_temp > 42.0 {
        score -= ((max_temp - 42.0) * 2.0).min(20.0);
    }
    if let Some(low) = low1_est {
        let ratio = low / fps_avg;
        if ratio < 0.6 {
            score -= ((0.6 - ratio) * 50.0).min(15.0);
        }
    }
    let score = score.clamp(0.0, 100.0).round() as u32;
    let grade = match score {
        85..=100 => "A",
        70..=84 => "B",
        50..=69 => "C",
        _ => "D",
    };
    Some(SoakResult {
        recording: recording.to_string(),
        duration_secs,
        avg_fps: fps_avg,
        fps_start,
        fps_end,
        fps_delta_pct,
        throttle_events,
        max_temp,
        avg_temp,
        avg_power_w,
        watt_per_fps,
        low1_est,
        score,
        grade,
        provisional: duration_secs < 600,
        samples: samples.len(),
    })
}

/* ------------------------------------------------------------------ */
/* A/B comparison                                                     */
/* ------------------------------------------------------------------ */

fn jank_per_min(record: &SessionRecord) -> Option<f64> {
    let jank = record.jank? as f64;
    if record.duration == 0 {
        return None;
    }
    Some(jank / (record.duration as f64 / 60.0))
}

fn battery_per_hour(record: &SessionRecord) -> Option<f64> {
    let drop = session_battery_drop(record)? as f64;
    if record.duration == 0 {
        return None;
    }
    Some(drop / (record.duration as f64 / 3600.0))
}

fn peak_temp_c(record: &SessionRecord) -> Option<f64> {
    (record.cpu_max >= 0).then_some(record.cpu_max as f64 / 10.0)
}

fn avg_fps_value(record: &SessionRecord) -> Option<f64> {
    (record.fps_avg >= 0).then_some(record.fps_avg as f64)
}

fn pct_change(a: Option<f64>, b: Option<f64>) -> Option<f64> {
    let (a, b) = (a?, b?);
    if a.abs() < 1e-9 {
        return None;
    }
    Some(((b - a) / a) * 100.0)
}

fn delta_text(a: Option<f64>, b: Option<f64>, unit: &str, decimals: usize) -> String {
    let (Some(a), Some(b)) = (a, b) else {
        return "—".into();
    };
    let delta = b - a;
    let sign = if delta >= 0.0 { "+" } else { "" };
    if decimals == 0 {
        format!("{sign}{delta:.0} {unit}")
    } else {
        format!("{sign}{delta:.*} {unit}", decimals)
    }
}

fn verdict(a: &SessionRecord, b: &SessionRecord) -> (String, &'static str) {
    let (Some(a_avg), Some(b_avg)) = (avg_fps_value(a), avg_fps_value(b)) else {
        return (
            "Not enough FPS data in one of the sessions to judge the change.".into(),
            "is-neutral",
        );
    };
    let fps_pct = pct_change(Some(a_avg), Some(b_avg)).unwrap_or(0.0);
    let low1_pct = pct_change(a.low1, b.low1);
    let jank_pct = pct_change(jank_per_min(a), jank_per_min(b));
    let temp_delta = match (peak_temp_c(a), peak_temp_c(b)) {
        (Some(a), Some(b)) => Some(b - a),
        _ => None,
    };
    let battery_pct = pct_change(battery_per_hour(a), battery_per_hour(b));

    if fps_pct >= 3.0 {
        let mut tradeoffs: Vec<String> = Vec::new();
        if let Some(delta) = temp_delta {
            if delta > 3.0 {
                tradeoffs.push(format!("{delta:+.1} °C hotter"));
            }
        }
        if let Some(pct) = battery_pct {
            if pct > 20.0 {
                tradeoffs.push(format!("{pct:.0}% more battery per hour"));
            }
        }
        if let Some(pct) = low1_pct {
            if pct < -10.0 {
                tradeoffs.push(format!("1% low {pct:.0}% lower"));
            }
        }
        if let Some(pct) = jank_pct {
            if pct > 25.0 {
                tradeoffs.push(format!("{pct:.0}% more jank"));
            }
        }
        if tradeoffs.is_empty() {
            (
                format!(
                    "Worth it: B gains {:+.1}% FPS without hurting thermals, battery or frame pacing.",
                    fps_pct
                ),
                "is-good",
            )
        } else {
            (
                format!(
                    "Trade-off: B gains {:+.1}% FPS but is {}.",
                    fps_pct,
                    tradeoffs.join(", ")
                ),
                "is-warn",
            )
        }
    } else if fps_pct <= -3.0 || low1_pct.is_some_and(|pct| pct <= -10.0) {
        (
            "Not worth it: B is slower or less stable than A; keep A's setup.".into(),
            "is-bad",
        )
    } else {
        (
            "Close call: the two setups are within noise; keep whichever feels smoother.".into(),
            "is-neutral",
        )
    }
}

/* ------------------------------------------------------------------ */
/* Recommendations                                                    */
/* ------------------------------------------------------------------ */

#[derive(Clone, Debug, PartialEq)]
pub struct Recommendation {
    pub icon: &'static str,
    pub title: String,
    pub body: String,
    pub tone: &'static str,
}

/// Rule-based tuning suggestions built from recent session history. Rules
/// only use readings the daemon actually reported.
pub fn build_recommendations(records: &[SessionRecord]) -> Vec<Recommendation> {
    let mut recent: Vec<&SessionRecord> = records.iter().collect();
    recent.sort_by(|a, b| b.started.cmp(&a.started));
    recent.truncate(12);
    let mut out: Vec<Recommendation> = Vec::new();
    if recent.is_empty() {
        out.push(Recommendation {
            icon: "info",
            title: "No session history yet".into(),
            body: "Finish a game session first; recommendations appear once the daemon has frame rate, temperature and battery data.".into(),
            tone: "ok",
        });
        return out;
    }

    let temps: Vec<f64> = recent
        .iter()
        .filter_map(|record| peak_temp_c(record))
        .collect();
    let avg_temp = mean(&temps);
    let hottest = temps.iter().copied().fold(None, |acc: Option<f64>, value| {
        Some(match acc {
            Some(current) => current.max(value),
            None => value,
        })
    });
    if let Some(avg) = avg_temp {
        if avg >= 42.5 || hottest.is_some_and(|value| value >= 45.0) {
            let suggested = ((avg - 2.0).clamp(38.0, 45.0)).round() as i32;
            out.push(Recommendation {
                icon: "thermometer",
                title: "Thermal guard".into(),
                body: format!(
                    "Average peak SoC temperature was {:.1} °C (hottest {:.1} °C). Enable thermal_guard with thermal_guard_temp around {suggested} °C, or lower gpu_cap one step.",
                    avg,
                    hottest.unwrap_or(avg)
                ),
                tone: "warn",
            });
        }
    }

    let with_jank: Vec<&SessionRecord> = recent
        .iter()
        .copied()
        .filter(|record| record.jank.is_some() && record.fps_avg > 0 && record.duration > 0)
        .collect();
    if !with_jank.is_empty() {
        let total_jank: f64 = with_jank.iter().filter_map(|r| r.jank.map(|v| v as f64)).sum();
        let total_frames: f64 = with_jank
            .iter()
            .map(|r| r.fps_avg as f64 * r.duration as f64)
            .sum();
        let jank_pct = if total_frames > 0.0 {
            (total_jank / total_frames) * 100.0
        } else {
            0.0
        };
        let low_ratios: Vec<f64> = recent
            .iter()
            .filter_map(|record| {
                let avg = avg_fps_value(record)?;
                let low = record.low1?;
                (avg > 0.0).then_some(low / avg)
            })
            .collect();
        let worst_low_ratio = low_ratios.iter().copied().fold(None, |acc: Option<f64>, value| {
            Some(match acc {
                Some(current) => current.min(value),
                None => value,
            })
        });
        if jank_pct >= 1.5 || worst_low_ratio.is_some_and(|ratio| ratio < 0.6) {
            let low_note = worst_low_ratio
                .map(|ratio| format!(" Worst 1% low was {:.0}% of the average FPS.", ratio * 100.0))
                .unwrap_or_default();
            out.push(Recommendation {
                icon: "gauge",
                title: "Frame pacing".into(),
                body: format!(
                    "Jank was {:.1}% of rendered frames.{low_note} Try lowering gpu_cap one step or enabling sustained_gaming for a steadier frame rate.",
                    jank_pct
                ),
                tone: "warn",
            });
        }
    }

    let rates: Vec<f64> = recent.iter().filter_map(|record| battery_per_hour(record)).collect();
    if let Some(avg_rate) = mean(&rates) {
        if avg_rate >= 18.0 {
            out.push(Recommendation {
                icon: "battery",
                title: "Battery drain".into(),
                body: format!(
                    "Average drain was {:.0}%/hour. Enable sustained_gaming or lower gpu_cap one step; if Launch boost is on, shorten launch_boost_duration to 10–15 s.",
                    avg_rate
                ),
                tone: "warn",
            });
        }
    }

    let best_low_ratio = {
        let ratios: Vec<f64> = recent
            .iter()
            .filter_map(|record| {
                let avg = avg_fps_value(record)?;
                let low = record.low1?;
                (avg > 0.0).then_some(low / avg)
            })
            .collect();
        ratios.into_iter().fold(None, |acc: Option<f64>, value| {
            Some(match acc {
                Some(current) => current.max(value),
                None => value,
            })
        })
    };
    let no_boost_sessions = recent.iter().filter(|record| record.boost_secs == 0).count();
    if recent.len() >= 2
        && no_boost_sessions == recent.len()
        && best_low_ratio.is_some_and(|ratio| ratio < 0.7)
    {
        out.push(Recommendation {
            icon: "zap",
            title: "Launch boost".into(),
            body: "Sessions had no launch boost and the 1% low stayed well below the average. Enable launch_boost with launch_boost_duration around 15 s to smooth the opening minute of a game.".into(),
            tone: "info",
        });
    }

    if out.is_empty() {
        if let Some(avg) = avg_temp {
            let headroom = avg < 39.5 && best_low_ratio.is_none_or(|ratio| ratio >= 0.75);
            if headroom {
                out.push(Recommendation {
                    icon: "sparkles",
                    title: "Performance headroom".into(),
                    body: format!(
                        "Average peak temperature stayed at {:.1} °C and frame pacing was steady. You can try raising gpu_cap one step if you want more FPS; keep thermal_guard on as a safety net.",
                        avg
                    ),
                    tone: "ok",
                });
            } else {
                out.push(Recommendation {
                    icon: "check",
                    title: "No tuning changes needed".into(),
                    body: "Recent sessions stayed within the temperature, battery and frame-pacing targets. Keep the current GPU cap, guard and launch boost settings.".into(),
                    tone: "ok",
                });
            }
        } else {
            out.push(Recommendation {
                icon: "info",
                title: "More telemetry needed".into(),
                body: "Sessions so far did not report temperature or 1% low readings. Recommendations appear once those readings are available.".into(),
                tone: "ok",
            });
        }
    }
    out.truncate(3);
    out
}

/* ------------------------------------------------------------------ */
/* History screen rendering                                           */
/* ------------------------------------------------------------------ */

pub fn render_history_bench(state: &App) {
    if state.active_screen != "history" {
        return;
    }
    let Some(container) = dom::by_id("benchmarkPanels") else {
        return;
    };
    let records = &state.host.sessions;
    let html = format!(
        "{}{}{}{}{}{}",
        ab_card(state, records),
        weekly_card(records),
        recommendations_card(records),
        autotune_card(state),
        soak_card(state),
        recordings_card(state),
    );
    dom::set_html_el(&container, &html);
}

fn card_head(icon: &str, title: &str, note: &str) -> String {
    format!(
        r##"<div class="bench-card-head">
  <span class="bench-card-icon"><svg class="i"><use href="#i-{icon}"/></svg></span>
  <span class="bench-card-copy"><strong>{}</strong><small>{}</small></span>
</div>"##,
        esc(title),
        esc(note),
    )
}

fn metric_tile(label: &str, value: &str, class_name: &str) -> String {
    format!(
        r##"<div class="bench-metric {class_name}"><small>{}</small><strong>{}</strong></div>"##,
        esc(label),
        esc(value),
    )
}

fn ab_row(label: &str, a: &str, b: &str, delta: &str) -> String {
    format!(
        r##"<div class="bench-ab-row"><span>{}</span><b>{}</b><b>{}</b><em>{}</em></div>"##,
        esc(label),
        esc(a),
        esc(b),
        esc(delta),
    )
}

fn find_record<'a>(records: &'a [SessionRecord], key: &str) -> Option<&'a SessionRecord> {
    records.iter().find(|record| session_key(record) == key)
}

/// Resolved A/B pair: explicit selections win, otherwise the two newest
/// sessions (newest as B, previous as A).
fn resolve_ab<'a>(state: &App, records: &'a [SessionRecord]) -> (Option<&'a SessionRecord>, Option<&'a SessionRecord>) {
    let mut recent: Vec<&SessionRecord> = records.iter().collect();
    recent.sort_by(|a, b| b.started.cmp(&a.started));
    let default_b = recent.first().copied();
    let default_a = recent.get(1).copied();
    let mut a = state
        .bench_a
        .as_deref()
        .and_then(|key| find_record(records, key))
        .or(default_a);
    let mut b = state
        .bench_b
        .as_deref()
        .and_then(|key| find_record(records, key))
        .or(default_b);
    if let (Some(left), Some(right)) = (a, b) {
        if session_key(left) == session_key(right) {
            if state.bench_b.is_some() {
                a = default_a;
            } else {
                b = default_b;
            }
        }
    }
    (a, b)
}

fn ab_card(state: &App, records: &[SessionRecord]) -> String {
    let (a, b) = resolve_ab(state, records);
    let body = match (a, b) {
        (Some(a), Some(b)) if session_key(a) != session_key(b) => {
            let a_label = record_label(a);
            let b_label = record_label(b);
            let avg_a = avg_fps_value(a);
            let avg_b = avg_fps_value(b);
            let low_a = a.low1;
            let low_b = b.low1;
            let jank_a = jank_per_min(a);
            let jank_b = jank_per_min(b);
            let temp_a = peak_temp_c(a);
            let temp_b = peak_temp_c(b);
            let bat_a = battery_per_hour(a);
            let bat_b = battery_per_hour(b);
            let fmt_opt = |value: Option<f64>, unit: &str, decimals: usize| match value {
                Some(v) => format!("{v:.decimals$} {unit}").trim().to_string(),
                None => "—".into(),
            };
            let rows = [
                ab_row(
                    "Avg FPS",
                    &fmt_opt(avg_a, "fps", 0),
                    &fmt_opt(avg_b, "fps", 0),
                    &delta_text(avg_a, avg_b, "fps", 0),
                ),
                ab_row(
                    "1% low",
                    &fmt_opt(low_a, "fps", 1),
                    &fmt_opt(low_b, "fps", 1),
                    &delta_text(low_a, low_b, "fps", 1),
                ),
                ab_row(
                    "Jank / min",
                    &fmt_opt(jank_a, "", 1),
                    &fmt_opt(jank_b, "", 1),
                    &delta_text(jank_a, jank_b, "/min", 1),
                ),
                ab_row(
                    "Peak temp",
                    &fmt_opt(temp_a, "°C", 1),
                    &fmt_opt(temp_b, "°C", 1),
                    &delta_text(temp_a, temp_b, "°C", 1),
                ),
                ab_row(
                    "Battery / hour",
                    &fmt_opt(bat_a, "%/h", 0),
                    &fmt_opt(bat_b, "%/h", 0),
                    &delta_text(bat_a, bat_b, "%/h", 0),
                ),
            ]
            .join("");
            let (verdict_text, verdict_class) = verdict(a, b);
            format!(
                r##"<div class="bench-ab-picks">
  <span class="bench-ab-tag">A</span><span class="bench-ab-name">{}</span>
  <span class="bench-ab-tag">B</span><span class="bench-ab-name">{}</span>
</div>
<div class="bench-ab-table">
  <div class="bench-ab-row bench-ab-head"><span>Metric</span><b>A</b><b>B</b><em>B − A</em></div>
  {rows}
</div>
<p class="bench-ab-meta">A: {} · {} · {}. B: {} · {} · {}. Tap A or B on a recent session to change the pair.</p>
<div class="bench-verdict {verdict_class}">{}</div>
<button class="btn btn-ghost safety-small-btn" type="button" data-action="bench-ab-clear"><svg class="i"><use href="#i-refresh"/></svg>Use newest pair</button>"##,
                esc(a_label),
                esc(b_label),
                esc(&format_session_date(a.started)),
                esc(&format_duration(a.duration)),
                esc(if a.profile.trim().is_empty() { "profile unknown" } else { a.profile.trim() }),
                esc(&format_session_date(b.started)),
                esc(&format_duration(b.duration)),
                esc(if b.profile.trim().is_empty() { "profile unknown" } else { b.profile.trim() }),
                esc(&verdict_text),
            )
        }
        _ => r##"<p class="bench-empty">Finish at least two game sessions with different profiles or settings, then pick A and B from the recent sessions list.</p>"##.to_string(),
    };
    format!(
        r##"<section class="bench-card">
  {}
  {body}
</section>"##,
        card_head(
            "sliders",
            "A/B experiment",
            "Compare two sessions: avg FPS, 1% low, jank, peak temp, battery per hour",
        )
    )
}

fn weekly_card(records: &[SessionRecord]) -> String {
    let now = now_secs();
    let week_start = now.saturating_sub(WEEK_SECS);
    let week: Vec<&SessionRecord> = records
        .iter()
        .filter(|record| record.started >= week_start && record.started <= now + 300)
        .collect();
    let week_sessions = week.len();
    let week_duration: u64 = week.iter().map(|record| record.duration).sum();
    let mut groups: HashMap<&str, (String, u64, usize, Vec<f64>)> = HashMap::new();
    for record in &week {
        let entry = groups
            .entry(record.pkg.as_str())
            .or_insert_with(|| (record_label(record).to_string(), 0, 0, Vec::new()));
        entry.1 = entry.1.saturating_add(record.duration);
        entry.2 += 1;
        if let Some(avg) = avg_fps_value(record) {
            entry.3.push(avg);
        }
    }
    let mut week_rows: Vec<(String, u64, usize, Option<f64>)> = groups
        .into_values()
        .map(|(label, duration, sessions, fps)| (label, duration, sessions, mean(&fps)))
        .collect();
    week_rows.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let week_list = if week_rows.is_empty() {
        r##"<p class="bench-empty">No completed sessions in the last 7 days. Play a game with the AZenith daemon running and it will appear here.</p>"##.to_string()
    } else {
        let mut html = String::from(r##"<div class="bench-week-list">"##);
        for (label, duration, sessions, fps) in &week_rows {
            let fps_text = fps.map(format_fps_avg).unwrap_or_else(|| "FPS n/a".into());
            html.push_str(&format!(
                r##"<div class="bench-week-row"><span><strong>{}</strong><small>{} session{} · {}</small></span><b>{}</b></div>"##,
                esc(label),
                sessions,
                if *sessions == 1 { "" } else { "s" },
                esc(&fps_text),
                esc(&format_duration(*duration))
            ));
        }
        html.push_str("</div>");
        html
    };

    let mut all_groups: HashMap<&str, (String, u64, usize)> = HashMap::new();
    for record in records {
        let entry = all_groups
            .entry(record.pkg.as_str())
            .or_insert_with(|| (record_label(record).to_string(), 0, 0));
        entry.1 = entry.1.saturating_add(record.duration);
        entry.2 += 1;
    }
    let mut all_rows: Vec<(String, u64, usize)> = all_groups.into_values().collect();
    all_rows.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let all_list = if all_rows.is_empty() {
        String::new()
    } else {
        let mut html = String::from(r##"<div class="bench-subhead">Playtime by game · all time</div><div class="bench-week-list">"##);
        for (label, duration, sessions) in all_rows.iter().take(6) {
            html.push_str(&format!(
                r##"<div class="bench-week-row"><span><strong>{}</strong><small>{} session{}</small></span><b>{}</b></div>"##,
                esc(label),
                sessions,
                if *sessions == 1 { "" } else { "s" },
                esc(&format_duration(*duration))
            ));
        }
        html.push_str("</div>");
        html
    };

    let tiles = format!(
        r##"<div class="bench-metrics">{}{}{}</div>"##,
        metric_tile("This week", &format!("{week_sessions} session{}", if week_sessions == 1 { "" } else { "s" }), ""),
        metric_tile("Play time", &format_duration(week_duration), ""),
        metric_tile("Games", &format!("{}", week_rows.len()), ""),
    );
    format!(
        r##"<section class="bench-card">
  {}
  {tiles}
  {week_list}
  {all_list}
</section>"##,
        card_head("clock", "Weekly summary", "Last 7 days and all-time play time per game")
    )
}

fn recommendations_card(records: &[SessionRecord]) -> String {
    let recs = build_recommendations(records);
    let items = recs
        .iter()
        .map(|rec| {
            format!(
                r##"<div class="bench-rec {tone}">
  <svg class="i"><use href="#i-{icon}"/></svg>
  <span><strong>{}</strong><span>{}</span></span>
</div>"##,
                esc(&rec.title),
                esc(&rec.body),
                tone = rec.tone,
                icon = rec.icon,
            )
        })
        .collect::<Vec<_>>()
        .join("");
    format!(
        r##"<section class="bench-card">
  {}
  <div class="bench-rec-list">{items}</div>
</section>"##,
        card_head(
            "sparkles",
            "Tuning recommendations",
            "Suggestions for GPU cap, thermal guard and launch boost from recent history"
        )
    )
}

fn autotune_card(state: &App) -> String {
    let chip = |field: &str, value: u32, current: u32, label: &str| -> String {
        format!(
            r##"<button class="bench-pick{}" type="button" data-action="autotune-set" data-field="{field}" data-value="{value}">{}</button>"##,
            if current == value { " is-active" } else { "" },
            esc(label),
        )
    };
    let fps_chips = [60u32, 90, 120, 144]
        .iter()
        .map(|v| chip("fps", *v, state.autotune_target_fps, &format!("{v} FPS")))
        .collect::<Vec<_>>()
        .join("");
    let temp_chips = [40u32, 43, 45, 48]
        .iter()
        .map(|v| chip("temp", *v, state.autotune_target_temp, &format!("{v} °C")))
        .collect::<Vec<_>>()
        .join("");
    let bat_chips = [10u32, 15, 20, 30]
        .iter()
        .map(|v| chip("bat", *v, state.autotune_target_bat, &format!("{v}%")))
        .collect::<Vec<_>>()
        .join("");
    let running = state.bench_soak_started > 0;
    let run_disabled = if state.host.connected && state.recorder.available && !running { "" } else { " disabled" };
    let plan_html = match &state.autotune_plan {
        Some(steps) if !steps.is_empty() => {
            let mut rows = String::new();
            for step in steps {
                rows.push_str(&format!(
                    r##"<div class="bench-rec"><svg class="i"><use href="#i-sparkles"/></svg><span><strong>{}</strong><span>{}</span></span></div>"##,
                    esc(&step.title),
                    esc(&step.detail),
                ));
            }
            format!(
                r##"{rows}<button class="btn btn-primary safety-small-btn" type="button" data-action="autotune-apply"><svg class="i"><use href="#i-check"/></svg>Apply settings</button>"##
            )
        }
        Some(_) => r##"<p class="bench-empty">No setting changes are needed for these targets.</p>"##.to_string(),
        None => r##"<p class="bench-empty">Run a short test or build a plan from your session history.</p>"##.to_string(),
    };
    let pending = if state.autotune_pending {
        r##"<p class="bench-note">Auto-tune test running. Keep the game open; the plan appears when it finishes.</p>"##
    } else {
        ""
    };
    format!(
        r##"<section class="bench-card">
  {}
  <div class="bench-note">Target FPS</div><div class="bench-chip-row">{fps_chips}</div>
  <div class="bench-note">Maximum temperature</div><div class="bench-chip-row">{temp_chips}</div>
  <div class="bench-note">Minimum battery</div><div class="bench-chip-row">{bat_chips}</div>
  <div class="bench-chip-row">
    <button class="btn btn-ghost safety-small-btn" type="button" data-action="autotune-run"{run_disabled}><svg class="i"><use href="#i-play"/></svg>Run 3-min test</button>
    <button class="btn btn-ghost safety-small-btn" type="button" data-action="autotune-plan"><svg class="i"><use href="#i-sparkles"/></svg>Build plan</button>
  </div>
  {pending}
  <div class="bench-rec-list">{plan_html}</div>
</section>"##,
        card_head(
            "sparkles",
            "Auto-tune wizard",
            "Pick a target, run a short session, then apply the suggested settings",
        )
    )
}

fn soak_card(state: &App) -> String {
    let active = state.bench_soak_started > 0;
    let recordings_with_csv = state.recorder.recordings.iter().filter(|record| record.csv).count();
    let controls = if active {
        let target = (state.bench_soak_target_mins.max(1) as u64) * 60;
        let elapsed = now_secs().saturating_sub(state.bench_soak_started).min(target);
        let pct = ((elapsed as f64 / target as f64) * 100.0).clamp(0.0, 100.0) as u32;
        format!(
            r##"<div class="bench-soak-active">
  <div class="bench-soak-line"><strong>Soak test running</strong><span>{} / {} min</span></div>
  <div class="bench-progress"><span style="width:{pct}%"></span></div>
  <small>Keep the game open. The recorder stops automatically when the timer ends.</small>
  <button class="btn btn-ghost safety-small-btn" type="button" data-action="soak-stop"><svg class="i"><use href="#i-x"/></svg>Stop soak test</button>
</div>"##,
            esc(&format_duration(elapsed)),
            esc(&format_duration(target)),
        )
    } else {
        format!(
            r##"<div class="bench-chip-row">
  <button class="btn btn-ghost safety-small-btn" type="button" data-action="soak-start" data-minutes="10"{}><svg class="i"><use href="#i-play"/></svg>Start 10 min</button>
  <button class="btn btn-ghost safety-small-btn" type="button" data-action="soak-start" data-minutes="20"{}><svg class="i"><use href="#i-play"/></svg>Start 20 min</button>
  <button class="btn btn-ghost safety-small-btn" type="button" data-action="soak-start" data-minutes="30"{}><svg class="i"><use href="#i-play"/></svg>Start 30 min</button>
</div>
<p class="bench-note">Starts the daemon recorder right away; a game must be in the foreground. The recorder saves the CSV when the timer ends or the game closes.</p>"##,
            if state.host.connected && state.recorder.available { "" } else { " disabled" },
            if state.host.connected && state.recorder.available { "" } else { " disabled" },
            if state.host.connected && state.recorder.available { "" } else { " disabled" },
        )
    };

    let result_html = match &state.bench_soak_result {
        Some(result) => {
            let delta = if result.fps_delta_pct >= 0.0 {
                format!("+{:.1}%", result.fps_delta_pct)
            } else {
                format!("{:.1}%", result.fps_delta_pct)
            };
            let temp = if result.max_temp >= 0.0 {
                format!("{:.1} °C", result.max_temp)
            } else {
                "n/a".into()
            };
            let power = if result.avg_power_w >= 0.0 {
                format!("{:.2} W", result.avg_power_w)
            } else {
                "n/a".into()
            };
            let watt_per_fps = if result.watt_per_fps >= 0.0 {
                format!("{:.3} W/fps", result.watt_per_fps)
            } else {
                "n/a".into()
            };
            let provisional = if result.provisional {
                r##"<span class="chip chip-dim">Short session · score provisional</span>"##
            } else {
                ""
            };
            format!(
                r##"<div class="bench-soak-result">
  <div class="bench-soak-score"><span>Stability score</span><strong>{score}<small>/100 · grade {grade}</small></strong>{provisional}</div>
  <div class="bench-metrics">
    {}{}{}{}{}{}
  </div>
  <p class="bench-ab-meta">Latest analysis: {name} ({samples} samples)</p>
</div>"##,
                metric_tile("Avg FPS", &format!("{:.0}", result.avg_fps), ""),
                metric_tile("FPS delta", &delta, if result.fps_delta_pct < -5.0 { "is-warn" } else { "" }),
                metric_tile("Drop episodes", &format!("{}", result.throttle_events), if result.throttle_events >= 3 { "is-warn" } else { "" }),
                metric_tile("Max temp", &temp, if result.max_temp > 45.0 { "is-warn" } else { "" }),
                metric_tile("Avg power", &power, ""),
                metric_tile("Watt / FPS", &watt_per_fps, ""),
                score = result.score,
                grade = result.grade,
                provisional = provisional,
                name = esc(&result.recording),
                samples = result.samples,
            )
        }
        None => r##"<p class="bench-empty">No soak analysis yet. Start a test, or tap Analyze latest to score the newest recording CSV.</p>"##.to_string(),
    };
    let analyze_disabled = if recordings_with_csv > 0 { "" } else { " disabled" };
    format!(
        r##"<section class="bench-card">
  {}
  {controls}
  {result_html}
  <button class="btn btn-ghost safety-small-btn" type="button" data-action="soak-analyze"{analyze_disabled}><svg class="i"><use href="#i-gauge"/></svg>Analyze latest</button>
</section>"##,
        card_head(
            "clock",
            "Stability / soak test",
            "10 to 30 minutes · score from FPS delta, drop episodes, max temp and watt per FPS"
        )
    )
}

fn recordings_card(state: &App) -> String {
    let rec = &state.recorder;
    let mut rows: Vec<&RecorderRecording> = rec.recordings.iter().collect();
    rows.sort_by(|a, b| b.start.cmp(&a.start).then_with(|| a.name.cmp(&b.name)));
    let auto_label = if rec.auto_record { "Auto-record: On" } else { "Auto-record: Off" };
    let auto_btn = format!(
        r##"<button class="bench-pick{}" type="button" data-action="recorder-auto-toggle" aria-label="Toggle auto-record while gaming"><svg class="i"><use href="#i-{icon}"/></svg>{label}</button>"##,
        if rec.auto_record { " is-active" } else { "" },
        icon = if rec.auto_record { "check" } else { "play" },
        label = auto_label,
    );
    let list = if rows.is_empty() {
        r##"<p class="bench-empty">No recorder recordings yet. Finish a game with auto-record on, or start the recorder from Game Space → Recorder.</p>"##.to_string()
    } else {
        let mut html = String::from(r##"<div class="bench-rec-list">"##);
        for recording in rows.iter().take(8) {
            let label = if recording.pkg.is_empty() { "App unknown" } else { recording.pkg.as_str() };
            let temp = if recording.cpu_temp_max >= 0.0 {
                format!("{:.1} °C", recording.cpu_temp_max)
            } else {
                "—".into()
            };
            let power = if recording.power_avg_mw >= 0.0 {
                format!("{:.2} W", recording.power_avg_mw / 1000.0)
            } else {
                "—".into()
            };
            let timeline_btn = if recording.csv {
                format!(
                    r##"<button class="bench-pick" type="button" data-action="bench-timeline" data-csv="{}"><svg class="i"><use href="#i-gauge"/></svg>Timeline</button>"##,
                    esc(&recording.name)
                )
            } else {
                String::new()
            };
            let export_btn = if recording.csv {
                format!(
                    r##"<button class="bench-pick" type="button" data-action="recorder-export" data-csv="{}"><svg class="i"><use href="#i-download"/></svg>CSV</button>"##,
                    esc(&recording.name)
                )
            } else {
                String::new()
            };
            let date = if recording.start > 0 {
                format_session_date(recording.start.max(0) as u64)
            } else {
                "Unknown date".into()
            };
            html.push_str(&format!(
                r##"<div class="bench-rec-item">
  <div class="bench-rec-main">
    <strong>{label}</strong>
    <span>{date} · {duration} · Avg {avg} · 1% low {low1}</span>
    <span>Peak {temp} · Avg power {power} · {profile}</span>
  </div>
  <div class="bench-rec-actions">{timeline_btn}{export_btn}</div>
</div>"##,
                label = esc(label),
                date = esc(&date),
                duration = esc(&format_duration(recording.duration.max(0) as u64)),
                avg = esc(&recorder_fps(recording.fps_avg)),
                low1 = esc(&recorder_optional_fps(recording.low1)),
                temp = esc(&temp),
                power = esc(&power),
                profile = esc(if recording.profile.trim().is_empty() { "profile unknown" } else { recording.profile.trim() }),
            ));
        }
        html.push_str("</div>");
        if rows.len() > 8 {
            html.push_str(&format!(
                r##"<p class="bench-note">+ {} older recording{} · see Game Space → Recorder for the full list.</p>"##,
                rows.len() - 8,
                if rows.len() - 8 == 1 { "" } else { "s" }
            ));
        }
        html
    };
    format!(
        r##"<section class="bench-card">
  {}
  <div class="bench-chip-row">{auto_btn}</div>
  {list}
</section>"##,
        card_head(
            "file-lines",
            "Recordings & timeline",
            "Open a recorded session timeline from its CSV, or export the CSV to Download"
        )
    )
}

fn recorder_fps(value: f64) -> String {
    if value.is_finite() && value >= 0.0 {
        format!("{value:.0} fps")
    } else {
        "—".into()
    }
}

fn recorder_optional_fps(value: Option<f64>) -> String {
    value
        .filter(|v| v.is_finite() && *v >= 0.0)
        .map(|v| format!("{v:.1} fps"))
        .unwrap_or_else(|| "—".into())
}

/* ------------------------------------------------------------------ */
/* Row controls + actions                                             */
/* ------------------------------------------------------------------ */

fn matching_recording<'a>(state: &'a App, record: &SessionRecord) -> Option<&'a RecorderRecording> {
    let started = record.started as i64;
    let ended = if record.ended > 0 {
        record.ended as i64
    } else {
        started + record.duration as i64
    };
    let low = started.saturating_sub(300);
    let high = ended.saturating_add(300);
    state
        .recorder
        .recordings
        .iter()
        .filter(|rec| rec.csv && rec.pkg == record.pkg && rec.start >= low && rec.start <= high)
        .min_by_key(|rec| (rec.start - started).abs())
}

/// A/B pick buttons and an optional Timeline button for one history row.
pub fn session_pick_controls(state: &App, record: &SessionRecord) -> String {
    let key = session_key(record);
    let (a, b) = resolve_ab(state, &state.host.sessions);
    let is_a = a.is_some_and(|item| session_key(item) == key);
    let is_b = b.is_some_and(|item| session_key(item) == key);
    let mut html = format!(
        r##"<button class="bench-pick{}" type="button" data-action="bench-pick-a" data-key="{}" aria-label="Use this session as A">A</button><button class="bench-pick{}" type="button" data-action="bench-pick-b" data-key="{}" aria-label="Use this session as B">B</button>"##,
        if is_a { " is-active" } else { "" },
        esc(&key),
        if is_b { " is-active" } else { "" },
        esc(&key),
    );
    if let Some(rec) = matching_recording(state, record) {
        html.push_str(&format!(
            r##"<button class="bench-pick" type="button" data-action="bench-timeline" data-csv="{}" aria-label="Open session timeline"><svg class="i"><use href="#i-gauge"/></svg>Timeline</button>"##,
            esc(&rec.name)
        ));
    }
    html
}

pub fn pick_ab(state: &mut App, slot: &str, key: &str) {
    if find_record(&state.host.sessions, key).is_none() {
        return;
    }
    if slot == "a" {
        state.bench_a = Some(key.to_string());
    } else if slot == "b" {
        state.bench_b = Some(key.to_string());
    }
    state.render_session_history();
}

pub fn clear_ab(state: &mut App) {
    state.bench_a = None;
    state.bench_b = None;
    state.render_session_history();
}

/* ------------------------------------------------------------------ */
/* Timeline sheet                                                     */
/* ------------------------------------------------------------------ */

pub fn open_timeline(state: &mut App, csv_name: &str) {
    let name = csv_name.trim();
    if name.is_empty() || name.contains("..") || name.contains('/') || !name.ends_with(".csv") {
        state.toast("Invalid recording name", "alert");
        return;
    }
    let recording = state
        .recorder
        .recordings
        .iter()
        .find(|record| record.name == name)
        .cloned();
    let raw = host::recorder_csv(name);
    if raw.trim().is_empty() {
        state.toast("Could not read the recording CSV", "alert");
        return;
    }
    let samples = parse_recorder_csv(&raw);
    if samples.is_empty() {
        state.toast("Recording CSV has no timestamped samples", "alert");
        return;
    }
    let first_t = samples.first().map(|sample| sample.t).unwrap_or(0.0);
    let last_t = samples.last().map(|sample| sample.t).unwrap_or(0.0);
    let duration = recording
        .as_ref()
        .map(|rec| rec.duration.max(0) as u64)
        .filter(|duration| *duration > 0)
        .unwrap_or_else(|| (last_t - first_t).max(0.0) as u64);
    state.bench_timeline = Some(TimelineData {
        name: name.to_string(),
        pkg: recording
            .as_ref()
            .map(|rec| rec.pkg.clone())
            .unwrap_or_default(),
        profile: recording
            .as_ref()
            .map(|rec| rec.profile.clone())
            .unwrap_or_default(),
        duration,
        samples,
    });
    render_timeline_sheet(state);
    if !state.layer_open("timelineSheetLayer") {
        state.open_layer("timelineSheetLayer");
    }
}

pub fn close_timeline(state: &mut App) {
    if state.layer_open("timelineSheetLayer") {
        state.close_layer("timelineSheetLayer");
    }
}

fn chart_svg(samples: &[TimelineSample], pick: impl Fn(&TimelineSample) -> Option<f64>, css: &str) -> String {
    let points: Vec<(f64, f64)> = samples
        .iter()
        .filter_map(|sample| pick(sample).map(|value| (sample.t, value)))
        .collect();
    if points.len() < 2 {
        return r##"<p class="timeline-empty">Not enough readings for a chart.</p>"##.to_string();
    }
    let min_x = points.first().map(|p| p.0).unwrap_or(0.0);
    let max_x = points.last().map(|p| p.0).unwrap_or(1.0);
    let min_y = points.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
    let max_y = points.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max);
    let span_x = (max_x - min_x).max(0.001);
    let span_y = (max_y - min_y).max(0.001);
    let step = ((points.len() as f64) / 140.0).ceil().max(1.0) as usize;
    let mut coords = String::new();
    let mut index = 0usize;
    for (x, y) in points.iter() {
        if index % step == 0 || index + 1 == points.len() {
            let px = ((x - min_x) / span_x) * 294.0 + 3.0;
            let py = 61.0 - ((y - min_y) / span_y) * 55.0;
            coords.push_str(&format!("{px:.1},{py:.1} "));
        }
        index += 1;
    }
    format!(
        r##"<svg viewBox="0 0 300 64" preserveAspectRatio="none" aria-hidden="true"><polyline class="{css}" points="{}"/><line class="timeline-axis" x1="0" y1="62" x2="300" y2="62"/></svg>"##,
        coords.trim()
    )
}

fn chart_card(
    title: &str,
    value: &str,
    samples: &[TimelineSample],
    pick: impl Fn(&TimelineSample) -> Option<f64>,
    css: &str,
) -> String {
    let values: Vec<f64> = samples.iter().filter_map(|sample| pick(sample)).collect();
    let range = if values.is_empty() {
        String::new()
    } else {
        let min = values.iter().copied().fold(f64::INFINITY, f64::min);
        let max = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        format!("{min:.1} – {max:.1}")
    };
    format!(
        r##"<div class="timeline-chart">
  <div class="timeline-chart-head"><strong>{}</strong><span>{} · {}</span></div>
  {}
</div>"##,
        esc(title),
        esc(value),
        esc(&range),
        chart_svg(samples, pick, css),
    )
}

pub fn render_timeline_sheet(state: &App) {
    let Some(data) = &state.bench_timeline else {
        dom::set_html("#timelineBody", "");
        return;
    };
    let label = if data.pkg.trim().is_empty() {
        data.name.clone()
    } else {
        data.pkg.clone()
    };
    dom::set_text("#timelineSheetTitle", &label);
    let profile = if data.profile.trim().is_empty() {
        "profile unknown".to_string()
    } else {
        data.profile.clone()
    };
    dom::set_text(
        "#timelineSheetSub",
        &format!(
            "{} · {} · {} samples",
            format_duration(data.duration),
            profile,
            data.samples.len()
        ),
    );

    let avg = avg_fps(&data.samples);
    let max_temp = max_cpu_temp(&data.samples);
    let avg_temp_val = avg_temp(&data.samples);
    let avg_power_val = avg_power(&data.samples);
    let battery = battery_range(&data.samples);
    let avg_fps_str = avg.map(format_fps_avg).unwrap_or_else(|| "Not reported".into());
    let temp_str = max_temp
        .map(|value| format!("{value:.1} °C"))
        .unwrap_or_else(|| "Not reported".into());
    let power_str = avg_power_val
        .map(|value| format!("{value:.2} W"))
        .unwrap_or_else(|| "Not reported".into());
    let battery_str = match battery {
        Some((start, end)) => format!("{start:.0}% → {end:.0}%"),
        None => "Not reported".into(),
    };
    let watt_per_fps = match (avg_power_val, avg) {
        (Some(power), Some(fps)) if fps > 0.0 => format!("{:.3} W/fps", power / fps),
        _ => "—".into(),
    };
    let tiles = format!(
        r##"<div class="bench-metrics">{}{}{}{}{}{}</div>"##,
        metric_tile("Avg FPS", &avg_fps_str, ""),
        metric_tile("Peak temp", &temp_str, ""),
        metric_tile("Battery", &battery_str, ""),
        metric_tile("Avg power", &power_str, ""),
        metric_tile("Watt / FPS", &watt_per_fps, ""),
        metric_tile(
            "Avg temp",
            &avg_temp_val
                .map(|value| format!("{value:.1} °C"))
                .unwrap_or_else(|| "Not reported".into()),
            "",
        ),
    );
    let fps_latest = data
        .samples
        .iter()
        .rev()
        .find_map(|sample| sample.fps)
        .map(|value| format!("{value:.0} fps"))
        .unwrap_or_else(|| "n/a".into());
    let temp_latest = data
        .samples
        .iter()
        .rev()
        .find_map(|sample| sample.cpu_temp)
        .map(|value| format!("{value:.1} °C"))
        .unwrap_or_else(|| "n/a".into());
    let power_latest = data
        .samples
        .iter()
        .rev()
        .find_map(|sample| sample.power_w)
        .map(|value| format!("{value:.2} W"))
        .unwrap_or_else(|| "n/a".into());
    let battery_latest = data
        .samples
        .iter()
        .rev()
        .find_map(|sample| sample.bat_lvl)
        .map(|value| format!("{value:.0}%"))
        .unwrap_or_else(|| "n/a".into());

    let body = format!(
        r##"{tiles}
{}{}{}{}
<p class="bench-note">Charts are built from the recorder CSV for this session. Missing readings stay blank instead of being filled in.</p>"##,
        chart_card("FPS", &format!("latest {fps_latest}"), &data.samples, |s| s.fps, "timeline-line-fps"),
        chart_card("CPU temperature", &format!("latest {temp_latest}"), &data.samples, |s| s.cpu_temp, "timeline-line-temp"),
        chart_card("Battery level", &format!("latest {battery_latest}"), &data.samples, |s| s.bat_lvl, "timeline-line-battery"),
        chart_card("Power", &format!("latest {power_latest}"), &data.samples, |s| s.power_w, "timeline-line-power"),
    );
    dom::set_html("#timelineBody", &body);
    dom::set_text(
        "#timelineShareStatus",
        "Share a text report of this timeline with the session summary and key readings.",
    );
}

/// Builds the plain-text timeline report shared through Android's share sheet.
pub fn build_timeline_report(data: &TimelineData) -> String {
    let avg = avg_fps(&data.samples);
    let max_temp = max_cpu_temp(&data.samples);
    let avg_temp_val = avg_temp(&data.samples);
    let avg_power_val = avg_power(&data.samples);
    let battery = battery_range(&data.samples);
    let mut out = String::new();
    out.push_str("Stellarium session timeline report\n");
    out.push_str(&format!("Recording: {}\n", data.name));
    if !data.pkg.trim().is_empty() {
        out.push_str(&format!("Game: {}\n", data.pkg));
    }
    if !data.profile.trim().is_empty() {
        out.push_str(&format!("Profile: {}\n", data.profile));
    }
    out.push_str(&format!("Duration: {}\n", format_duration(data.duration)));
    out.push_str(&format!(
        "Avg FPS: {}\n",
        avg.map(format_fps_avg).unwrap_or_else(|| "Not reported".into())
    ));
    out.push_str(&format!(
        "Max CPU temp: {}\n",
        max_temp
            .map(|value| format!("{value:.1} °C"))
            .unwrap_or_else(|| "Not reported".into())
    ));
    out.push_str(&format!(
        "Avg CPU temp: {}\n",
        avg_temp_val
            .map(|value| format!("{value:.1} °C"))
            .unwrap_or_else(|| "Not reported".into())
    ));
    match battery {
        Some((start, end)) => out.push_str(&format!("Battery: {start:.0}% -> {end:.0}%\n")),
        None => out.push_str("Battery: Not reported\n"),
    }
    out.push_str(&format!(
        "Avg power: {}\n",
        avg_power_val
            .map(|value| format!("{value:.2} W"))
            .unwrap_or_else(|| "Not reported".into())
    ));
    if let Some(result) = analyze_soak(&data.name, &data.samples) {
        out.push_str(&format!(
            "Drop episodes: {} · Stability score: {}/100 (grade {})\n",
            result.throttle_events, result.score, result.grade
        ));
    }
    out.push_str("\nSamples (t seconds, fps, cpu temp, battery %, power W):\n");
    let step = ((data.samples.len() as f64) / 120.0).ceil().max(1.0) as usize;
    for (index, sample) in data.samples.iter().enumerate() {
        if index % step != 0 && index + 1 != data.samples.len() {
            continue;
        }
        out.push_str(&format!(
            "t={:.0}s fps={} cpu={} bat={} power={}\n",
            sample.t,
            sample.fps.map(|v| format!("{v:.0}")).unwrap_or_else(|| "-".into()),
            sample.cpu_temp.map(|v| format!("{v:.1}")).unwrap_or_else(|| "-".into()),
            sample.bat_lvl.map(|v| format!("{v:.0}")).unwrap_or_else(|| "-".into()),
            sample.power_w.map(|v| format!("{v:.2}")).unwrap_or_else(|| "-".into()),
        ));
    }
    out
}

pub fn share_timeline(state: &mut App) {
    let Some(data) = &state.bench_timeline else {
        state.toast("Open a recording timeline first", "alert");
        return;
    };
    let title = if data.pkg.trim().is_empty() {
        data.name.clone()
    } else {
        format!("Stellarium timeline · {}", data.pkg)
    };
    let report = build_timeline_report(data);
    match host::share_timeline_report(&title, &report) {
        Some(value) if value.get("ok").and_then(serde_json::Value::as_bool) == Some(true) => {
            let path = value
                .get("path")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("Download");
            state.toast(&format!("Timeline report saved to {path}"), "share");
            dom::set_text("#timelineShareStatus", &format!("Saved to {path} · share sheet opened"));
        }
        Some(value) => {
            let error = value
                .get("error")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("Could not share the timeline report");
            state.toast(error, "alert");
            dom::set_text("#timelineShareStatus", error);
        }
        None => {
            state.toast("Timeline sharing requires the Android app with root access", "alert");
        }
    }
}

/* ------------------------------------------------------------------ */
/* Soak actions + sync tick                                           */
/* ------------------------------------------------------------------ */

pub fn start_soak(state: &mut App, minutes: u32) {
    start_timed_recording(state, minutes.clamp(10, 30), false);
}

fn start_timed_recording(state: &mut App, minutes: u32, autotune: bool) {
    if state.bench_soak_started > 0 {
        state.toast("A timed recording is already running", "timer");
        return;
    }
    if !state.host.connected || !state.recorder.available {
        state.toast("Recorder is unavailable — root access and the AZenith daemon are required", "alert");
        return;
    }
    if state.recorder.state != "idle" {
        state.toast("Recorder is not idle; stop the current recording first", "alert");
        return;
    }
    if !host::record_command("start") {
        state.toast("Could not reach the AZenith recorder", "alert");
        return;
    }
    state.bench_soak_started = now_secs();
    state.bench_soak_target_mins = minutes;
    state.bench_soak_saw_recording = false;
    state.bench_soak_result = None;
    state.autotune_pending = autotune;
    state.autotune_plan = None;
    let kind = if autotune { "Auto-tune test" } else { "Soak test" };
    state.toast(
        &format!("{kind} started · {minutes} min. Keep the game open."),
        "timer",
    );
    state.render_session_history();
}

pub fn stop_soak(state: &mut App) {
    if state.bench_soak_started == 0 {
        return;
    }
    state.autotune_pending = false;
    state.bench_soak_started = 0;
    let was_recording = state.bench_soak_saw_recording
        || state.recorder.state == "recording"
        || !state.recorder.active_file.is_empty();
    state.bench_soak_saw_recording = false;
    let _ = host::record_command("stop");
    if was_recording {
        state.toast("Soak test stopped · recording saved", "check");
        schedule_latest_soak_analysis(true);
    } else {
        state.toast("Soak test cancelled", "x");
    }
    state.render_session_history();
}

pub fn analyze_latest_soak(state: &mut App, announce: bool) {
    let mut recordings: Vec<&RecorderRecording> = state
        .recorder
        .recordings
        .iter()
        .filter(|recording| recording.csv)
        .collect();
    recordings.sort_by(|a, b| b.start.cmp(&a.start).then_with(|| a.name.cmp(&b.name)));
    let Some(recording) = recordings.first().copied() else {
        if announce {
            state.toast("No recorder CSV available to analyse", "alert");
        }
        return;
    };
    let name = recording.name.clone();
    let raw = host::recorder_csv(&name);
    let samples = parse_recorder_csv(&raw);
    match analyze_soak(&name, &samples) {
        Some(result) => {
            if announce {
                let word = if result.provisional {
                    " (short session, provisional)"
                } else {
                    ""
                };
                state.toast(
                    &format!("Soak score {}/100 · grade {}{word}", result.score, result.grade),
                    "gauge",
                );
            }
            state.bench_soak_result = Some(result);
            if state.autotune_pending {
                state.autotune_pending = false;
                let plan = build_autotune_plan(state);
                state.autotune_plan = Some(plan);
                state.toast("Auto-tune plan is ready", "sparkles");
            }
        }
        None => {
            if announce {
                state.toast("Recording CSV has no usable FPS readings", "alert");
            }
        }
    }
    state.render_session_history();
}

fn schedule_latest_soak_analysis(announce: bool) {
    Timeout::new(2200, move || {
        crate::with_app_mut(|app| {
            app.refresh_recorder();
            analyze_latest_soak(app, announce);
        });
    })
    .forget();
}

/// Called from every live snapshot while the app is open. Stops the recorder
/// once the soak target is reached and schedules analysis of the new CSV.
pub fn step_soak(state: &mut App) {
    if state.bench_soak_started == 0 {
        return;
    }
    if state.recorder.state == "recording" || !state.recorder.active_file.is_empty() {
        state.bench_soak_saw_recording = true;
    }
    let target_secs = (state.bench_soak_target_mins.max(1) as u64) * 60;
    let now = now_secs();
    if now < state.bench_soak_started.saturating_add(target_secs) {
        return;
    }
    let was_recording = state.bench_soak_saw_recording;
    state.bench_soak_started = 0;
    state.bench_soak_saw_recording = false;
    let _ = host::record_command("stop");
    if was_recording {
        state.toast("Soak test complete · analysing recording…", "check");
        schedule_latest_soak_analysis(true);
    } else {
        state.toast(
            "Soak test ended without a recording — start it while a game is in the foreground",
            "alert",
        );
    }
    state.render_session_history();
}

#[derive(Clone, Debug, PartialEq)]
pub struct AutotuneStep {
    pub key: &'static str,
    pub value: String,
    pub kind: &'static str,
    pub title: String,
    pub detail: String,
}

pub fn autotune_set(state: &mut App, field: &str, value: u32) {
    match field {
        "fps" => state.autotune_target_fps = value.clamp(30, 240),
        "temp" => state.autotune_target_temp = value.clamp(30, 90),
        "bat" => state.autotune_target_bat = value.clamp(1, 60),
        _ => return,
    }
    state.autotune_plan = None;
    state.render_session_history();
}

pub fn autotune_build_plan(state: &mut App) {
    let plan = build_autotune_plan(state);
    state.autotune_plan = Some(plan);
    state.toast("Auto-tune plan built from session history", "sparkles");
    state.render_session_history();
}

pub fn autotune_start_test(state: &mut App) {
    start_timed_recording(state, 3, true);
}

pub fn autotune_apply(state: &mut App) {
    let Some(plan) = state.autotune_plan.clone() else {
        state.toast("Build a plan first", "info");
        return;
    };
    if plan.is_empty() {
        state.toast("No changes to apply", "check");
        return;
    }
    if !state.host.connected {
        state.toast("Connect to the AZenith daemon first", "alert");
        return;
    }
    let mut applied = 0usize;
    for step in &plan {
        let ok = match step.kind {
            "bool" => host::set_config_bool(step.key, step.value == "true"),
            "int" => match step.value.parse::<i64>() {
                Ok(number) => host::set_config_int(step.key, number),
                Err(_) => false,
            },
            _ => host::set_config(step.key, &step.value),
        };
        if ok {
            applied += 1;
        }
    }
    state.toast(
        &format!("Applied {applied} of {} auto-tune setting(s)", plan.len()),
        if applied > 0 { "check" } else { "alert" },
    );
    state.autotune_plan = None;
    state.render_session_history();
}

pub fn build_autotune_plan(state: &App) -> Vec<AutotuneStep> {
    let mut recent: Vec<&SessionRecord> = state.host.sessions.iter().collect();
    recent.sort_by(|a, b| b.started.cmp(&a.started));
    recent.truncate(12);
    if recent.is_empty() {
        return Vec::new();
    }
    let target_fps = state.autotune_target_fps as f64;
    let target_temp = state.autotune_target_temp as f64;
    let target_bat = state.autotune_target_bat as i64;
    let mut steps: Vec<AutotuneStep> = Vec::new();
    let mut push = |key: &'static str, value: &str, kind: &'static str, title: &str, detail: String| {
        if !steps.iter().any(|s| s.key == key) {
            steps.push(AutotuneStep { key, value: value.to_string(), kind, title: title.to_string(), detail });
        }
    };
    let temps: Vec<f64> = recent.iter().filter_map(|r| peak_temp_c(r)).collect();
    let peak_temp = temps.iter().copied().fold(None, |acc: Option<f64>, v| Some(acc.map_or(v, |a| a.max(v))));
    if let Some(peak) = peak_temp {
        if peak > target_temp {
            push("thermal_guard", "true", "bool", "Enable Thermal guard", format!("Peak temperature {peak:.1} °C is above your {target_temp:.0} °C target; the guard steps the profile down before it overheats."));
            push("thermal_guard_temp", &format!("{target_temp:.0}"), "int", &format!("Set Thermal guard to {target_temp:.0} °C"), "The daemon uses this threshold on its next sensor sample while a game is running.".into());
        }
    }
    let rates: Vec<f64> = recent.iter().filter_map(|r| battery_per_hour(r)).collect();
    let avg_rate = rates.iter().copied().sum::<f64>() / rates.len().max(1) as f64;
    let worst_drop = recent.iter().filter_map(|r| session_battery_drop(r)).max().unwrap_or(0);
    if !rates.is_empty() && (avg_rate >= 18.0 || worst_drop >= 15) {
        push("thermal_guard_battery", &format!("{target_bat}"), "int", &format!("Set battery limit to {target_bat}%"), format!("Average drain was {avg_rate:.0}%/hour (worst drop {worst_drop}%)."));
    }
    let fps: Vec<f64> = recent.iter().filter_map(|r| avg_fps_value(r)).collect();
    let avg_fps = if fps.is_empty() { None } else { Some(fps.iter().sum::<f64>() / fps.len() as f64) };
    let jank_values: Vec<f64> = recent.iter().filter_map(|r| jank_per_min(r)).collect();
    let worst_jank = jank_values.iter().copied().fold(0.0f64, f64::max);
    if let Some(avg) = avg_fps {
        if avg < target_fps * 0.95 || worst_jank > 20.0 {
            if peak_temp.is_none_or(|peak| peak <= target_temp) {
                push("gpu_cap", "Disabled", "str", "Remove the GPU frequency cap", format!("Average FPS was {:.0} against your {:.0} FPS target while temperature stayed within budget.", avg, target_fps));
            } else {
                push("sustained_gaming", "true", "bool", "Enable Sustained Gaming", format!("Average FPS was {:.0} with peaks above your temperature target; step clocks down instead of capping GPU outright.", avg));
            }
        }
    }
    let no_boost = recent.iter().all(|r| r.boost_secs == 0);
    if no_boost && worst_jank > 5.0 {
        push("launch_boost_duration", "15", "int", "Set launch boost to 15 s", "Sessions showed no launch boost while frame pacing dipped; a short boost smooths the opening minute.".into());
    }
    steps
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(t: f64, fps: Option<f64>, temp: Option<f64>) -> TimelineSample {
        TimelineSample {
            t,
            fps,
            cpu_temp: temp,
            ..Default::default()
        }
    }

    #[test]
    fn parses_recorder_csv_by_header_name() {
        let csv = "t,fps,refresh_hz,ft_avg,ft_max,cpu_temp,bat_temp,gpu_freq,gpu_load,cpu_freq_l,cpu_freq_m,cpu_freq_b,cpu_load,ma,mv,bat_lvl\n0,60,120,-1,-1,41.2,-1,-1,-1,-1,-1,-1,-1,500,4000,80\n1,-1,120,-1,-1,-1,-1,-1,-1,-1,-1,-1,-1,-1,-1,-1\n";
        let samples = parse_recorder_csv(csv);
        assert_eq!(samples.len(), 2);
        assert_eq!(samples[0].fps, Some(60.0));
        assert_eq!(samples[0].cpu_temp, Some(41.2));
        assert_eq!(samples[0].power_w, Some(2.0));
        assert_eq!(samples[0].bat_lvl, Some(80.0));
        assert_eq!(samples[1].fps, None);
    }

    #[test]
    fn soak_score_penalises_drop_and_heat() {
        let mut samples = Vec::new();
        for t in 0..60 {
            let fps = if (20..24).contains(&t) { 25.0 } else { 60.0 };
            let temp = if t > 10 { 47.0 } else { 40.0 };
            samples.push(sample(t as f64, Some(fps), Some(temp)));
        }
        let result = analyze_soak("test.csv", &samples).expect("result");
        assert_eq!(result.throttle_events, 1);
        assert_eq!(result.max_temp, 47.0);
        assert!(result.score < 100);
        assert!(result.provisional);
    }

    #[test]
    fn empty_csv_is_empty() {
        assert!(parse_recorder_csv("").is_empty());
        assert!(parse_recorder_csv("not,a,csv").is_empty());
    }
}
