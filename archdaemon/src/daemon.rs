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

//! Main daemon loop.

use crate::sysprop::set;
use crate::fileops;use crate::bypass::{handle_auto_cutoff, handle_dynamic_bypass};
use crate::config::resolution::{
    apply_resolution_target, probe_game_capability, restore_resolution_target,
};
use crate::config::rendering::apply_smart_renderer;
use crate::core::{
    DaemonContext, ProfileMode,
    DAEMON_MODES, JAVA_LOCK_PIPE_WRITE, JAVA_LOCK_PIPE_READ,
};
use crate::ipc::{process_inotify_events, setup_inotify_watchers};
use crate::{log_debug, log_error, log_fatal, log_info, log_warn};
use crate::module::{check_module_version, is_kanged, runthermalcore, update_module_description};
use crate::monitor::{read_app_status, reload_gamelist_cache};
use crate::config::state::{restore_daemon_state, save_daemon_state};
use crate::profile::{
    apply_balanced_profile, apply_eco_profile, apply_guard_profile, apply_per_app_hardware,
    apply_performance_profile_inner, apply_per_app_overrides, apply_ue4_affinity,
    get_low_power_state, get_screenstate, load_game_config_for_pkg, profile_mode_name,
    restore_per_app_overrides, run_profiler, show_sidepanel, update_game_info,
};
use crate::proc::{get_pids_of, set_priority, setspid};
use crate::shell::systemv;
use crate::startup::{
    init_daemon_context, load_initial_config_files, validateprop, wait_for_java_companion,
};
use crate::util::{checkstate, notify, sighandler};
use crate::{IS_DEFAULT, IS_FALSE, IS_TRUE};

use std::os::raw::c_int;
use std::thread;
use std::time::Duration;

// ---------------------------------------------------------------------------
// main_daemon
// ---------------------------------------------------------------------------
/// Battery Saver flips around the 15% mark while charging. Keep the original
/// debounce so a transient Android power-state read cannot force Eco/Balanced.
const LOW_POWER_DEBOUNCE_MS: u64 = 10_000;

fn update_low_power_debounce(ctx: &mut DaemonContext) {
    let raw = get_low_power_state(&ctx.current_system_cache);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    if raw != ctx.low_power_raw {
        ctx.low_power_raw = raw;
        ctx.low_power_changed_ms = now;
    }
    if now.saturating_sub(ctx.low_power_changed_ms) >= LOW_POWER_DEBOUNCE_MS {
        ctx.low_power_active = raw;
    }
}

