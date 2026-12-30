use gloo_timers::callback::Timeout;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;
use web_sys::{Clipboard, HtmlInputElement};

use crate::data;
use crate::dom;
use crate::host;
use crate::state::{App, ModalAction};

#[derive(Clone, Debug)]
pub struct ModalInput {
    pub value: String,
    pub placeholder: String,
    pub max_length: u32,
    pub label: String,
}

#[derive(Clone, Debug)]
pub struct ModalOptions {
    pub title: String,
    pub body: String,
    pub icon: String,
    pub tone: String,
    pub list: Vec<String>,
    pub hide_cancel: bool,
    pub cancel_label: String,
    pub confirm_label: String,
    pub input: Option<ModalInput>,
    pub action: Option<ModalAction>,
}

impl ModalOptions {
    pub fn new(title: &str) -> Self {
        Self {
            title: title.into(),
            body: String::new(),
            icon: "i-info".into(),
            tone: "primary".into(),
            list: Vec::new(),
            hide_cancel: false,
            cancel_label: "Cancel".into(),
            confirm_label: "Confirm".into(),
            input: None,
            action: None,
        }
    }
}

pub fn copy_text(text: &str, success: &str, failure: &str) {
    let navigator = dom::window().navigator();
    let clipboard = js_sys::Reflect::get(navigator.as_ref(), &"clipboard".into())
        .ok()
        .and_then(|value| value.dyn_into::<Clipboard>().ok());
    let Some(clipboard) = clipboard else {
        with_app_mut(|app| app.toast(failure, "link"));
        return;
    };
    let promise = clipboard.write_text(text);
    let success = success.to_string();
    let failure = failure.to_string();
    wasm_bindgen_futures::spawn_local(async move {
        match JsFuture::from(promise).await {
            Ok(_) => with_app_mut(|app| app.toast(&success, "link")),
            Err(_) => with_app_mut(|app| app.toast(&failure, "link")),
        }
    });
}

fn with_app_mut<R>(f: impl FnOnce(&mut App) -> R) -> R {
    crate::with_app_mut(f)
}

const CHANGELOG_MD: &str = include_str!("../changelog.md");

/// Reads the newest `##` section heading and its `-` bullets from the bundled
/// changelog so the dialog always matches the file shipped with the build.
fn latest_changelog() -> (String, Vec<String>) {
    let mut heading = String::new();
    let mut items = Vec::new();
    let mut in_latest = false;
    for raw in CHANGELOG_MD.lines() {
        let line = raw.trim();
        if let Some(title) = line.strip_prefix("## ") {
            if in_latest {
                break;
            }
            heading = title.trim().to_string();
            in_latest = true;
            continue;
        }
        if !in_latest {
            continue;
        }
        if let Some(item) = line.strip_prefix("- ") {
            let text = item.trim().replace('`', "");
            if !text.is_empty() {
                items.push(text);
            }
        }
    }
    (heading, items)
}

