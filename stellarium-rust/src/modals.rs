use gloo_timers::callback::Timeout;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;
use web_sys::{Clipboard, HtmlInputElement};

use crate::data;
use crate::dom;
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
            Some(ModalAction::Update) => {
                self.update_available = false;
                self.update_update_card();
                self.toast("Update installed · Stellarium 5.7.2", "check-circle");
            }
            Some(ModalAction::ProfileBackup) => {
                self.toast("Profiles exported to Stellarium/backups", "cloud");
            }
            Some(ModalAction::DeviceCopy) => {
                copy_text(
                    "Infinix Note 30 · Helio G99 · Mali-G57 MC2 · Android 14 · 1080x2460 · 8 GB RAM · kernel 5.10.276",
                    "Device report copied",
                    "Device report ready in this dialog",
                );
            }
            Some(ModalAction::Preset) => self.apply_heavy_preset(),
            Some(ModalAction::Uninstall) => self.uninstall_current_app(),
            Some(ModalAction::ClearCache) => {
                let freed = self.cache.clone();
                self.cache = "0 B".into();
                self.render_more();
                self.toast(&format!("Cache cleared · {freed} freed"), "trash");
            }
            Some(ModalAction::ResetTweaks) => {
                self.tweaks = Default::default();
                self.render_tweaks();
                self.toast("Kernel tweaks restored to defaults", "rotate");
            }
            Some(ModalAction::ResetAdvanced) => {
                self.advanced = Default::default();
                self.render_advanced();
                self.toast("Advanced settings restored", "rotate");
            }
            Some(ModalAction::ResetAppearance) => {
                self.reset_appearance();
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
                }
                self.tweaks = Default::default();
                self.advanced = Default::default();
                self.parity = Default::default();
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
                    self.more.display_name = name.clone();
                    self.render_more();
                    self.render_greeting();
                    self.toast(&format!("Display name · {name}"), "check");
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

    pub fn show_update_modal(&mut self) {
        if !self.update_available {
            self.toast("You are on the latest version · 5.7.2", "check-circle");
            return;
        }
        let mut options = ModalOptions::new("Install Stellarium 5.7.2?");
        options.body = "A 12.4 MB update. Profiles, palettes, and navigation choices stay exactly where they are.".into();
        options.icon = "i-download".into();
        options.tone = "neutral".into();
        options.confirm_label = "Install update".into();
        options.list = vec![
            "Long-session battery fixes".into(),
            "Faster profile switching".into(),
            "Copy and contrast polish".into(),
        ];
        options.action = Some(ModalAction::Update);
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
        options.body = "Stellarium is distributed under the Apache License, Version 2.0.".into();
        options.icon = "i-file-lines".into();
        options.tone = "neutral".into();
        options.confirm_label = "Close".into();
        options.hide_cancel = true;
        options.list = vec![
            "Apache License 2.0 · Stellarium".into(),
            "Material Components · Apache 2.0".into(),
            "Kotlin coroutines · Apache 2.0".into(),
            "Retrofit · Apache 2.0".into(),
            "Full license texts ship with the APK.".into(),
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
            "AndroidX Core, AppCompat, Material".into(),
            "Kotlin Standard Library and Coroutines".into(),
            "Retrofit + OkHttp".into(),
            "Moshi JSON".into(),
            "Coil image loader".into(),
        ];
        self.open_modal(options);
    }

    pub fn show_profile(&mut self) {
        let mut options = ModalOptions::new("Local profile");
        options.body = "No account, no cloud. This profile lives only on this Infinix Note 30.".into();
        options.icon = "i-user".into();
        options.tone = "neutral".into();
        options.confirm_label = "Back up now".into();
        options.cancel_label = "Later".into();
        options.list = vec![
            format!("{} app profiles", self.apps.len()),
            "Last backup · 2 days ago".into(),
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
        let soc = if host.soc.is_empty() {
            "System on chip unavailable".to_string()
        } else {
            host.soc.clone()
        };
        let android = if host.android.is_empty() {
            "Android version unavailable".to_string()
        } else {
            host.android.clone()
        };
        let mut options = ModalOptions::new(&model);
        options.body = "Read-only device details reported by the current kernel.".into();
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
                "Root granted · KernelSU / Magisk".to_string()
            } else {
                "Root not granted".to_string()
            },
        ];
        options.action = Some(ModalAction::DeviceCopy);
        self.open_modal(options);
    }

    pub fn show_changelog(&mut self) {
        let mut options = ModalOptions::new("Stellarium 5.7.1");
        options.body = "Latest local build. The profile format is unchanged.".into();
        options.icon = "i-file-lines".into();
        options.tone = "neutral".into();
        options.confirm_label = "Done".into();
        options.hide_cancel = true;
        options.list = vec![
            "Full parity controls for MediaTek FPSGO, governors and bypass charging".into(),
            "Per-app overrides for rendering, refresh rate and performance".into(),
            "Color scheme preview with RGB channel controls".into(),
            "Personalization now includes the Material Expressive color engine".into(),
            "Device information and support entries in Settings".into(),
        ];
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
        let mut options = ModalOptions::new(&format!("Uninstall {name}?"));
        options.body =
            "This removes the app, its local data, and its Stellarium profile. It cannot be undone."
                .into();
        options.icon = "i-trash".into();
        options.tone = "danger".into();
        options.confirm_label = "Uninstall".into();
        options.list = vec![
            "Saved profile and tuned values".into(),
            "App data on this device".into(),
            "Home-screen shortcuts".into(),
        ];
        options.action = Some(ModalAction::Uninstall);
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
        options.icon = "i-alert".into();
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

    pub fn reset_appearance(&mut self) {
        self.appearance = Default::default();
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
        for key in ["fpsgoEnabled", "fpsgoPrefTweaks", "fpsgoGed"] {
            if let Some(value) = defaults.get(key) {
                self.parity.toggles.insert(key.to_string(), *value);
            }
        }
        self.sync_switches();
        self.render_parity_summaries();
        self.toast("FPSGO settings restored", "rotate");
    }

    pub fn reset_governor(&mut self) {
        self.parity.governor = data::default_governor();
        self.render_governor();
        self.toast("Governor settings restored", "rotate");
    }

    pub fn reset_preferences(&mut self) {
        let defaults = data::default_toggles();
        let keys = [
            "prefSchedulerTuning",
            "prefSurfaceFlingerLatency",
            "prefSurfaceFlingerImage",
            "prefHighTouchPolling",
            "prefJitCompilation",
            "prefDisableTracing",
            "prefDisableSystemLogging",
            "prefGpuScheduling",
            "prefSustainedGaming",
            "prefDynamicGpuCap",
            "prefUe4ThreadAffinity",
            "prefDisableAnisotropic",
            "prefKsm",
            "prefGameMemoryPreset",
            "prefGameIoPreset",
            "prefDisableThermal",
            "prefExternalThermal",
            "thermalGuard",
            "gameLaunchBoost",
            "launchMemoryBoost",
            "gameSessionSummary",
        ];
        for key in keys {
            if let Some(value) = defaults.get(key) {
                self.parity.toggles.insert(key.to_string(), *value);
            }
        }
        self.parity.gpu_power_cap = "Disabled".into();
        self.parity.guard_temp = 45.0;
        self.parity.guard_battery = 15.0;
        self.parity.boost_duration = 25.0;
        self.sync_switches();
        self.render_guard_controls();
        self.render_apps();
        self.toast("Preferences restored", "rotate");
    }

    pub fn reset_color(&mut self) {
        self.apply_color_preset("Default");
        self.toast("Color scheme restored", "rotate");
    }
}