pub fn main_daemon() -> c_int {
    crate::startup::verify_system_integrity();

    // Daemonize
    unsafe {
        if libc::daemon(0, 0) != 0 {
            log_fatal!("daemon", "daemonize failed errno={}", std::io::Error::last_os_error());
            set("sys.azenith.service", "");
            set("sys.azenith.state", "stopped");
            return 1;
        }
    }

    // Signal handlers
    unsafe {
        libc::signal(libc::SIGINT, sighandler as *const () as usize);
        libc::signal(libc::SIGTERM, sighandler as *const () as usize);
    }

    let mut ctx = DaemonContext::new();
    init_daemon_context(&mut ctx);
    restore_daemon_state(&mut ctx);
    probe_game_capability();

    // A previous run may have been killed between switching a charge node ON
    // and restoring it. Clear that before anything else touches bypass state.
    crate::bypass::replay_pending_restore();
    // Auto cut-off leaves the charger disabled while it holds the node; make
    // sure a fresh daemon starts from a normal charging state.
    crate::bypass::restore_auto_cutoff();
    // A previous run may have been killed while apps were frozen; resume them.
    let resumed = crate::freezer::restore_frozen_from_file();
    if resumed > 0 {
        log_info!("freezer", "startup resumed stale frozen apps count={}", resumed);
    }

    ctx.recorder.recover(&ctx);
    let mut summary = crate::session_summary::SessionSummary::new();
    let mut last_health_mark = std::time::Instant::now();
    wait_for_java_companion(&mut ctx);

    // Java lock pipe
    let mut java_lock_pipe: [i32; 2] = [-1, -1];
    unsafe {
        if libc::pipe(java_lock_pipe.as_mut_ptr()) != 0 {
            log_error!("daemon", "java lock pipe create failed errno={}", std::io::Error::last_os_error());
        } else {
            JAVA_LOCK_PIPE_WRITE
                .get()
                .unwrap()
                .store(java_lock_pipe[1], std::sync::atomic::Ordering::Relaxed);
            JAVA_LOCK_PIPE_READ
                .get()
                .unwrap()
                .store(java_lock_pipe[0], std::sync::atomic::Ordering::Relaxed);

            let lock_path = ctx.java_lock_path.clone();
            let pipe_write = java_lock_pipe[1];
            thread::spawn(move || {
                java_lock_watcher(lock_path, pipe_write);
            });
        }
    }

    // Read initial app status cache
    log_debug!("apploader", "reading initial app status cache");
    read_app_status(&mut ctx.current_system_cache);
    reload_gamelist_cache(&mut ctx);
    log_info!("apploader", "gamelist cache primed count={}", crate::core::game_cache_count());

    // Initiate PID
    log_info!("daemon", "daemon started pid={}", std::process::id());
    set("persist.sys.rynx.learning_enabled", "true");
    set("persist.sys.rynx.thermalcore-bigdata.path", "/data/adb/.config/AZenith/debug");
    set("sys.azenith.state", "running");
    notify("Initializing...", "Starting AZenith service...", false, 0, None);
    setspid();

    // Migrate legacy persist.sys.azenith* props and files to config.json once,
    // then load initial config into ctx.config.
    validateprop();
    load_initial_config_files(&mut ctx);
    crate::automation::load_initial(&mut ctx);

    // Read AI state (fall back to ctx.config.auto_mode when the modes file is
    // missing or empty).
    let mut ai_state_loaded = false;
    if let Ok(fp) = std::fs::File::open(DAEMON_MODES) {
        use std::io::BufRead;
        if let Some(line) = std::io::BufReader::new(fp).lines().next() {
            if let Ok(s) = line {
                let trimmed = s.trim().to_string();
                if !trimmed.is_empty() {
                    let bytes = trimmed.as_bytes();
                    let n = bytes.len().min(ctx.prev_ai_state.len() - 1);
                    ctx.prev_ai_state[..n].copy_from_slice(&bytes[..n]);
                    ctx.prev_ai_state[n] = 0;
                    ai_state_loaded = true;
                }
            }
        }
    }
    if !ai_state_loaded {
        let ai_str = if ctx.config.auto_mode { "1" } else { "0" };
        let bytes = ai_str.as_bytes();
        let n = bytes.len().min(ctx.prev_ai_state.len() - 1);
        ctx.prev_ai_state[..n].copy_from_slice(&bytes[..n]);
        ctx.prev_ai_state[n] = 0;
    }

    // Setup inotify watchers
    let inotify_fd = setup_inotify_watchers();

    checkstate();
    is_kanged();
    check_module_version();
    log_debug!("integrity", "module integrity passed");

    log_info!("daemon", "daemon ready pid={} mode={} profile={}", std::process::id(),
        if ctx.prev_ai_state_str() == "0" { "manual" } else { "auto" },
        profile_mode_name(ctx.profile.cur_mode));
    ctx.need_profile_checkup = true;
    let mut need_loop = true;
    runthermalcore();
    run_profiler(0, &ctx); // PERFCOMMON
    // Drop launch-boost markers left by an unclean shutdown; the fresh
    // PerfCommon profile above already reset the clock/IO values.
    let _ = systemv("sys.azenith-profilesettings LaunchBoost off");
    let _ = systemv("sys.azenith-profilesettings LaunchMemIo off");
    update_game_info(&ctx);
    update_module_description(std::process::id() as i32);
    fileops::remove_file_best_effort("/dev/.azenithSingleInstance");

    /* Main Daemon Loop */
    loop {
        // Once the daemon has been stable for a minute, snapshot the config as
        // last-known-good and clear the startup attempt counter so the next
        // crash loop can roll back to this state instead of a broken config.
        if last_health_mark.elapsed() >= Duration::from_secs(60) {
            if archconfig::mark_healthy() {
                log_debug!("safety", "last-known-good config snapshot updated");
            }
            last_health_mark = std::time::Instant::now();
        }
        let mut poll_timeout = -1i32;
        if need_loop {
            poll_timeout = 0;
        } else if ctx.power.grace_period_active {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs_f64();
            let elapsed = now - ctx.power.screen_off_timer as f64;
            if elapsed < 10.0 {
                poll_timeout = ((10.0 - elapsed) * 1000.0) as i32;
            } else {
                poll_timeout = 0;
            }
        } else if ctx.power.fg_away_active && ctx.game.gamestart.is_some() {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs_f64();
            let elapsed = now - ctx.power.fg_away_timer as f64;
            if elapsed < 30.0 {
                poll_timeout = ((30.0 - elapsed) * 1000.0) as i32;
            } else {
                poll_timeout = 0;
            }
        } else if ctx.power.fg_away_active && ctx.game.gamestart.is_none() {
            ctx.power.fg_away_active = false;
            ctx.power.fg_away_timer = 0;
        }

        // Recorder sampling: wake exactly at the next sample deadline. A
        // fixed 1000 ms poll plus loop work drifts ~10 ms/tick and every
        // ~95 ticks tick() has to write two rows from one snapshot.
        if let Some(ms) = ctx.recorder.ms_until_next_tick() {
            if poll_timeout < 0 || poll_timeout > ms {
                poll_timeout = ms;
            }
        }
        // The session summary samples once per second while a game is open.
        // Start it promptly even before the first boost/profile work settles.
        if let Some(ms) = summary.ms_until_next_sample() {
            if poll_timeout < 0 || poll_timeout > ms {
                poll_timeout = ms;
            }
        } else if (ctx.config.session_summary || ctx.config.auto_record)
            && ctx.game.gamestart.is_some()
            && (poll_timeout < 0 || poll_timeout > 1000)
        {
            poll_timeout = 1000;
        }
        // Wake when the launch boost window ends so clock caps are restored
        // promptly, even without an inotify event.
        if let Some(ms) = crate::boost::poll_timeout_ms(&ctx) {
            if poll_timeout < 0 || poll_timeout > ms {
                poll_timeout = ms;
            }
        }
        // Wake at the next automation minute boundary, or every two seconds
        // while sensor/screen/game rules are armed.
        if let Some(ms) = ctx.automation.poll_timeout_ms() {
            if poll_timeout < 0 || poll_timeout > ms {
                poll_timeout = ms;
            }
        }
        // Upper bound of the idle poll interval (poll would otherwise block
        // forever and delay the SIGTERM/SIGINT finalize until the next
        // inotify event).
        if !need_loop && (poll_timeout < 0 || poll_timeout > 5000) {
            poll_timeout = 5000;
        }
        // Wake exactly when the pending Battery Saver debounce expires so the
        // Eco <-> Balanced switch never waits for an unrelated inotify event.
        if ctx.low_power_raw != ctx.low_power_active {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);
            let elapsed = now.saturating_sub(ctx.low_power_changed_ms);
            let remaining = LOW_POWER_DEBOUNCE_MS.saturating_sub(elapsed).max(1) as i32;
            if poll_timeout < 0 || poll_timeout > remaining {
                poll_timeout = remaining;
            }
        }

        let should_exit = process_inotify_events(inotify_fd, &mut ctx, poll_timeout);
        need_loop = false;

        log_debug!("daemon", "tick focused={} screen={} mode={} game={} need_checkup={} poll_timeout={}",
            ctx.current_system_cache.focused_app_str(),
            ctx.display.prev_screen_state,
            profile_mode_name(ctx.profile.cur_mode),
            ctx.game.gamestart.as_deref().unwrap_or("-"),
            ctx.need_profile_checkup,
            poll_timeout
        );

        if crate::core::java_daemon_died() {
            log_fatal!("daemon", "java companion lock released, stopping daemon");
            crate::recorder::finalize_ctx(&mut ctx, crate::recorder::StopReason::DaemonStop);
            notify("Daemon Error", "Java companion daemon crashed. Stopping AZenith.", false, 0, None);
            set("sys.azenith.service", "");
            set("sys.azenith.state", "stopped");
            break;
        }

        if should_exit {
            crate::recorder::finalize_ctx(&mut ctx, crate::recorder::StopReason::DaemonStop);
            break;
        }

        if crate::util::exit_signal() {
            log_info!("daemon", "shutdown signal received, finalizing recorder");
            crate::recorder::finalize_ctx(&mut ctx, crate::recorder::StopReason::DaemonStop);
            break;
        }

        // Battery telemetry, charging log/health and alerts (throttled).
        crate::battery::tick(&ctx);
        crate::backup::tick();

        // Recorder sampling tick: runs before any `continue` path below so
        // profile logic can never starve it. Flushes/stops are driven from
        // here; sampling cadence comes from the 1s poll cap while active.
        crate::recorder::tick_ctx(&mut ctx);
        crate::recorder::tick_auto_record_ctx(&mut ctx);
        crate::freezer::tick(&ctx);

        // Session summary runs before any `continue` path as well, so the
        // notification is emitted even when the game closes inside a branch
        // that would otherwise skip the rest of the loop.
        summary.tick(&ctx, ctx.recorder.is_active());

        let real_screen_state = get_screenstate(&ctx.current_system_cache);

        // Re-apply the frequency balance only when its inputs change, never on
        // a steady-state tick. `systemv()` forks a shell (fork + execle +
        // waitpid), so the old Balanced/Eco branch spawned one every loop
        // iteration. Profile application already honours the current limiter,
        // so a standalone re-balance is only needed on a transition.
        let freqoffset = ctx.config_freqoffset_str();
        let balance_sig = format!(
            "{}|{}|{}",
            freqoffset,
            real_screen_state as u8,
            ctx.profile.cur_mode as i32,
        );
        if balance_sig != ctx.last_balance_sig {
            let in_balance_or_eco = real_screen_state
                && (ctx.profile.cur_mode == ProfileMode::BalancedProfile
                    || ctx.profile.cur_mode == ProfileMode::EcoMode);
            let should_apply = if freqoffset == "Disabled" {
                // Preserve the original transition-only semantics here, gated
                // to Balanced/Eco so toggling freqoffset to Disabled mid-game
                // or on initial startup never clobbers Performance freq locks.
                in_balance_or_eco
                    && ctx.last_freqoffset_str() != "Disabled"
                    && ctx.last_freqoffset_str() != "Initial"
            } else {
                in_balance_or_eco
            };
            if should_apply {
                systemv("sys.azenith-profilesettings applyfreqbalance");
            }
            ctx.last_balance_sig = balance_sig;
        }
        // strcpy(ctx.last_freqoffset, ctx.config_freqoffset)
        let freq = ctx.config_freqoffset_str().to_string();
        let bytes = freq.as_bytes();
        let n = bytes.len().min(ctx.last_freqoffset.len() - 1);
        ctx.last_freqoffset[..n].copy_from_slice(&bytes[..n]);
        ctx.last_freqoffset[n] = 0;

        handle_dynamic_bypass(&mut ctx);
        handle_auto_cutoff(&mut ctx);

        // Manual mode (AIenabled == "0" / current_modes == "0"): keep the
        // loop running so games are still detected and gameinfo stays
        // current, but skip automatic profile application below.
        let is_manual_mode = ctx.prev_ai_state_str() == "0";

        // Automatic thermal/battery guard. It only acts inside a running game
        // and only when auto mode owns the profile, so a manual selection is
        // never overridden. Trip applies Balanced; release lets the game block
        // below restore Performance.
        match crate::guard::evaluate(&mut ctx) {
            crate::guard::GuardAction::Trip(reason) => {
                log_info!(
                    "guard",
                    "trip reason={} temp={} battery={} charging={}",
                    reason,
                    ctx.guard.last_temp_c,
                    ctx.guard.last_battery,
                    ctx.guard.last_charging
                );
                apply_guard_profile(&mut ctx, reason);
            }
            crate::guard::GuardAction::Release => {
                log_info!(
                    "guard",
                    "release temp={} battery={} action=restore_performance",
                    ctx.guard.last_temp_c,
                    ctx.guard.last_battery
                );
                ctx.need_profile_checkup = true;
            }
            crate::guard::GuardAction::SessionEnded => {
                log_info!(
                    "guard",
                    "session ended while tripped action=restore_per_app_overrides"
                );
                restore_per_app_overrides(&mut ctx);
            }
            crate::guard::GuardAction::None => {}
        }

        // End the launch boost early if the guard tripped, the game ended, or
        // the user left Auto Mode; otherwise it expires on its own deadline.
        crate::boost::tick(&mut ctx);

        if ctx.need_profile_checkup {
            let now_ms = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);
            let in_prelaunch_grace = now_ms < ctx.game.prelaunch_until_ms;
            let prelaunched_pkg = ctx.game.prelaunched_pkg.clone();
            let opts = &mut ctx.opts;
            let cache = &ctx.current_system_cache;
            if let Some(current_focused_game) = crate::profile::get_gamestart_with_prelaunch(
                opts,
                cache,
                prelaunched_pkg.as_deref(),
            ) {
                if ctx.game.gamestart.as_deref() == Some(&current_focused_game) {
                    if !ctx.current_system_cache.app_name_str().is_empty() {
                        ctx.game.active_app_name = Some(ctx.current_system_cache.app_name_str().to_string());
                    }
                    ctx.need_profile_checkup = false;
                } else {
                    let old_gs = ctx.game.gamestart.clone();
                    if let Some(gs) = old_gs.as_deref() {
                        if ctx.render.resolution_applied {
                            restore_resolution_target(&mut ctx, gs);
                        }
                    }
                    ctx.game.gamestart = Some(current_focused_game.clone());
                    ctx.game.active_app_name = Some(ctx.current_system_cache.app_name_str().to_string());
                    ctx.game.prelaunch_until_ms = 0;
                    log_info!("profile", "game detected pkg={} name={}",
                        ctx.game.gamestart.as_deref().unwrap_or(""),
                        ctx.game.active_app_name.as_deref().unwrap_or("unknown")
                    );
                    ctx.game.game_pids = [0; crate::core::MAX_GAME_PIDS];
                    ctx.game.game_pid_count = 0;
                    ctx.pid_retries = 0;
                    ctx.render.has_applied_renderer = false;
                    ctx.render.manual_sidepanel_shown = false;
                    ctx.need_profile_checkup = true;
                    handle_dynamic_bypass(&mut ctx);
                    handle_auto_cutoff(&mut ctx);
                    update_game_info(&ctx);
                }
            } else if in_prelaunch_grace {
                // GameSpace prelaunch is still transitioning into `am start`; keep
                // the pre-applied game state intact until the game window focuses.
                ctx.need_profile_checkup = false;
            } else if is_manual_mode || (ctx.profile.cur_mode != ProfileMode::BalancedProfile && ctx.profile.cur_mode != ProfileMode::EcoMode) {
                ctx.need_profile_checkup = false;
            }
        }

        // No active game: a pending hardware re-apply has nothing to target.
        if ctx.need_hardware_reapply && ctx.game.gamestart.is_none() {
            ctx.need_hardware_reapply = false;
        }

        // Daemon-side automation runs here, after game detection so start/stop
        // transitions are current, and before the automatic profile branches so
        // a rule-selected profile wins for this tick (it switches to manual mode).
        crate::automation::tick(&mut ctx);
        // A rule firing may have switched Auto Mode off and changed the
        // profile; refresh the manual-mode flag for the branches below.
        let is_manual_mode = ctx.prev_ai_state_str() == "0";

        let mut effective_screen_state: i32 = if real_screen_state { 1 } else { 0 };
        // Handle initial -1 (unknown) as different from any state
        let prev_is_on = ctx.display.prev_screen_state == 1;
        let prev_is_off = ctx.display.prev_screen_state == 0;
        let state_changed = (real_screen_state && !prev_is_on) || (!real_screen_state && !prev_is_off);
        if state_changed {
            log_info!("power", "screen state changed from={} to={}",
                if ctx.display.prev_screen_state == 1 { "on" } else if ctx.display.prev_screen_state == 0 { "off" } else { "unknown" },
                if real_screen_state { "on" } else { "off" }
            );
            if !real_screen_state {
                if ctx.profile.cur_mode == ProfileMode::PerformanceProfile {
                    ctx.power.screen_off_timer = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_secs() as i64;
                    ctx.power.grace_period_active = true;
                    log_info!("power", "grace period started timeout=10s keep_mode={}", profile_mode_name(ctx.profile.cur_mode));
                }
            } else {
                if ctx.power.grace_period_active {
                    log_info!("power", "grace period aborted action=keep_performance");
                    ctx.power.grace_period_active = false;
                }
                ctx.power.screen_off_timer = 0;
            }
            ctx.display.prev_screen_state = if real_screen_state { 1 } else { 0 };
        }

        if ctx.power.grace_period_active {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs() as i64;
            if now - ctx.power.screen_off_timer < 10 {
                effective_screen_state = 1;
            } else {
                log_info!("power", "grace period expired action={}",
                    if is_manual_mode { "released_active_game" } else { "drop_performance" });
                ctx.power.grace_period_active = false;
                ctx.power.screen_off_timer = 0;
                effective_screen_state = 0;
                ctx.need_profile_checkup = true;
            }
        }

        let gs_clone = ctx.game.gamestart.clone();
        if let Some(gs) = gs_clone.as_deref() {
            if ctx.profile.cur_mode == ProfileMode::PerformanceProfile {
                let dropforeground_enabled = ctx.config.drop_foreground;

                if dropforeground_enabled {
                    let is_focused = ctx.current_system_cache.focused_app_str() == gs;
                    if !is_focused {
                        if !ctx.power.fg_away_active {
                            ctx.power.fg_away_timer = std::time::SystemTime::now()
                                .duration_since(std::time::UNIX_EPOCH)
                                .unwrap_or_default()
                                .as_secs() as i64;
                            ctx.power.fg_away_active = true;
                            log_debug!("profile", "game left foreground pkg={} action=grace_start timeout=30s", gs);
                        } else {
                            let now = std::time::SystemTime::now()
                                .duration_since(std::time::UNIX_EPOCH)
                                .unwrap_or_default()
                                .as_secs() as i64;
                            if now - ctx.power.fg_away_timer >= 30 {
                                log_info!("profile", "foreground grace expired pkg={} action={}",
                                    ctx.game.active_app_name.as_deref().unwrap_or(gs),
                                    if is_manual_mode { "released_active_game" } else { "drop_to_balanced" });
                                ctx.power.fg_away_active = false;
                                ctx.power.fg_away_timer = 0;
                                ctx.render.manual_sidepanel_shown = false;
                                restore_resolution_target(&mut ctx, gs);
                                ctx.game.gamestart = None;
                                ctx.game.active_app_name = None;
                                ctx.game.prelaunched_pkg = None;
                                ctx.game.prelaunch_until_ms = 0;
                                ctx.need_profile_checkup = true;
                                update_game_info(&ctx);
                            }
                        }
                    } else if ctx.power.fg_away_active {
                        ctx.power.fg_away_active = false;
                        ctx.power.fg_away_timer = 0;
                    }
                } else if ctx.power.fg_away_active {
                    ctx.power.fg_away_active = false;
                    ctx.power.fg_away_timer = 0;
                }
            }
        }

        update_low_power_debounce(&mut ctx);

        if ctx.is_initialize_complete
            && !is_manual_mode
            && ctx.profile.cur_mode != ProfileMode::PerformanceProfile
            && ctx.game.gamestart.is_none()
            && !ctx.need_profile_checkup
        {
            // Profile selection follows the current Battery Saver state.
            // The debounced value is reserved for noisy power-event handling;
            // using it here briefly reapplies Eco after Battery Saver is off.
            let is_low_power = ctx.low_power_raw;

            if is_low_power && ctx.profile.cur_mode != ProfileMode::EcoMode {
                apply_eco_profile(&mut ctx);
            } else if !is_low_power && ctx.profile.cur_mode == ProfileMode::EcoMode {
                apply_balanced_profile(&mut ctx);
            } else {
                continue;
            }
        }

        if ctx.is_initialize_complete
            && ctx.game.gamestart.is_some()
            && effective_screen_state != 0
        {
            let gs = ctx.game.gamestart.as_deref().unwrap().to_string();
            if !ctx.need_profile_checkup
                && ctx.profile.cur_mode == ProfileMode::PerformanceProfile
                && ctx.render.has_applied_renderer
                && ctx.game.game_pid_count > 0
            {
                // Mid-game override/config edits: reload the per-game config
                // from the refreshed applist cache and re-apply hardware
                // overrides before returning to the steady-state fast path.
                if ctx.need_hardware_reapply {
                    ctx.need_hardware_reapply = false;
                    load_game_config_for_pkg(&gs, &mut ctx.opts);
                    apply_per_app_hardware(&ctx);
                    log_info!("override", "hardware overrides re-applied mid-game pkg={}", gs);
                }
                // Keep re-pinning while the game runs: UE4 creates some
                // threads after startup and the vendor scheduler may reset
                // affinity. Throttled inside apply_ue4_affinity.
                apply_ue4_affinity(&ctx);
                continue;
            }

            if !ctx.render.has_applied_renderer {
                let mut renderer_changed = false;
                if !IS_DEFAULT!(ctx.opts_renderer()) {
                    let renderer = ctx.opts_renderer().to_string();
                    renderer_changed = apply_smart_renderer(
                        &renderer,
                        &mut ctx.profile.saved_renderer,
                        &mut ctx.profile.saved_sys_renderer,
                    );
                    if renderer_changed {
                        ctx.config.renderer = renderer;
                    }
                }

                let mut reso_changed = false;
                if !IS_DEFAULT!(ctx.opts_resolution_downscale()) {
                    let downscale = ctx.opts_resolution_downscale().to_string();
                    let fps = ctx.opts_resolution_fps().to_string();
                    reso_changed = apply_resolution_target(
                        &mut ctx,
                        &gs,
                        &downscale,
                        &fps,
                    );
                }

                if renderer_changed || reso_changed {
                    ctx.render.is_restarting_renderer = true;
                    restart_target_app_inner(&gs);
                    ctx.render.is_restarting_renderer = false;
                    ctx.game.game_pids = [0; crate::core::MAX_GAME_PIDS];
                    ctx.game.game_pid_count = 0;
                    ctx.pid_retries = 0;
                }

                ctx.render.has_applied_renderer = true;
            }

            if ctx.game.game_pid_count == 0 {
                let now_ms = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_millis() as u64)
                    .unwrap_or(0);
                if ctx.current_system_cache.focused_app_str() == &gs {
                    ctx.game.prelaunch_until_ms = 0;
                    if !ctx.current_system_cache.app_name_str().is_empty() {
                        ctx.game.active_app_name = Some(ctx.current_system_cache.app_name_str().to_string());
                    }
                    ctx.game.game_pid_count = get_pids_of(&gs, &mut ctx.game.game_pids, crate::core::MAX_GAME_PIDS as i32);
                } else if now_ms < ctx.game.prelaunch_until_ms {
                    // Still waiting for GameSpace `am start` to bring the prelaunched
                    // game into focus; do not consume pid_retries yet.
                    continue;
                }
                if ctx.game.game_pid_count == 0 {
                    if ctx.pid_retries < 5 {
                        ctx.pid_retries += 1;
                        log_warn!("profile", "game app={} not spawned yet retry={}/5",
                            ctx.game.active_app_name.as_deref().unwrap_or(&gs), ctx.pid_retries);
                        thread::sleep(Duration::from_millis(200));
                        need_loop = true;
                        continue;
                    } else {
                        // A foreground game can briefly hide its process while
                        // Android refreshes the process list. Keep the active
                        // game state so the Battery Saver fallback cannot
                        // switch Performance to Eco during that gap.
                        if ctx.current_system_cache.focused_app_str() == &gs {
                            log_warn!(
                                "profile",
                                "game app={} still foreground but pid unavailable; retaining game state",
                                ctx.game.active_app_name.as_deref().unwrap_or(&gs)
                            );
                            ctx.pid_retries = 0;
                            ctx.need_profile_checkup = false;
                            update_game_info(&ctx);
                            thread::sleep(Duration::from_millis(200));
                            need_loop = true;
                            continue;
                        }
                        log_error!("profile", "no pid found app={} after retries=5 action=drop",
                            ctx.game.active_app_name.as_deref().unwrap_or(&gs));
                        ctx.game.gamestart = None;
                        ctx.game.active_app_name = None;
                        ctx.game.prelaunched_pkg = None;
                        ctx.game.prelaunch_until_ms = 0;
                        ctx.pid_retries = 0;
                        ctx.render.manual_sidepanel_shown = false;
                        ctx.need_profile_checkup = true;
                        update_game_info(&ctx);
                        continue;
                    }
                }
                ctx.pid_retries = 0;
                update_game_info(&ctx);
                for i in 0..ctx.game.game_pid_count {
                    if IS_TRUE!(ctx.opts_app_priority()) {
                        set_priority(ctx.game.game_pids[i as usize]);
                    } else if !IS_FALSE!(ctx.opts_app_priority()) && ctx.config.app_priority {
                        set_priority(ctx.game.game_pids[i as usize]);
                    }
                }
            }
            if !is_manual_mode {
                if ctx.guard.tripped {
                    // The guard already lowered this session to Balanced; do
                    // not bounce straight back to Performance until the
                    // sensors recover.
                    log_debug!(
                        "guard",
                        "performance suppressed tripped temp={} battery={}",
                        ctx.guard.last_temp_c,
                        ctx.guard.last_battery
                    );
                } else {
                    apply_performance_profile_inner(&mut ctx);
                    crate::boost::maybe_start(&mut ctx);
                }
            } else {
                // Manual mode: per-app options (lite mode, DND on gaming,
                // per-game refresh rate, preload) still apply - only the
                // profile itself is not auto-applied, so the user's manually
                // selected profile stays untouched.
                if !ctx.render.manual_sidepanel_shown {
                    apply_per_app_overrides(&mut ctx);
                    save_daemon_state(&ctx);
                    // Show the sidepanel directly for the detected game: no
                    // profile application, no profile notification.
                    show_sidepanel(ctx.game.active_app_name.as_deref().unwrap_or(gs.as_str()));
                    ctx.render.manual_sidepanel_shown = true;
                } else if ctx.need_hardware_reapply {
                    // Manual mode without a Performance profile: still honor
                    // per-game tweak edits for the running session.
                    ctx.need_hardware_reapply = false;
                    load_game_config_for_pkg(&gs, &mut ctx.opts);
                    apply_per_app_hardware(&ctx);
                    log_info!("override", "hardware overrides re-applied mid-game pkg={}", gs);
                }
            }
        } else if !is_manual_mode
            && ctx.is_initialize_complete
            && ctx.game.gamestart.is_none()
            && ctx.low_power_raw
        {
            apply_eco_profile(&mut ctx);
        } else if ctx.game.gamestart.is_none() && (!is_manual_mode || !ctx.is_initialize_complete) {
            // Manual mode startup: complete initialization once so the
            // "Initializing..." notification gets replaced, then never
            // auto-execute a profile again while manual mode stays on.
            apply_balanced_profile(&mut ctx);
        } else if ctx.game.gamestart.is_none() {
            // Manual mode idle: never auto-execute a profile. Only restore
            // per-app overrides (refresh rate, DND, renderer) left behind by
            // the game session so the user's manual state stays clean.
            restore_per_app_overrides(&mut ctx);
        }
    }

    if inotify_fd >= 0 {
        unsafe { libc::close(inotify_fd) };
    }
    // Release any frozen apps before the watchdog restarts or stops us.
    crate::freezer::unfreeze_all("daemon exit");
    crate::battery::shutdown();
    // Never leave the phone unable to charge after the daemon stops.
    crate::bypass::restore_auto_cutoff();
    0
}

fn restart_target_app_inner(pkg: &str) {
    crate::util::restart_target_app(pkg);
    // Note: util::restart_target_app already sleeps 700ms, no additional sleep needed
}

fn java_lock_watcher(lock_path: String, pipe_write: i32) {
    let c_path = match std::ffi::CString::new(lock_path.as_str()) {
        Ok(p) => p,
        Err(_) => return,
    };
    let fd = unsafe { libc::open(c_path.as_ptr(), libc::O_RDWR | libc::O_CREAT, 0o600) };
    if fd >= 0 {
        unsafe {
            let mut fl = std::mem::zeroed::<libc::flock>();
            fl.l_type = libc::F_WRLCK as i16;
            fl.l_whence = libc::SEEK_SET as i16;
            if libc::fcntl(fd, libc::F_SETLKW, &mut fl as *mut libc::flock) != -1 {
                fl.l_type = libc::F_UNLCK as i16;
                libc::fcntl(fd, libc::F_SETLK, &mut fl as *mut libc::flock);
            }
            libc::close(fd);
        }
    }

    let signal_byte: u8 = 1;
    unsafe {
        libc::write(pipe_write, &signal_byte as *const u8 as *const _, 1);
    }
}