impl App {
    pub fn open_modal(&mut self, options: ModalOptions) {
        let tone_class = match options.tone.as_str() {
            "danger" => " danger",
            "neutral" => " neutral",
            _ => "",
        };
        if let Some(icon) = dom::by_id("modalIcon") {
            let _ = icon.set_attribute("class", &format!("modal-icon{tone_class}"));
            icon.set_inner_html(&format!(
                r##"<svg class="i"><use href="#{}"></use></svg>"##,
                options.icon
            ));
        }
        dom::set_text("#modalTitle", &options.title);
        dom::set_text("#modalBody", &options.body);
        dom::set_hidden("#modalBody", options.body.is_empty());
        if let Some(list) = dom::by_id("modalList") {
            if options.list.is_empty() {
                dom::set_hidden_el(&list, true);
                list.set_inner_html("");
            } else {
                dom::set_hidden_el(&list, false);
                let html: String = options
                    .list
                    .iter()
                    .map(|item| {
                        format!(
                            r##"<li><svg class="i"><use href="#i-check"></use></svg><span>{}</span></li>"##,
                            dom::html_escape(item)
                        )
                    })
                    .collect();
                list.set_inner_html(&html);
            }
        }

        if let Some(input) = dom::by_id("modalInput") {
            if let Some(config) = options.input.as_ref() {
                if let Some(field) = input.dyn_ref::<HtmlInputElement>() {
                    dom::set_hidden_el(&input, false);
                    field.set_value(&config.value);
                    field.set_placeholder(&config.placeholder);
                    field.set_max_length(config.max_length as i32);
                    let _ = field.set_attribute("aria-label", &config.label);
                }
            } else {
                dom::set_hidden_el(&input, true);
                if let Some(field) = input.dyn_ref::<HtmlInputElement>() {
                    field.set_value("");
                }
            }
        }

        dom::set_hidden("#modalCancel", options.hide_cancel);
        dom::set_text("#modalCancel", &options.cancel_label);
        dom::set_text("#modalConfirm", &options.confirm_label);
        if let Some(confirm) = dom::by_id("modalConfirm") {
            let _ = confirm.set_attribute(
                "class",
                if options.tone == "danger" {
                    "btn btn-danger"
                } else {
                    "btn btn-primary"
                },
            );
        }

        self.modal_action = options.action;
        self.modal_input_visible = options.input.is_some();
        self.open_layer("modalLayer");
        let has_input = options.input.is_some();
        let hide_cancel = options.hide_cancel;
        Timeout::new(20, move || {
            if has_input {
                if let Some(el) = dom::by_id("modalInput") {
                    if let Some(input) = el.dyn_ref::<HtmlInputElement>() {
                        let _ = input.focus();
                        input.select();
                    }
                }
            } else if hide_cancel {
                dom::focus("#modalConfirm");
            } else {
                dom::focus("#modalCancel");
            }
        })
        .forget();
    }

    pub fn confirm_modal(&mut self) {
        let action = self.modal_action;
        let input = if self.modal_input_visible {
            Some(dom::input_value("#modalInput"))
        } else {
            None
        };
        let mut close = true;
        let mut focus_archive = false;
        match action {
            Some(ModalAction::ProfileBackup) => {
                self.toast("Profiles exported to Stellarium/backups", "cloud");
            }
            Some(ModalAction::DeviceCopy) => {
                let host = &self.host;
                let report = format!(
                    "{} · {} · Android {} · {} · kernel {}",
                    if host.model.is_empty() { "Device" } else { host.model.as_str() },
                    if host.soc_model.is_empty() {
                        if host.soc.is_empty() { "SoC unknown" } else { host.soc.as_str() }
                    } else {
                        host.soc_model.as_str()
                    },
                    if host.android.is_empty() { "unknown" } else { host.android.as_str() },
                    if host.display.is_empty() { "display unknown" } else { host.display.as_str() },
                    if host.kernel.is_empty() { "unknown" } else { host.kernel.as_str() },
                );
                copy_text(
                    &report,
                    "Device report copied",
                    "Device report ready in this dialog",
                );
            }
            Some(ModalAction::Preset) => self.apply_heavy_preset(),
            Some(ModalAction::Uninstall) => self.uninstall_current_app(),
            Some(ModalAction::UninstallSelf) => {
                if host::uninstall_self() {
                    self.toast("Removing Stellarium and the AZenith module…", "trash");
                } else {
                    self.toast("Root access is required to uninstall", "lock");
                }
            }
            Some(ModalAction::ClearCache) => {
                let freed = self.cache.clone();
                if host::clear_cache() {
                    self.cache = "0 B".into();
                    self.render_more();
                    self.toast(&format!("Cache cleared · {freed} freed"), "trash");
                } else {
                    self.toast("Could not clear the app cache", "alert");
                }
            }
            Some(ModalAction::RestoreStock) => self.restore_stock_now(),
            Some(ModalAction::ServicePower(key)) => {
                let (label, icon) = match key {
                    "reboot" => ("Reboot", "power"),
                    "recovery" => ("Recovery boot", "refresh"),
                    "bootloader" => ("Bootloader boot", "wrench"),
                    "download" => ("Download mode", "download"),
                    "edl" => ("EDL mode", "link"),
                    _ => ("", "check"),
                };
                if !label.is_empty() {
                    let ok = host::power_action(&key);
                    self.toast(
                        &if ok {
                            format!("{label} requested")
                        } else if host::present() {
                            format!("{label} failed — root required")
                        } else {
                            format!("{label} · demo only")
                        },
                        icon,
                    );
                }
            }
            Some(ModalAction::ClearLogs) => {
                if host::clear_logs() {
                    self.log_tail_text.clear();
                    self.log_tail_exists = false;
                    self.log_tail_available = false;
                    self.log_tail_error.clear();
                    self.apply_logging_status(host::logging_status());
                    self.render_logging_status();
                    self.toast("AZenith logs cleared", "trash");
                } else {
                    self.toast("Could not clear AZenith logs", "alert");
                }
            }
            Some(ModalAction::ResetTweaks) => {
                self.tweaks = Default::default();
                self.save_tweak_defaults();
                self.render_tweaks();
                self.toast("Kernel tweaks restored to defaults", "rotate");
            }
            Some(ModalAction::ResetAdvanced) => {
                self.advanced = Default::default();
                self.save_advanced_defaults();
                self.render_advanced();
                self.toast("Advanced settings restored", "rotate");
            }
            Some(ModalAction::ResetAppearance) => {
                self.reset_appearance();
            }
            Some(ModalAction::ResetOverrides) => {
                self.reset_current_app_overrides();
            }
            Some(ModalAction::SaveThemePreset) => {
                let name = input.unwrap_or_default();
                match self.save_theme_preset(&name) {
                    Ok(persisted) => {
                        if persisted {
                            self.toast(&format!("Theme preset saved · {}", name.trim()), "check");
                        } else {
                            self.toast(
                                "Preset added for this session — local storage is unavailable",
                                "alert",
                            );
                        }
                    }
                    Err(message) => {
                        self.toast(&message, "alert");
                        if let Some(el) = dom::by_id("modalInput") {
                            if let Some(field) = el.dyn_ref::<HtmlInputElement>() {
                                let _ = field.focus();
                                field.select();
                            }
                        }
                        close = false;
                    }
                }
            }
            Some(ModalAction::SavePrefsPreset) => {
                let name = input.unwrap_or_default();
                match self.save_prefs_preset(&name) {
                    Ok(persisted) => {
                        if persisted {
                            self.toast(
                                &format!(
                                    "Preference preset saved · {}",
                                    crate::prefs::clean_preset_name(&name)
                                ),
                                "check",
                            );
                        } else {
                            self.toast(
                                "Preset added for this session — local storage is unavailable",
                                "alert",
                            );
                        }
                    }
                    Err(message) => {
                        self.toast(&message, "alert");
                        if let Some(el) = dom::by_id("modalInput") {
                            if let Some(field) = el.dyn_ref::<HtmlInputElement>() {
                                let _ = field.focus();
                                field.select();
                            }
                        }
                        close = false;
                    }
                }
            }
            Some(ModalAction::ResetPreferences) => {
                self.reset_preferences();
            }
            Some(ModalAction::ResetPrefsGroup) => {
                if let Some(group) = self.pending_prefs_group.take() {
                    self.reset_prefs_group(&group);
                }
            }
            Some(ModalAction::EnableRiskyPref) => {
                if let Some(name) = self.pending_risky_preset.take() {
                    self.pending_risky_toggle = None;
                    self.apply_prefs_preset_direct(&name);
                } else if let Some(key) = self.pending_risky_toggle.take() {
                    self.confirm_risky_pref_toggle(&key);
                }
            }
            Some(ModalAction::ResetAll) => {
                for app in &mut self.apps {
                    app.fps = 60.0;
                    app.res = 100.0;
                    app.graphics = "Balanced".into();
                    app.texture = "High".into();
                    app.bypass = true;
                    app.boot = false;
                    app.service = true;
                    app.overrides.clear();
                    host::set_pref(&format!("app.boot.{}", app.pkg), "false");
                    self.prefs.remove(&format!("app.boot.{}", app.pkg));
                }
                self.tweaks = Default::default();
                self.advanced = Default::default();
                self.parity = Default::default();
                self.save_tweak_defaults();
                self.save_advanced_defaults();
                self.save_ui_text("colorEngine", &self.parity.color_engine);
                self.render_everything();
                self.toast("All profiles restored to defaults", "rotate");
            }
            Some(ModalAction::ResetEggs) => {
                self.reset_egg_progress();
                focus_archive = true;
            }
            Some(ModalAction::DisplayName) => {
                let name = input
                    .unwrap_or_default()
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ");
                if name.is_empty() {
                    self.toast("Name cannot be empty", "alert");
                    if let Some(el) = dom::by_id("modalInput") {
                        if let Some(field) = el.dyn_ref::<HtmlInputElement>() {
                            let _ = field.focus();
                            field.select();
                        }
                    }
                    close = false;
                } else {
                    let name: String = name.chars().take(24).collect();
                    self.more.display_name = name.clone();
                    self.save_ui_text("displayName", &name);
                    self.render_more();
                    self.render_greeting();
                    self.toast(&format!("Display name · {name}"), "check");
                }
            }
            Some(ModalAction::DnsHostname) => {
                let value = input.unwrap_or_default();
                if !self.apply_dns_hostname(&value) {
                    if let Some(el) = dom::by_id("modalInput") {
                        if let Some(field) = el.dyn_ref::<HtmlInputElement>() {
                            let _ = field.focus();
                            field.select();
                        }
                    }
                    close = false;
                }
            }
            Some(ModalAction::AutomationValue) => {
                let value = input.unwrap_or_default();
                if !self.automation_submit_value(&value) {
                    if let Some(el) = dom::by_id("modalInput") {
                        if let Some(field) = el.dyn_ref::<HtmlInputElement>() {
                            let _ = field.focus();
                            field.select();
                        }
                    }
                    close = false;
                }
            }
            Some(ModalAction::AutomationLock) => {
                let value = input.unwrap_or_default();
                let minutes = if value.trim().is_empty() {
                    Ok(0u32)
                } else {
                    value.trim().parse::<u32>().map_err(|_| ())
                };
                match minutes {
                    Ok(minutes) if minutes <= 720 => {
                        self.automation_finish_with_lock(minutes);
                    }
                    _ => {
                        self.toast("Enter a lock between 0 and 720 minutes", "alert");
                        if let Some(el) = dom::by_id("modalInput") {
                            if let Some(field) = el.dyn_ref::<HtmlInputElement>() {
                                let _ = field.focus();
                                field.select();
                            }
                        }
                        close = false;
                    }
                }
            }
            None => {}
        }
        if close {
            self.close_modal();
            if focus_archive {
                dom::focus("#archiveDemoSwitch");
            }
        }
    }

    pub fn prompt_display_name(&mut self) {
        let mut options = ModalOptions::new("Display name");
        options.body = "This name appears in the Home greeting. Up to 24 characters.".into();
        options.icon = "i-user".into();
        options.tone = "neutral".into();
        options.input = Some(ModalInput {
            value: self.more.display_name.clone(),
            placeholder: "Your name".into(),
            max_length: 24,
            label: "Display name".into(),
        });
        options.cancel_label = "Cancel".into();
        options.confirm_label = "Save".into();
        options.action = Some(ModalAction::DisplayName);
        self.open_modal(options);
    }

    pub fn show_guide(&mut self) {
        let mut options = ModalOptions::new("A safer way to tune");
        options.body = "Stellarium is meant to be boring in the best way. Start calm, change one thing, and keep an eye on temperature.".into();
        options.icon = "i-book".into();
        options.tone = "neutral".into();
        options.confirm_label = "Got it".into();
        options.hide_cancel = true;
        options.list = vec![
            "Use Balanced first, then move up only if a game needs it.".into(),
            "“Not supported” means the kernel lacks the feature — not that it failed.".into(),
            "Heavy UE4 preset is a starting point, not a magic frame-rate button.".into(),
            "If the phone misbehaves, hold Power + Volume Down to reboot safely.".into(),
        ];
        self.open_modal(options);
    }

    pub fn show_licenses(&mut self) {
        let mut options = ModalOptions::new("Open source licenses");
        options.body = "Stellarium is distributed under the Apache License, Version 2.0 and builds on AZenith. Third-party notices live in NOTICE.md in the repository.".into();
        options.icon = "i-file-lines".into();
        options.tone = "neutral".into();
        options.confirm_label = "Close".into();
        options.hide_cancel = true;
        options.list = vec![
            "Apache License 2.0 · Stellarium".into(),
            "AZenith · Apache 2.0 (original project)".into(),
            "Encore Tweaks, Rianixia-ThermalCore · Apache 2.0".into(),
            "VMTouch · BSD 3-Clause; KTweak · BSD 2-Clause".into(),
            "Noph UI · MIT; aya · MIT or Apache 2.0".into(),
            "Full license and notice texts: LICENSE and NOTICE.md in the repository".into(),
        ];
        self.open_modal(options);
    }

    pub fn show_libraries(&mut self) {
        let mut options = ModalOptions::new("Open source libraries");
        options.body = "Third-party components used by this build.".into();
        options.icon = "i-book".into();
        options.tone = "neutral".into();
        options.confirm_label = "Close".into();
        options.hide_cancel = true;
        options.list = vec![
            "Noph UI color roles (MIT)".into(),
            "wasm-bindgen + web-sys".into(),
            "gloo timers".into(),
            "serde + serde_json".into(),
            "Trunk build pipeline".into(),
        ];
        self.open_modal(options);
    }

    pub fn show_profile(&mut self) {
        let mut options = ModalOptions::new("Local profile");
        options.body = format!(
            "No account, no cloud. This profile lives only on this {}.",
            if self.host.model.is_empty() {
                "device"
            } else {
                self.host.model.as_str()
            }
        );
        options.icon = "i-user".into();
        options.tone = "neutral".into();
        options.confirm_label = "Back up now".into();
        options.cancel_label = "Later".into();
        options.list = vec![
            format!("{} app profiles", self.apps.len()),
            "Backup · exported on demand".into(),
            format!("{} of local cache", self.cache),
        ];
        options.action = Some(ModalAction::ProfileBackup);
        self.open_modal(options);
    }

    pub fn show_device_info(&mut self) {
        let host = &self.host;
        let model = if host.model.is_empty() {
            "Stellarium device".to_string()
        } else {
            host.model.clone()
        };
        let soc = if !host.soc_model.is_empty() {
            host.soc_model.clone()
        } else if !host.soc.is_empty() {
            host.soc.clone()
        } else {
            "System on chip unavailable".to_string()
        };
        let android = if host.android.is_empty() {
            "Android version unavailable".to_string()
        } else {
            format!("Android {}", host.android)
        };
        let mut options = ModalOptions::new(&model);
        options.body = if crate::preview::active() {
            "Sample device for the web preview. Stellarium has no access to your hardware.".into()
        } else {
            "Read-only device details reported by the current kernel.".into()
        };
        options.icon = "i-smartphone".into();
        options.tone = "neutral".into();
        options.confirm_label = "Copy report".into();
        options.cancel_label = "Close".into();
        options.list = vec![
            if host.cores > 0 {
                format!("{soc} · {} cores", host.cores)
            } else {
                soc
            },
            android,
            if host.refresh > 0 {
                format!("{} Hz panel", host.refresh)
            } else {
                "Refresh rate unavailable".to_string()
            },
            if host.ram_used > 0.0 {
                format!("{:.1} GB in use · {}% RAM", host.ram_used, host.ram_percent)
            } else {
                "Memory telemetry unavailable".to_string()
            },
            if host.service {
                "Stellarium daemon running".to_string()
            } else if host.connected {
                "Stellarium daemon stopped".to_string()
            } else {
                "Stellarium daemon not connected".to_string()
            },
            if host.root {
                format!(
                    "Root granted · {}",
                    if host.root_manager.is_empty() {
                        "root manager"
                    } else {
                        host.root_manager.as_str()
                    }
                )
            } else {
                "Root not granted".to_string()
            },
        ];
        options.action = Some(ModalAction::DeviceCopy);
        self.open_modal(options);
    }

    pub fn show_changelog(&mut self) {
        let (heading, items) = latest_changelog();
        let title = if !heading.is_empty() {
            heading
        } else if self.host.app_version.is_empty() {
            "Stellarium changelog".to_string()
        } else {
            format!("Stellarium {}", self.host.app_version)
        };
        let mut options = ModalOptions::new(&title);
        options.body = if items.is_empty() {
            "No release notes are bundled in this build.".to_string()
        } else {
            format!(
                "{} entries from the newest section of the bundled changelog. Scroll to read them all.",
                items.len()
            )
        };
        options.icon = "i-file-lines".into();
        options.tone = "neutral".into();
        options.confirm_label = "Done".into();
        options.hide_cancel = true;
        options.list = items;
        self.open_modal(options);
    }

    pub fn show_app_info(&mut self) {
        let Some(app) = self.current_app() else {
            return;
        };
        let name = app.name.clone();
        let list = vec![
            format!("Package · {}", app.pkg),
            format!("Version · {}", app.version),
            format!("Category · {}", app.cat),
            format!(
                "Profile service · {}",
                if app.service { "active" } else { "paused" }
            ),
        ];
        let mut options = ModalOptions::new(&name);
        options.body = "The important actions live on this screen. No hidden long-press menu.".into();
        options.icon = "i-apps".into();
        options.tone = "neutral".into();
        options.confirm_label = "Done".into();
        options.hide_cancel = true;
        options.list = list;
        self.open_modal(options);
    }

    pub fn confirm_preset(&mut self) {
        let Some(app) = self.current_app() else {
            return;
        };
        let name = app.name.clone();
        let mut options = ModalOptions::new("Apply the heavy UE4 preset?");
        options.body = format!(
            "This replaces the current values for {name}. You can change them again at any time."
        );
        options.icon = "i-sparkles".into();
        options.tone = "neutral".into();
        options.confirm_label = "Apply preset".into();
        options.list = vec![
            "Render resolution · current → 85%".into(),
            "Frame-rate cap · current → 60 fps".into(),
            "Graphics · current → Performance".into(),
            "GPU governor · current → Mali boost".into(),
        ];
        options.action = Some(ModalAction::Preset);
        self.open_modal(options);
    }

    pub fn confirm_uninstall(&mut self) {
        let Some(app) = self.current_app() else {
            return;
        };
        let name = app.name.clone();
        let mut options = ModalOptions::new(&format!("Remove {name} profile?"));
        options.body =
            "This removes the saved tuning profile only. The app stays installed on your phone."
                .into();
        options.icon = "i-trash".into();
        options.tone = "danger".into();
        options.confirm_label = "Remove profile".into();
        options.list = vec![
            "Saved profile and tuned values".into(),
            "The app itself is not uninstalled".into(),
        ];
        options.action = Some(ModalAction::Uninstall);
        self.open_modal(options);
    }

    pub fn confirm_uninstall_self(&mut self) {
        let mut options = ModalOptions::new("Uninstall Stellarium?");
        options.body = "This stops the AZenith daemons, clears their config, removes the Stellarium app, and marks the AZenith module for removal. It cannot be undone.".into();
        options.icon = "i-trash".into();
        options.tone = "danger".into();
        options.confirm_label = "Uninstall all".into();
        options.list = vec![
            "Stellarium APK and its data".into(),
            "AZenith daemon config and API state".into(),
            "AZenith module removal on the next reboot".into(),
        ];
        options.action = Some(ModalAction::UninstallSelf);
        self.open_modal(options);
    }

    pub fn confirm_clear_cache(&mut self) {
        if self.cache == "0 B" {
            let mut options = ModalOptions::new("Cache is already clear");
            options.body = "There are no temporary files left to remove right now.".into();
            options.icon = "i-check-circle".into();
            options.tone = "neutral".into();
            options.confirm_label = "Done".into();
            options.hide_cancel = true;
            self.open_modal(options);
            return;
        }
        let mut options = ModalOptions::new("Clear app cache?");
        options.body = "Temporary files, thumbnails, and old logs will be removed. Profiles and saved values are not touched.".into();
        options.icon = "i-database".into();
        options.tone = "neutral".into();
        options.confirm_label = "Clear cache".into();
        options.action = Some(ModalAction::ClearCache);
        self.open_modal(options);
    }

    pub fn confirm_clear_logs(&mut self) {
        let mut options = ModalOptions::new("Clear AZenith logs?");
        options.body = "Deletes the AZenith daemon log files under /data/adb/.config/AZenith. Daemon config, profiles and the Android logcat buffer are not touched.".into();
        options.icon = "i-trash".into();
        options.tone = "danger".into();
        options.confirm_label = "Clear logs".into();
        options.list = vec![
            "AZenith daemon logs and rotated copies".into(),
            "Daemon config and profiles are kept".into(),
        ];
        options.action = Some(ModalAction::ClearLogs);
        self.open_modal(options);
    }

    pub fn confirm_reset_tweaks(&mut self) {
        let mut options = ModalOptions::new("Reset kernel tweaks?");
        options.body = "Every value on the Tweaks screen returns to the Moonlit default. App profiles are not affected.".into();
        options.icon = "i-rotate".into();
        options.tone = "danger".into();
        options.confirm_label = "Reset tweaks".into();
        options.action = Some(ModalAction::ResetTweaks);
        self.open_modal(options);
    }

    pub fn confirm_reset_advanced(&mut self) {
        let mut options = ModalOptions::new("Reset advanced settings?");
        options.body =
            "Scheduler, memory, and developer options return to the values Stellarium recommended at setup."
                .into();
        options.icon = "i-rotate".into();
        options.tone = "danger".into();
        options.confirm_label = "Reset advanced".into();
        options.action = Some(ModalAction::ResetAdvanced);
        self.open_modal(options);
    }

    pub fn confirm_reset_appearance(&mut self) {
        let mut options = ModalOptions::new("Reset appearance?");
        options.body = "Theme, palette, corners, navigation, banner theme, layout, custom labels, fonts, photo and motion return to the Moonlit defaults.".into();
        options.icon = "i-rotate".into();
        options.tone = "danger".into();
        options.confirm_label = "Reset appearance".into();
        options.action = Some(ModalAction::ResetAppearance);
        self.open_modal(options);
    }

    pub fn confirm_reset_all(&mut self) {
        let mut options = ModalOptions::new("Reset all profiles?");
        options.body = "Every app profile and kernel tweak returns to its default. Installed apps stay on the phone.".into();
        options.icon = "i-rotate".into();
        options.tone = "danger".into();
        options.confirm_label = "Reset everything".into();
        options.list = vec![
            format!("{} app profiles", self.apps.len()),
            "Kernel and memory tweaks".into(),
            "Advanced developer options".into(),
        ];
        options.action = Some(ModalAction::ResetAll);
        self.open_modal(options);
    }

    fn save_tweak_defaults(&self) {
        self.save_ui_pref("zram", true);
        self.save_ui_pref("zramWriteback", true);
        self.save_ui_pref("batterySaver", false);
    }

    fn save_advanced_defaults(&self) {
        self.save_ui_pref("boost", true);
        self.save_ui_pref("coreIsolation", false);
        self.save_ui_pref("adb", false);
        self.save_ui_pref("forceGpu", true);
        self.save_ui_num("swappiness", 60.0);
        self.save_ui_text("scheduler", "CFS");
        self.save_ui_text("gpuDriver", "");
    }

    pub fn reset_appearance(&mut self) {
        self.appearance = Default::default();
        self.palette_pick_pending = false;
        self.parity.color_engine = "expressive".into();
        // Persist the defaults too, otherwise the old values return from the
        // host or the local mirror on the next launch.
        self.save_ui_text("theme", "dark");
        self.save_ui_text("palette", "periwinkle");
        self.save_ui_text("photoPalette", "");
        self.save_ui_text("photoPaletteFp", "");
        self.banner_photo_unsaved = false;
        self.banner_drag = None;
        self.banner_history.clear();
        self.banner_slider_before = None;
        self.banner_safe_area = false;
        host::clear_banner_photo();
        host::clear_banner_layout();
        self.set_banner_guides(None, None);
        self.save_ui_text("corners", "rounded");
        self.save_ui_text("navStyle", "floating");
        self.save_ui_text("tabLabels", "always");
        self.save_ui_num("navRadius", 20.0);
        self.save_ui_num("navSpacing", 100.0);
        self.save_ui_num("navSize", 100.0);
        self.save_ui_num("accentIntensity", 100.0);
        self.save_ui_num("textSize", 100.0);
        self.save_ui_num("gradient", 50.0);
        self.save_ui_pref("blurEffects", true);
        self.save_ui_pref("motion", false);
        self.save_ui_pref("navVibrant", false);
        self.save_ui_pref("bannerImage", true);
        self.save_ui_text("colorEngine", "expressive");
        self.apply_appearance();
        self.render_banner_custom_texts();
        self.render_banner_custom_list();
        self.render_banner_type_options(None);
        dom::set_hidden("#bannerThemeChoices", true);
        if let Some(trigger) = dom::qs("[data-action='banner-theme-picker']") {
            let _ = trigger.set_attribute("aria-expanded", "false");
        }
        self.sync_banner_composer();
        self.toast("Appearance reset to defaults", "rotate");
    }

    pub fn reset_fpsgo(&mut self) {
        let defaults = data::default_toggles();
        for (ui, config) in [("fpsgoEnabled", "use_fpsgo"), ("fpsgoGed", "fpsged")] {
            if let Some(value) = defaults.get(ui) {
                self.parity.toggles.insert(ui.to_string(), *value);
                host::set_config_bool(config, *value);
            }
        }
        if self.host.connected {
            host::profilesettings("SetFpsgo", "default");
        }
        self.sync_switches();
        self.render_parity_summaries();
        self.toast("FPSGO settings restored", "rotate");
    }

    pub fn reset_governor(&mut self) {
        self.parity.governor = data::default_governor();
        if self.host.connected {
            for (ui, value) in self.parity.governor.clone() {
                if let Some(config_key) = host::governor_config_key(&ui) {
                    host::set_config(config_key, &value);
                }
                if host::governor_profile(&ui) == Some(self.host.profile) {
                    if let Some(command) = host::governor_command(&ui) {
                        host::profilesettings(command, &value);
                    }
                }
            }
            host::set_config("freq_offset", "100");
            if matches!(self.host.profile, 2 | 3) {
                host::profilesettings("applyfreqbalance", "");
            }
        }
        self.tweaks.cpu = self
            .parity
            .governor
            .get("cpuDefault")
            .cloned()
            .unwrap_or_else(|| "schedutil".into());
        self.tweaks.gpu = self
            .parity
            .governor
            .get("gpuBalanced")
            .cloned()
            .unwrap_or_else(|| "simple_ondemand".into());
        self.tweaks.io = self
            .parity
            .governor
            .get("ioBalanced")
            .cloned()
            .unwrap_or_else(|| "none".into());
        self.render_governor();
        self.render_tweaks();
        self.render_parity_summaries();
        self.toast("Governor settings restored", "rotate");
    }

    pub fn reset_color(&mut self) {
        self.apply_color_preset("Default");
        self.toast("Color scheme restored", "rotate");
    }
}
