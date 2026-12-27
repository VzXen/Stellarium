// Keep the preview's preferences separate even if opened with ?app=1.
macro_rules! storage_key {
    ($key:literal) => {
        if cfg!(feature = "pages") {
            concat!("stellarium.preview.", $key)
        } else {
            concat!("stellarium.", $key)
        }
    };
}

mod backup;
mod banner;
mod choices;
mod data;
mod dom;
mod eggs;
mod extras;
mod home_cache;
mod host;
mod modals;
mod onboard;
mod photo;
mod prefs;
mod presets;
mod preview;
mod render;
mod safety;
mod benchmark;
mod search;
mod session;
mod state;
mod sync;
mod theme;
mod themes;

use std::cell::RefCell;

use gloo_timers::callback::{Interval, Timeout};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{
    Element, Event, HtmlElement, HtmlInputElement, HtmlSelectElement, KeyboardEvent, PointerEvent,
};

use state::App;

thread_local! {
    static APP: RefCell<App> = RefCell::new(App::new());
}

/// Screens whose rows and sections can be hidden through customize mode.
fn valid_layout_screen(screen: &str) -> bool {
    matches!(screen, "tweaks" | "more")
}

fn layout_screen_label(screen: &str) -> &'static str {
    match screen {
        "tweaks" => "Tweaks",
        _ => "Settings",
    }
}

/// Layout-hiding keys become part of a preference key and a CSS attribute
/// selector, so only short ASCII identifiers from the static markup pass.
fn valid_layout_key(key: &str) -> bool {
    !key.is_empty()
        && key.len() <= 40
        && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

pub fn with_app<R>(f: impl FnOnce(&App) -> R) -> R {
    APP.with(|cell| f(&cell.borrow()))
}

pub fn with_app_mut<R>(f: impl FnOnce(&mut App) -> R) -> R {
    APP.with(|cell| f(&mut cell.borrow_mut()))
}

#[wasm_bindgen(start)]
pub fn start() -> Result<(), JsValue> {
    console_error_panic_hook::set_once();
    let document = web_sys::window()
        .ok_or_else(|| JsValue::from_str("no window"))?
        .document()
        .ok_or_else(|| JsValue::from_str("no document"))?;
    with_app_mut(|app| app.boot());
    if let Some(root) = document.document_element() {
        let _ = root.class_list().add_1("rust-ready");
    }
    Ok(())
}

/// Android back-button bridge. Returns true when the shell consumed the press.
#[wasm_bindgen]
pub fn back() -> bool {
    with_app_mut(|app| app.handle_back())
}

/// Android forwards stellarium://import deep links here for preview.
#[wasm_bindgen(js_name = importPresetLink)]
pub fn import_preset_link(payload: String) {
    with_app_mut(|app| crate::presets::import_link(app, &payload));
}

/// Re-posts the status card after the notification permission result.
#[wasm_bindgen(js_name = refreshNotification)]
pub fn refresh_notification() {
    with_app(|app| app.sync_status_notification());
}

impl App {
    pub fn boot(&mut self) {
        self.apply_shell_mode();
        self.inject_search_buttons();
        self.init_banner_studio();
        // Restore the mirrored UI preferences and the last-known Home
        // snapshot before the first render so the screen opens with real
        // values instead of flashing defaults while the bridge warms up.
        self.load_local_prefs();
        self.automation_rules =
            crate::extras::sanitize_loaded_rules(host::load_automation_rules());
        self.search_history = crate::search::load_search_history();
        self.load_home_cache();
        if preview::active() {
            self.init_preview();
        }
        self.render_everything();
        if host::present() {
            self.render_host_telemetry();
        }
        self.update_egg_badges();
        self.update_clock();
        self.update_uptime();
        let query = dom::window().location().search().unwrap_or_default();
        let initial = dom::by_id("app")
            .and_then(|el| el.get_attribute("data-start"))
            .unwrap_or_else(|| "home".into());
        self.go_rail(if query.contains("screen=gamespace") {
            "gamespace"
        } else {
            &initial
        });
        self.init_onboard();

        self.wire_events();

        // Let the first Home frame paint before the host sync starts. The
        // native worker is already warming its cache, so this usually finds
        // a fresh build and never blocks the initial paint on a root probe.
        let host_start = Timeout::new(50, || {
            with_app_mut(|app| app.start_host_sync());
        });
        host_start.forget();

        let clock = Interval::new(30_000, || {
            with_app_mut(|app| app.update_clock());
        });
        clock.forget();
        let uptime = Interval::new(1_000, || {
            with_app_mut(|app| app.update_uptime());
        });
        uptime.forget();
        let host_poll = Interval::new(10_000, || {
            with_app_mut(|app| {
                if app.host_snapshot_stamp <= 0.0 {
                    // The first full read never landed; keep asking for it
                    // instead of settling for telemetry without device/prefs.
                    app.refresh_host(true);
                } else {
                    app.refresh_host(false);
                }
            });
        });
        host_poll.forget();
        // Automation rules are app-side only: they tick every 30 seconds while
        // Stellarium is open and do nothing once it is closed.
        let automation = Interval::new(30_000, || {
            with_app_mut(|app| app.run_automation_tick());
        });
        automation.forget();
        self.schedule_banner_whisper(8_000);
    }

    /// The Android app manager wraps this same UI in a WebView and loads it
    /// with `?app=1`. In that mode the presentation chrome is hidden and the
    /// phone frame stretches to the native screen edge to edge.
    fn apply_shell_mode(&self) {
        let window = dom::window();
        let search = window.location().search().unwrap_or_default();
        let agent = window.navigator().user_agent().unwrap_or_default();
        if !search.contains("app=1") && !agent.contains("StellariumApp") {
            return;
        }
        if let Some(root) = dom::document().document_element() {
            let _ = root.set_attribute("data-app-mode", "1");
        }
        if search.contains("screen=gamespace") {
            if let Some(root) = dom::document().document_element() {
                let _ = root.set_attribute("data-game-space", "1");
            }
        }
        if let Some(body) = dom::document().body() {
            dom::add_class(&body, "app-shell");
        }
    }

    fn wire_events(&self) {
        dom::on_document("click", |event| {
            with_app_mut(|app| app.handle_click(&event));
        });
        dom::on_document("pointerdown", |event| {
            if let Some(pointer) = event.dyn_ref::<PointerEvent>() {
                with_app_mut(|app| app.handle_pointerdown(pointer));
            }
        });
        dom::on_document("pointermove", |event| {
            if let Some(pointer) = event.dyn_ref::<PointerEvent>() {
                with_app_mut(|app| app.handle_pointermove(pointer));
            }
        });
        dom::on_document("pointerup", |_event| {
            with_app_mut(|app| app.handle_pointerup());
        });
        dom::on_document("pointercancel", |_event| {
            with_app_mut(|app| app.handle_pointerup());
        });
        // Android WebView turns a long press into text selection or a context
        // menu. Cards should just feel like cards, so suppress both unless the
        // target is a real text field.
        dom::on_document("contextmenu", |event| {
            let editable = event
                .target()
                .and_then(|target| target.dyn_into::<Element>().ok())
                .map(|el| {
                    matches!(el.tag_name().as_str(), "INPUT" | "TEXTAREA" | "SELECT")
                        || el.get_attribute("contenteditable").as_deref() == Some("true")
                })
                .unwrap_or(false);
            if !editable {
                dom::prevent(&event);
            }
        });
        dom::on_document("dragstart", |event| {
            let image = event
                .target()
                .and_then(|target| target.dyn_into::<Element>().ok())
                .map(|el| el.tag_name().eq_ignore_ascii_case("IMG"))
                .unwrap_or(false);
            if image {
                dom::prevent(&event);
            }
        });
        dom::on_document("input", |event| {
            if let Some(input) = event
                .target()
                .and_then(|target| target.dyn_into::<HtmlInputElement>().ok())
            {
                with_app_mut(|app| app.handle_input(&input));
            }
        });
        dom::on_document("change", |event| {
            let Some(target) = event.target() else {
                return;
            };
            if let Some(input) = target.dyn_ref::<HtmlInputElement>() {
                with_app_mut(|app| app.handle_change(input));
            } else if let Some(select) = target.dyn_ref::<HtmlSelectElement>() {
                with_app_mut(|app| app.handle_select_change(select));
            }
        });
        dom::on_document("keydown", |event| {
            if let Some(keyboard) = event.dyn_ref::<KeyboardEvent>() {
                with_app_mut(|app| app.handle_keydown(keyboard));
            }
        });
        dom::on_window("pageshow", |_| with_app_mut(|app| app.update_clock()));
    }

    fn handle_click(&mut self, event: &Event) {
        let Some(target) = dom::target_element(event) else {
            return;
        };

        if let Some(button) = dom::closest(&target, "[data-layout-edit]") {
            let screen = dom::get_attr_el(&button, "data-layout-edit").unwrap_or_default();
            self.toggle_layout_editing(&screen);
            return;
        }
        if let Some(button) = dom::closest(&target, "[data-layout-show-all]") {
            let screen = dom::get_attr_el(&button, "data-layout-show-all").unwrap_or_default();
            self.show_all_layout_items(&screen);
            return;
        }
        if valid_layout_screen(&self.active_screen) && self.layout_editing {
            let screen = self.active_screen.clone();
            if let Some(wrapper) = dom::closest(&target, "[data-layout-section]") {
                let on_section_head = dom::closest(&target, "[data-section-hide-toggle]").is_some()
                    || dom::closest(&target, ".section-head").is_some();
                if on_section_head {
                    let key = dom::get_attr_el(&wrapper, "data-layout-section").unwrap_or_default();
                    self.toggle_layout_section(&screen, &key);
                    return;
                }
            }
            if let Some(row) = dom::closest(&target, "[data-hide-row]") {
                let id = dom::get_attr_el(&row, "data-hide-row").unwrap_or_default();
                self.toggle_layout_row(&screen, &id);
                return;
            }
        }

        if let Some(egg_target) = dom::closest(&target, "[data-egg]") {
            let id = dom::get_attr_el(&egg_target, "data-egg").unwrap_or_default();
            self.handle_egg_tap(&id, &egg_target);
            return;
        }
        if let Some(preview) = dom::closest(&target, "[data-egg-preview]") {
            let id = dom::get_attr_el(&preview, "data-egg-preview").unwrap_or_default();
            self.open_egg_preview(&id);
            return;
        }
        if dom::closest(&target, "[data-egg-result]").is_some() {
            self.open_observatory();
            return;
        }
        if dom::closest(&target, "[data-egg-demo]").is_some() {
            self.toggle_archive_demo(None);
            return;
        }
        if let Some(recent) = dom::closest(&target, "[data-recent-search]") {
            let query = dom::get_attr_el(&recent, "data-recent-search").unwrap_or_default();
            dom::set_input_value("#globalSearch", &query);
            self.render_search();
            dom::focus("#globalSearch");
            return;
        }
        if let Some(chip) = dom::closest(&target, "[data-search-filter]") {
            self.search_filter =
                dom::get_attr_el(&chip, "data-search-filter").unwrap_or_else(|| "all".into());
            self.render_search();
            return;
        }
        if let Some(hit) = dom::closest(&target, "[data-search-index]") {
            if let Some(raw) = dom::get_attr_el(&hit, "data-search-index") {
                if let Ok(index) = raw.parse::<usize>() {
                    self.open_search_entry(index);
                }
            }
            return;
        }
        if let Some(action) = dom::closest(&target, "[data-toast-action]") {
            let id = dom::get_attr_el(&action, "data-toast-action").unwrap_or_default();
            if id == "prefs-undo" {
                self.undo_prefs();
            }
            return;
        }
        if let Some(chip) = dom::closest(&target, "[data-prefs-filter]") {
            self.prefs_filter =
                dom::get_attr_el(&chip, "data-prefs-filter").unwrap_or_else(|| "all".into());
            self.render_prefs_ui();
            return;
        }
        if dom::closest(&target, "[data-prefs-only-changed]").is_some() {
            self.prefs_only_changed = !self.prefs_only_changed;
            self.render_prefs_ui();
            return;
        }
        if let Some(button) = dom::closest(&target, "[data-prefs-reset-group]") {
            let group = dom::get_attr_el(&button, "data-prefs-reset-group").unwrap_or_default();
            self.confirm_reset_prefs_group(&group);
            return;
        }
        if let Some(button) = dom::closest(&target, "[data-prefs-preset-delete]") {
            let name = dom::get_attr_el(&button, "data-prefs-preset-delete").unwrap_or_default();
            self.delete_prefs_preset(&name);
            return;
        }
        if let Some(button) = dom::closest(&target, "[data-prefs-preset]") {
            let name = dom::get_attr_el(&button, "data-prefs-preset").unwrap_or_default();
            self.request_apply_prefs_preset(&name);
            return;
        }
        if let Some(chip) = dom::closest(&target, "[data-filter]") {
            self.filter = dom::get_attr_el(&chip, "data-filter").unwrap_or_else(|| "all".into());
            self.render_apps();
            return;
        }
        if dom::closest(&target, "[data-filter-overridden]").is_some() {
            self.only_overridden = !self.only_overridden;
            self.render_apps();
            return;
        }
        if let Some(button) = dom::closest(&target, "[data-theme-pack-delete]") {
            let name = dom::get_attr_el(&button, "data-theme-pack-delete").unwrap_or_default();
            self.delete_theme_preset(&name);
            return;
        }
        if let Some(button) = dom::closest(&target, "[data-theme-pack]") {
            let name = dom::get_attr_el(&button, "data-theme-pack").unwrap_or_default();
            if !self.apply_theme_pack(&name) {
                self.toast("Theme pack not found", "alert");
            }
            return;
        }
        if let Some(button) = dom::closest(&target, "[data-banner-layout-preset]") {
            let key = dom::get_attr_el(&button, "data-banner-layout-preset").unwrap_or_default();
            self.apply_banner_preset(&key);
            return;
        }
        if let Some(button) = dom::closest(&target, "[data-banner-align]") {
            let key = dom::get_attr_el(&button, "data-banner-align").unwrap_or_default();
            if let Some(align) = banner::BannerAlign::from_key(&key) {
                self.align_banner_elements(align);
            }
            return;
        }
        if dom::closest(&target, "[data-banner-safe-area]").is_some() {
            self.toggle_banner_safe_area();
            return;
        }
        if let Some(button) = dom::closest(&target, "[data-banner-z]") {
            let direction = dom::get_attr_el(&button, "data-banner-z").unwrap_or_default();
            let key = self.banner_type_target();
            self.adjust_banner_z(&key, direction != "back");
            return;
        }
        if let Some(dot) = dom::closest(&target, "[data-onboard-goto]") {
            if let Some(step) = dom::get_attr_el(&dot, "data-onboard-goto")
                .and_then(|raw| raw.parse::<u8>().ok())
            {
                self.onboard_goto(step);
            }
            return;
        }
        if let Some(tab) = dom::closest(&target, "[data-tab]") {
            let screen = dom::get_attr_el(&tab, "data-tab").unwrap_or_else(|| "home".into());
            self.go(&screen);
            return;
        }
        if let Some(app_row) = dom::closest(&target, "[data-app]") {
            let id = dom::get_attr_el(&app_row, "data-app").unwrap_or_default();
            let source = dom::qs_within(&app_row, ".app-icon").map(|icon| icon.get_bounding_client_rect());
            self.open_app_from(&id, source);
            return;
        }
        if let Some(launch) = dom::closest(&target, "[data-gs-launch]") {
            let pkg = dom::get_attr_el(&launch, "data-gs-launch").unwrap_or_default();
            if host::launch_app(&pkg) {
                if self.auto_mode() {
                    self.toast("Launching game · Performance mode", "gamepad");
                } else {
                    self.toast("Launching game…", "gamepad");
                }
                // A matching game automation rule applies its profile last so
                // the user's own launch preset wins over the auto mode toast.
                self.automation_on_game_launch(&pkg);
            } else {
                self.toast("This app is not installed", "alert");
            }
            return;
        }
        if let Some(anim) = dom::closest(&target, "[data-extras-anim]") {
            if dom::has_class(&anim, "is-locked") {
                return;
            }
            let mode = dom::get_attr_el(&anim, "data-extras-anim").unwrap_or_default();
            self.extras_set_anim(&mode);
            return;
        }
        if let Some(sw) = dom::closest(&target, "[data-extras-switch]") {
            if dom::has_class(&sw, "is-locked") {
                return;
            }
            let which = dom::get_attr_el(&sw, "data-extras-switch").unwrap_or_default();
            self.toggle_extras_wifi(&which);
            return;
        }
        if dom::closest(&target, "[data-back]").is_some() {
            self.go_back();
            return;
        }
        if let Some(nav) = dom::closest(&target, "[data-nav]") {
            let screen = dom::get_attr_el(&nav, "data-nav").unwrap_or_else(|| "home".into());
            if screen == "about" {
                self.about_return = None;
            }
            self.go(&screen);
            return;
        }
        if let Some(rail) = dom::closest(&target, "[data-rail]") {
            let screen = dom::get_attr_el(&rail, "data-rail").unwrap_or_else(|| "home".into());
            self.go_rail(&screen);
            return;
        }
        if let Some(choice) = dom::closest(&target, "[data-choice]") {
            if dom::has_class(&choice, "is-locked") {
                return;
            }
            let key = dom::get_attr_el(&choice, "data-choice").unwrap_or_default();
            self.open_choice(&key);
            return;
        }
        if let Some(choice) = dom::closest(&target, "[data-banner-theme-choice]") {
            let theme = dom::get_attr_el(&choice, "data-banner-theme-choice").unwrap_or_default();
            self.choose_banner_theme(&theme);
            return;
        }
        if dom::closest(&target, "[data-banner-follow]").is_some() {
            self.set_banner_follow(!self.banner_follows_clock());
            return;
        }
        if let Some(toggle) = dom::closest(&target, "[data-banner-toggle]") {
            let key = dom::get_attr_el(&toggle, "data-banner-toggle").unwrap_or_default();
            self.toggle_banner_element(&key);
            return;
        }
        if let Some(delete) = dom::closest(&target, "[data-banner-text-delete]") {
            let id = dom::get_attr_el(&delete, "data-banner-text-delete").unwrap_or_default();
            self.remove_banner_custom_text(&id);
            return;
        }
        if let Some(toggle) = dom::closest(&target, "[data-toggle]") {
            let key = dom::get_attr_el(&toggle, "data-toggle").unwrap_or_default();
            self.toggle_switch(&key);
            return;
        }
        if let Some(power) = dom::closest(&target, "[data-power]") {
            let key = dom::get_attr_el(&power, "data-power").unwrap_or_default();
            self.close_power_menu();
            let (label, icon) = match key.as_str() {
                "reboot" => ("Reboot", "power"),
                "recovery" => ("Recovery boot", "refresh"),
                "bootloader" => ("Bootloader boot", "wrench"),
                "download" => ("Download mode", "download"),
                "edl" => ("EDL mode", "link"),
                _ => ("", "check"),
            };
            if label.is_empty() {
                return;
            }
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
            return;
        }
        if let Some(close) = dom::closest(&target, "[data-close]") {
            let kind = dom::get_attr_el(&close, "data-close").unwrap_or_default();
            match kind.as_str() {
                "sheet" => self.close_sheet(),
                "modal" => self.close_modal(),
                "power" => self.close_power_menu(),
                "search" => self.close_search(),
                "banner-menu" => self.close_banner_menu(),
                "egg-sheet" => self.close_egg_sheet(),
                "session" => self.close_session_summary(),
                "log-sheet" => self.close_log_sheet(),
                "safety-sheet" => self.close_safety_sheet(),
                "backup-sheet" => self.close_layer("backupSheetLayer"),
                "preset-sheet" => self.close_preset_sheet(),
                "timeline" => crate::benchmark::close_timeline(self),
                _ => {}
            }
            return;
        }
        if dom::closest(&target, "#modalConfirm").is_some() {
            self.confirm_modal();
            return;
        }
        if dom::closest(&target, "#modalCancel").is_some() {
            self.close_modal();
            return;
        }
        if dom::closest(&target, "#sortBtn").is_some() {
            self.open_choice("sort");
            return;
        }
        if let Some(option) = dom::closest(&target, "[data-sheet-value]") {
            let value = dom::get_attr_el(&option, "data-sheet-value").unwrap_or_default();
            self.apply_sheet_choice(&value);
            return;
        }
        if let Some(button) = dom::closest(&target, "[data-color-preset]") {
            let preset = dom::get_attr_el(&button, "data-color-preset").unwrap_or_default();
            self.apply_color_preset(&preset);
            self.push_color_scheme();
            self.toast(&format!("{preset} color scheme"), "palette");
            return;
        }
        if let Some(button) = dom::closest(&target, "[data-color-engine]") {
            let engine = dom::get_attr_el(&button, "data-color-engine").unwrap_or_default();
            self.set_color_engine(&engine);
            return;
        }
        if let Some(button) = dom::closest(&target, "[data-theme-choice]") {
            let theme = dom::get_attr_el(&button, "data-theme-choice").unwrap_or_default();
            self.appearance.theme = theme.clone();
            self.save_ui_text("theme", &theme);
            self.apply_appearance();
            let (message, icon) = match theme.as_str() {
                "light" => ("Light theme".to_string(), "sun"),
                "auto" => {
                    let resolved = data::auto_theme_for_hour(js_sys::Date::new_0().get_hours());
                    (format!("Auto theme · now {}", data::theme_label(resolved)), "clock")
                }
                "system" => ("System theme".to_string(), "contrast"),
                "black" => ("Black theme".to_string(), "circle-fill"),
                _ => ("Dark theme".to_string(), "moon"),
            };
            self.toast(&message, icon);
            return;
        }
        if let Some(button) = dom::closest(&target, "[data-palette]") {
            let palette_key = dom::get_attr_el(&button, "data-palette").unwrap_or_default();
            if palette_key == "photo" {
                let has_photo = !self.appearance.banner_photo.trim().is_empty();
                let matched = has_photo
                    && self.appearance.photo_palette.as_ref().is_some_and(|_| {
                        self.appearance.photo_palette_fp
                            == Some(crate::photo::photo_fingerprint(&self.appearance.banner_photo))
                    });
                if let Some(palette) = self.appearance.photo_palette.clone() {
                    if matched || !has_photo {
                        self.appearance.palette = "photo".into();
                        self.save_ui_text("palette", "photo");
                        self.apply_appearance();
                        self.toast(&format!("{} accent", palette.name), "palette");
                        return;
                    }
                }
                self.match_palette_from_photo();
                return;
            }
            self.appearance.palette = palette_key.clone();
            self.save_ui_text("palette", &palette_key);
            self.apply_appearance();
            self.toast(
                &format!("{} accent", data::palette(&palette_key).name),
                "palette",
            );
            return;
        }
        if let Some(button) = dom::closest(&target, "[data-corner]") {
            let corners = dom::get_attr_el(&button, "data-corner").unwrap_or_default();
            self.appearance.corners = corners.clone();
            self.save_ui_text("corners", &corners);
            self.apply_appearance();
            self.toast(
                &format!("{} corners", data::corner_label(&corners)),
                "smartphone",
            );
            return;
        }
        if let Some(button) = dom::closest(&target, "[data-nav-style]") {
            let style = dom::get_attr_el(&button, "data-nav-style").unwrap_or_default();
            self.appearance.nav_style = style.clone();
            self.save_ui_text("navStyle", &style);
            self.apply_appearance();
            self.toast(&format!("Navigation bar {style}"), "smartphone");
            return;
        }
        if let Some(button) = dom::closest(&target, "[data-tab-labels-choice]") {
            let labels = dom::get_attr_el(&button, "data-tab-labels-choice").unwrap_or_default();
            self.appearance.tab_labels = labels.clone();
            self.save_ui_text("tabLabels", &labels);
            self.apply_appearance();
            self.toast(&format!("Tab labels · {labels}"), "apps");
            return;
        }

        if let Some(option) = dom::closest(&target, "[data-bypass-node]") {
            let node = dom::get_attr_el(&option, "data-bypass-node").unwrap_or_default();
            if !node.is_empty() {
                self.parity.bypass_selected = node;
                self.render_bypass_nodes();
            }
            return;
        }

        let Some(action_el) = dom::closest(&target, "[data-action]") else {
            return;
        };
        let action = dom::get_attr_el(&action_el, "data-action").unwrap_or_default();
        match action.as_str() {
            "preview-info" => self.show_preview_info(),
            "refresh-readings" => {
                if host::present() {
                    self.refresh_host(false);
                } else if !onboard::app_mode() {
                    self.next_preview_sample();
                    self.toast("Demo readings refreshed", "refresh");
                } else {
                    self.toast("No device connected", "alert");
                }
            }
            "power" => self.open_power_menu(),
            "profile-choose" => {
                if self.auto_mode() {
                    self.toast(
                        "Auto Mode is choosing the profile. Turn it off in Preferences.",
                        "sparkles",
                    );
                } else {
                    self.open_choice("profile");
                }
            }
            "onboard-next" => self.onboard_next(),
            "onboard-back" => self.onboard_back(),
            "onboard-skip" => self.finish_onboard(),
            "onboard-check-root" => self.start_onboard_check(),
            "onboard-replay" => self.replay_onboard(),
            "open-channel" => onboard::open_external("https://t.me/ZeshArch"),
            "rescan" => {
                self.refresh_host(true);
                self.render_apps();
                self.toast(
                    &format!("Rescan complete · {} profiles", self.apps.len()),
                    "refresh",
                );
            }
            "guide" => self.show_guide(),
            "profile" => self.show_profile(),
            "edit-name" => self.prompt_display_name(),
            "device-info" => self.show_device_info(),
            "changelog" => self.show_changelog(),
            "licenses" => self.show_licenses(),
            "libraries" => self.show_libraries(),
            "backup" => self.export_backup(),
            "backup-export-json" => self.export_backup_json(),
            "backup-import-json" => self.pick_backup_file(),
            "retry-host" => self.retry_host(),
            "open-root-manager" => {
                if !host::open_root_manager() {
                    self.toast("Root manager not found", "alert");
                }
            }
            "start-daemon" => self.start_daemon(),
            "clear-cache" => self.confirm_clear_cache(),
            "reset-all" => self.confirm_reset_all(),
            "preset" => self.confirm_preset(),
            "uninstall-app" => self.confirm_uninstall(),
            "uninstall-self" => self.confirm_uninstall_self(),
            "app-more" => self.show_app_info(),
            "reset-tweaks" => self.confirm_reset_tweaks(),
            "reset-advanced" => self.confirm_reset_advanced(),
            "reset-appearance" => self.confirm_reset_appearance(),
            "reset-fpsgo" => self.reset_fpsgo(),
            "reset-governor" => self.reset_governor(),
            "reset-preferences" => self.confirm_reset_preferences(),
            "save-prefs-preset" => self.prompt_save_prefs_preset(),
            "reset-color" => self.reset_color(),
            "bypass-check" => self.start_bypass_scan(),
            "bypass-nodes" => self.load_bypass_nodes(),
            "bypass-apply" => self.apply_bypass_node(),
            "bypass-test" => self.test_bypass_node(),
            "banner-select" => self.pick_banner_photo(),
            "photo-palette-apply" => self.match_palette_from_photo(),
            "photo-palette-pick" => self.pick_photo_for_palette(),
            "banner-default" => self.use_default_banner(),
            "banner-reset" => self.reset_banner_layout(),
            "banner-text-add" => self.add_banner_custom_text(),
            "banner-undo" => self.undo_banner_edit(),
            "banner-redo" => self.redo_banner_edit(),
            "banner-menu" => {
                if self.suppress_banner_menu_once {
                    self.suppress_banner_menu_once = false;
                } else {
                    self.open_banner_menu();
                }
            }
            "egg-reset" => self.confirm_egg_reset(),
            "banner-menu-change" => {
                self.close_banner_menu();
                self.pick_banner_photo();
            }
            "banner-menu-edit" => {
                self.close_banner_menu();
                self.go("banner");
            }
            "banner-theme-picker" => self.toggle_banner_theme_panel(),
            "banner-font-add" => self.pick_banner_font(),
            "banner-type-reset" => {
                let key = self.banner_type_target();
                self.reset_banner_text_style(&key);
            }
            "clear-background" => self.clear_background(),
            "trim-now" => self.fs_trim_now(),
            "restart-service" => self.restart_service(),
            "save-log" => self.export_log(),
            "clear-logs" => self.confirm_clear_logs(),
            "disable-all-logs" => self.disable_all_logs(),
            "recent-log" => self.open_log_sheet(),
            "log-refresh" => self.refresh_log_tail(),
            "log-export" => self.export_log(),
            "safety-sheet" => self.open_safety_sheet(),
            "backup-open" => {
                self.open_layer("backupSheetLayer");
            }
            "safety-refresh" => self.refresh_safety_state(),
            "safety-doctor" => self.run_safety_doctor(),
            "safety-undo" => self.undo_last_config(),
            "safety-restore-stock" => self.confirm_restore_stock(),
            "safety-dry-run" => self.run_safety_dry_run(),
            "safety-bug-report" => self.share_bug_report(),
            "logging-refresh" => self.refresh_logging_status(),
            "experimental" => self.go("experimental"),
            "extras" => self.go("extras"),
            "search" => self.open_search(),
            "enter-game-space" => self.enter_game_space(),
            "exit-game-space" => self.exit_game_space(),
            "gs-profile" => self.open_choice("profile"),
            "gs-refresh" => self.open_choice("refresh"),
            "gs-dnd" => self.toggle_switch("dndGaming"),
            "gs-bypass" => self.toggle_switch("bypassEnabled"),
            "gs-view-games" => {
                self.gs_view = "games".into();
                self.render_gs_view();
            }
            "gs-view-settings" => {
                self.gs_view = "settings".into();
                self.render_gs_view();
            }
            "gs-settings-general" | "gs-settings-tweaks" | "gs-settings-appearance"
            | "gs-settings-about" | "gs-settings-recorder" | "gs-settings-automation" => {
                self.gs_settings_section = action
                    .strip_prefix("gs-settings-")
                    .unwrap_or("general")
                    .to_string();
                self.gs_view = "settings".into();
                self.render_gs_view();
                if self.gs_settings_section == "recorder" {
                    self.refresh_recorder();
                } else if self.gs_settings_section == "automation" {
                    self.render_automation();
                }
            }
            "recorder-start" => self.recorder_send("start"),
            "recorder-stop" => self.recorder_send("stop"),
            "recorder-refresh" => self.refresh_recorder(),
            "recorder-auto-toggle" => self.toggle_recorder_auto(),
            "recorder-export" => {
                let csv = dom::get_attr_el(&action_el, "data-csv").unwrap_or_default();
                self.export_recorder(&csv);
            }
            "bench-pick-a" => {
                let key = dom::get_attr_el(&action_el, "data-key").unwrap_or_default();
                crate::benchmark::pick_ab(self, "a", &key);
            }
            "bench-pick-b" => {
                let key = dom::get_attr_el(&action_el, "data-key").unwrap_or_default();
                crate::benchmark::pick_ab(self, "b", &key);
            }
            "bench-ab-clear" => crate::benchmark::clear_ab(self),
            "bench-timeline" => {
                let csv = dom::get_attr_el(&action_el, "data-csv").unwrap_or_default();
                crate::benchmark::open_timeline(self, &csv);
            }
            "timeline-share" => crate::benchmark::share_timeline(self),
            "soak-start" => {
                let minutes = dom::get_attr_el(&action_el, "data-minutes")
                    .and_then(|value| value.parse::<u32>().ok())
                    .unwrap_or(20);
                crate::benchmark::start_soak(self, minutes);
            }
            "soak-stop" => crate::benchmark::stop_soak(self),
            "soak-analyze" => crate::benchmark::analyze_latest_soak(self, true),
            "autotune-set" => {
                let field = dom::get_attr_el(&action_el, "data-field").unwrap_or_default();
                let value = dom::get_attr_el(&action_el, "data-value")
                    .and_then(|value| value.parse::<u32>().ok())
                    .unwrap_or(0);
                crate::benchmark::autotune_set(self, &field, value);
            }
            "autotune-plan" => crate::benchmark::autotune_build_plan(self),
            "autotune-run" => crate::benchmark::autotune_start_test(self),
            "autotune-apply" => crate::benchmark::autotune_apply(self),
            "preset-open" => self.open_preset_sheet(),
            "preset-preview-input" => {
                let raw = dom::input_value("#presetImportInput");
                crate::presets::preview_input(self, &raw);
            }
            "preset-apply" => crate::presets::apply_preview(self),
            "preset-discard" => {
                self.preset_preview = None;
                self.preset_error.clear();
                self.toast("Preset discard", "x");
                self.render_preset_sheet();
            }
            "preset-export-app" => {
                let pkg = dom::get_attr_el(&action_el, "data-pkg").unwrap_or_default();
                crate::presets::export_app(self, &pkg);
            }
            "preset-export-rule" => {
                let index = dom::get_attr_el(&action_el, "data-index")
                    .and_then(|value| value.parse::<usize>().ok())
                    .unwrap_or(usize::MAX);
                crate::presets::export_rule(self, index);
            }
            "preset-export-theme" => {
                let index = dom::get_attr_el(&action_el, "data-index")
                    .and_then(|value| value.parse::<usize>().ok())
                    .unwrap_or(usize::MAX);
                crate::presets::export_theme(self, index);
            }
            "preset-export-pack" => crate::presets::export_pack(self),
            "preset-sample-pack" => crate::presets::preview_sample_pack(self),
            "automation-add" => {
                let trigger = dom::get_attr_el(&action_el, "data-trigger").unwrap_or_default();
                self.automation_begin(&trigger);
            }
            "automation-run" => self.run_automation_tick(),
            "automation-preset" => {
                let preset = dom::get_attr_el(&action_el, "data-preset").unwrap_or_default();
                self.automation_add_preset(&preset);
            }
            "automation-test" => {
                let id = dom::get_attr_el(&action_el, "data-rule-id").unwrap_or_default();
                self.automation_test(&id);
            }
            "automation-toggle" => {
                let id = dom::get_attr_el(&action_el, "data-rule-id").unwrap_or_default();
                self.automation_toggle(&id);
            }
            "automation-delete" => {
                let id = dom::get_attr_el(&action_el, "data-rule-id").unwrap_or_default();
                self.automation_delete(&id);
            }
            "gs-open-apps" => {
                self.filter = "all".into();
                self.only_overridden = false;
                self.go("apps");
            }
            "save-theme-preset" => self.prompt_save_theme_preset(),
            "reset-overrides" => self.confirm_reset_overrides(),
            "session-tune" => self.tune_session_profile(),
            "session-close" => self.close_session_summary(),
            "gs-open-tweaks" => self.go("tweaks"),
            "gs-open-appearance" => self.go("appearance"),
            "gs-open-about" => {
                self.about_return = Some("gamespace".into());
                self.go("about");
            }
            "gs-wallpaper" => self.pick_banner_photo(),
            "gs-wallpaper-reset" => {
                self.use_default_banner();
                self.render_game_space();
            }
            "share" => self.share_app(),
            "social" => {
                let social = dom::get_attr_el(&action_el, "data-social").unwrap_or_else(|| "link".into());
                let (url, label) = match social.as_str() {
                    "Telegram" => ("https://t.me/ArchHavenDisc", "support group on Telegram"),
                    "ForkGitHub" => ("https://github.com/VzXen/Stellarium", "Stellarium on GitHub"),
                    "GitHub" => (
                        "https://github.com/VzXen/Stellarium/issues",
                        "Stellarium issue tracker",
                    ),
                    "OriginalGitHub" => {
                        ("https://github.com/Liliya2727/AZenith", "AZenith on GitHub")
                    }
                    "X" | "OriginalX" => ("https://x.com/Zexshia", "Zexshia on X"),
                    _ => ("", ""),
                };
                if url.is_empty() {
                    self.toast(&format!("No link configured for {social}"), "link");
                } else {
                    onboard::open_external(url);
                    self.toast(&format!("Opening {label}"), "external");
                }
            }
            _ => {}
        }
    }

    fn handle_pointerdown(&mut self, event: &PointerEvent) {
        self.start_banner_drag(event);
        self.start_egg_press(event);
    }

    fn handle_pointermove(&mut self, event: &PointerEvent) {
        self.move_banner_drag(event);
        self.move_egg_press(event);
    }

    fn handle_pointerup(&mut self) {
        self.end_banner_drag();
        self.end_egg_press();
    }

    fn handle_input(&mut self, input: &HtmlInputElement) {
        let id = input.id();
        match id.as_str() {
            "appSearch" => self.render_apps(),
            "globalSearch" => self.render_search(),
            "resSlider" => {
                let res = input.value().parse().unwrap_or(100.0);
                if let Some(app) = self.current_app_mut() {
                    app.res = res;
                }
                dom::set_text("#resValue", &format!("{res}%"));
                let help = self.res_help(res);
                dom::set_text("#resHelp", &help);
                dom::paint_range(input);
            }
            "fpsSlider" => {
                if let Some(app) = self.current_app_mut() {
                    app.fps = input.value().parse().unwrap_or(60.0);
                    dom::set_text("#fpsValue", &format!("{} fps", app.fps));
                }
                dom::paint_range(input);
            }
            "govOffset" => {
                let value =
                    ((input.value().parse::<f64>().unwrap_or(100.0) / 10.0).round() * 10.0)
                        .clamp(10.0, 100.0);
                self.parity
                    .governor
                    .insert("offset".into(), format!("{value:.0}"));
                self.render_governor();
            }
            "bypassThreshold" => {
                let limit: f64 = input.value().parse().unwrap_or(20.0);
                self.parity.bypass.threshold = limit.min(self.parity.bypass.cutoff - 5.0);
                self.render_bypass();
            }
            "cutOffLevel" => {
                let limit: f64 = input.value().parse().unwrap_or(80.0);
                self.parity.bypass.cutoff = limit.max(self.parity.bypass.threshold + 5.0);
                self.render_bypass();
            }
            "guardTemp" => {
                if self.prefs_slider_before.is_none() {
                    self.prefs_slider_before = Some(crate::prefs::pref_values(self));
                }
                self.parity.guard_temp = input.value().parse().unwrap_or(45.0);
                self.render_guard_controls();
                self.render_prefs_ui();
            }
            "guardBattery" => {
                if self.prefs_slider_before.is_none() {
                    self.prefs_slider_before = Some(crate::prefs::pref_values(self));
                }
                self.parity.guard_battery = input.value().parse().unwrap_or(15.0);
                self.render_guard_controls();
                self.render_prefs_ui();
            }
            "boostDuration" => {
                if self.prefs_slider_before.is_none() {
                    self.prefs_slider_before = Some(crate::prefs::pref_values(self));
                }
                self.parity.boost_duration = input.value().parse().unwrap_or(25.0);
                self.render_guard_controls();
                self.render_prefs_ui();
            }
            "colorR" => self.set_color_channel("red", input.value().parse().unwrap_or(1000.0)),
            "colorG" => self.set_color_channel("green", input.value().parse().unwrap_or(1000.0)),
            "colorB" => self.set_color_channel("blue", input.value().parse().unwrap_or(1000.0)),
            "colorSat" => {
                self.set_color_channel("saturation", input.value().parse().unwrap_or(1000.0))
            }
            "swappinessSlider" => {
                self.advanced.swappiness = input.value().parse().unwrap_or(60.0);
                self.render_advanced();
            }
            "navCorner" => {
                self.appearance.nav_radius = input
                    .value()
                    .parse::<f64>()
                    .unwrap_or(20.0)
                    .clamp(0.0, 28.0);
                self.save_ui_num("navRadius", self.appearance.nav_radius);
                self.apply_appearance();
            }
            "navSpacing" => {
                self.appearance.nav_spacing = input
                    .value()
                    .parse::<f64>()
                    .unwrap_or(100.0)
                    .clamp(0.0, 200.0);
                self.save_ui_num("navSpacing", self.appearance.nav_spacing);
                self.apply_appearance();
            }
            "navSize" => {
                self.appearance.nav_size = input
                    .value()
                    .parse::<f64>()
                    .unwrap_or(100.0)
                    .clamp(80.0, 140.0);
                self.save_ui_num("navSize", self.appearance.nav_size);
                self.apply_appearance();
            }
            "accentIntensity" => {
                self.appearance.accent_intensity = input
                    .value()
                    .parse::<f64>()
                    .unwrap_or(100.0)
                    .clamp(0.0, 200.0);
                self.save_ui_num("accentIntensity", self.appearance.accent_intensity);
                self.apply_appearance();
            }
            "textSize" => {
                self.appearance.text_size = input
                    .value()
                    .parse::<f64>()
                    .unwrap_or(100.0)
                    .clamp(85.0, 125.0);
                self.save_ui_num("textSize", self.appearance.text_size);
                self.apply_appearance();
            }
            "bannerGradient" => {
                self.appearance.gradient = input
                    .value()
                    .parse::<f64>()
                    .unwrap_or(50.0)
                    .clamp(0.0, 100.0);
                self.save_ui_num("gradient", self.appearance.gradient);
                self.apply_appearance();
            }
            "bannerTextSize" => {
                let key = self.banner_type_target();
                let size = input.value().parse().unwrap_or(100.0);
                self.begin_banner_slider_edit();
                self.set_banner_text_style(&key, None, Some(size));
            }
            "bannerCustomInput" => self.sync_banner_composer(),
            "bannerOpacity" => {
                let key = self.banner_type_target();
                let opacity = input.value().parse::<f64>().unwrap_or(100.0) / 100.0;
                self.begin_banner_slider_edit();
                self.set_banner_opacity(&key, opacity);
            }
            _ => {}
        }
    }

    fn handle_change(&mut self, input: &HtmlInputElement) {
        match input.id().as_str() {
            "resSlider" => {
                self.push_app_resolution();
                self.render_apps();
            }
            "fpsSlider" => {
                self.push_app_fps();
                self.render_apps();
            }
            "govOffset" => self.push_freq_offset(),
            "bypassThreshold" | "cutOffLevel" => self.push_bypass(),
            "guardTemp" | "guardBattery" | "boostDuration" => {
                let id = input.id();
                self.finish_pref_slider(id.as_str());
            }
            "swappinessSlider" => {
                host::set_pref("ui.swappiness", &format!("{:.0}", self.advanced.swappiness));
            }
            "colorR" | "colorG" | "colorB" | "colorSat" => self.push_color_scheme(),
            "navCorner" => self.save_ui_num("navRadius", self.appearance.nav_radius),
            "navSpacing" => self.save_ui_num("navSpacing", self.appearance.nav_spacing),
            "navSize" => self.save_ui_num("navSize", self.appearance.nav_size),
            "accentIntensity" => {
                self.save_ui_num("accentIntensity", self.appearance.accent_intensity)
            }
            "textSize" => self.save_ui_num("textSize", self.appearance.text_size),
            "bannerGradient" => self.save_ui_num("gradient", self.appearance.gradient),
            "bannerTextSize" => {
                let key = self.banner_type_target();
                let size = self.banner_text_style(&key).size;
                self.finish_banner_slider_edit();
                self.toast(&format!("Text size · {size}%"), "sliders");
            }
            "bannerOpacity" => self.finish_banner_slider_edit(),
            "bannerTextTarget" => self.sync_banner_type_controls(),
            "bannerFontSelect" => {
                let value = input.value();
                self.apply_banner_font_choice(&value);
            }
            "bannerFileInput" => self.handle_banner_file_input(),
            "bannerFontInput" => self.handle_banner_font_input(),
            "backupFileInput" => self.handle_backup_file_input(),
            _ => {}
        }
    }

    fn handle_select_change(&mut self, select: &HtmlSelectElement) {
        match select.id().as_str() {
            "bannerFontSelect" => {
                let value = select.value();
                self.apply_banner_font_choice(&value);
            }
            _ => {}
        }
    }

    fn apply_banner_font_choice(&mut self, value: &str) {
        let key = self.banner_type_target();
        self.finish_banner_slider_edit();
        self.set_banner_text_style(&key, Some(value.to_string()), None);
        let label = if let Some(id) = value.strip_prefix("font:") {
            self.appearance
                .banner_fonts
                .iter()
                .find(|font| font.id == id)
                .map(|font| font.name.clone())
                .unwrap_or_else(|| "Custom font".into())
        } else {
            match value {
                "sans" => "Google Sans".to_string(),
                "serif" => "Instrument Serif".to_string(),
                "mono" => "JetBrains Mono".to_string(),
                _ => "Default".to_string(),
            }
        };
        self.toast(&format!("Font · {label}"), "file-lines");
    }

    fn handle_keydown(&mut self, event: &KeyboardEvent) {
        let key = event.key();
        let modal_open = self.layer_open("modalLayer");
        let sheet_open = self.layer_open("sheetLayer");
        let power_open = self.layer_open("powerLayer");
        let search_open = self.layer_open("searchLayer");
        let banner_menu_open = self.layer_open("bannerMenuLayer");
        let egg_open = self.layer_open("eggSheetLayer");
        let session_open = self.layer_open("sessionLayer");
        let log_open = self.layer_open("logSheetLayer");
        let safety_open = self.layer_open("safetySheetLayer");
        let timeline_open = self.layer_open("timelineSheetLayer");

        if (event.ctrl_key() || event.meta_key()) && key.eq_ignore_ascii_case("k")
            && !modal_open
            && !sheet_open
            && !power_open
            && !banner_menu_open
            && !egg_open
            && !session_open
            && !log_open
            && !safety_open
            && !timeline_open
        {
            event.prevent_default();
            if search_open {
                self.close_search();
            } else {
                self.open_search();
            }
            return;
        }

        if (event.ctrl_key() || event.meta_key())
            && self.active_screen == "banner"
            && !self.banner_shortcut_blocked()
        {
            let lower = key.to_ascii_lowercase();
            if lower == "z" {
                event.prevent_default();
                if event.shift_key() {
                    self.redo_banner_edit();
                } else {
                    self.undo_banner_edit();
                }
                return;
            }
            if lower == "y" {
                event.prevent_default();
                self.redo_banner_edit();
                return;
            }
        }

        if key == "Escape" {
            if search_open {
                event.prevent_default();
                self.close_search();
                return;
            }
            if modal_open {
                event.prevent_default();
                self.close_modal();
                return;
            }
            if session_open {
                event.prevent_default();
                self.close_session_summary();
                return;
            }
            if log_open {
                event.prevent_default();
                self.close_log_sheet();
                return;
            }
            if safety_open {
                event.prevent_default();
                self.close_safety_sheet();
                return;
            }
            if timeline_open {
                event.prevent_default();
                crate::benchmark::close_timeline(self);
                return;
            }
            if sheet_open {
                event.prevent_default();
                self.close_sheet();
                return;
            }
            if egg_open {
                event.prevent_default();
                self.close_egg_sheet();
                return;
            }
            if power_open {
                event.prevent_default();
                self.close_power_menu();
                return;
            }
            if banner_menu_open {
                event.prevent_default();
                self.close_banner_menu();
                return;
            }
            if valid_layout_screen(&self.active_screen) && self.layout_editing {
                let screen = self.active_screen.clone();
                event.prevent_default();
                self.toggle_layout_editing(&screen);
                return;
            }
            if self.active_screen == "apps" {
                if let Some(search) = dom::by_id("appSearch") {
                    if let Some(input) = search.dyn_ref::<HtmlInputElement>() {
                        if !input.value().is_empty() {
                            input.set_value("");
                            self.render_apps();
                            return;
                        }
                    }
                }
            }
            if !self.is_main_screen() {
                event.prevent_default();
                self.go_back();
            }
            return;
        }

        if search_open && (key == "ArrowDown" || key == "ArrowUp") {
            event.prevent_default();
            self.move_search(if key == "ArrowDown" { 1 } else { -1 });
            return;
        }
        if search_open && key == "Enter" {
            if let Some(active) = dom::document().active_element() {
                if active.id() == "globalSearch" {
                    event.prevent_default();
                    self.open_search_entry(self.search_index);
                    return;
                }
            }
        }

        if key == "Enter" {
            if let Some(active) = dom::document().active_element() {
                if active.id() == "modalInput" {
                    event.prevent_default();
                    self.confirm_modal();
                    return;
                }
            }
        }

        if key == "Enter" || key == " " {
            if let Some(target) = event
                .target()
                .and_then(|target| target.dyn_into::<Element>().ok())
            {
                if let Some(banner) = dom::closest(&target, ".hero-banner") {
                    event.prevent_default();
                    let hour = js_sys::Date::new_0().get_hours();
                    if event.shift_key() && (hour >= 21 || hour < 4) {
                        self.trigger_wish_star(&banner);
                    } else {
                        self.open_banner_menu();
                    }
                    return;
                }
            }
        }

        if key != "Tab" {
            return;
        }
        let layer = if search_open {
            "searchLayer"
        } else if modal_open {
            "modalLayer"
        } else if session_open {
            "sessionLayer"
        } else if log_open {
            "logSheetLayer"
        } else if safety_open {
            "safetySheetLayer"
        } else if timeline_open {
            "timelineSheetLayer"
        } else if egg_open {
            "eggSheetLayer"
        } else if power_open {
            "powerLayer"
        } else if sheet_open {
            "sheetLayer"
        } else if banner_menu_open {
            "bannerMenuLayer"
        } else {
            return;
        };
        let Some(root) = dom::by_id(layer) else {
            return;
        };
        let focusables: Vec<Element> = dom::qsa_within(
            &root,
            "button:not([disabled]), input:not([disabled]), select:not([disabled]), textarea:not([disabled]), a[href], [tabindex]:not([tabindex='-1'])",
        )
        .into_iter()
        .filter(|el| !dom::has_class(el, "is-hidden") && !el.has_attribute("hidden"))
        .collect();
        if focusables.is_empty() {
            return;
        }
        let first = focusables.first().unwrap();
        let last = focusables.last().unwrap();
        let active = dom::document().active_element();
        if active.as_ref().map(|el| !root.contains(Some(el))).unwrap_or(true) {
            event.prevent_default();
            dom::focus_el(first);
        } else if event.shift_key()
            && active.as_ref().map(|el| el == first).unwrap_or(false)
        {
            event.prevent_default();
            dom::focus_el(last);
        } else if !event.shift_key()
            && active.as_ref().map(|el| el == last).unwrap_or(false)
        {
            event.prevent_default();
            dom::focus_el(first);
        }
    }

    fn is_main_screen(&self) -> bool {
        matches!(
            self.active_screen.as_str(),
            "home" | "apps" | "tweaks" | "more"
        )
    }

    fn inject_search_buttons(&self) {
        for screen in dom::qsa(".screen") {
            let actions = dom::qs_within(&screen, ".head-actions, .detail-actions").or_else(|| {
                let head = dom::qs_within(&screen, ".head-row")?;
                let div = dom::document().create_element("div").ok()?;
                let _ = div.set_attribute("class", "head-actions");
                head.append_child(&div).ok()?;
                Some(div)
            });
            let Some(actions) = actions else {
                continue;
            };
            if dom::qs_within(&actions, "[data-action='search']").is_some() {
                continue;
            }
            let Ok(button) = dom::document().create_element("button") else {
                continue;
            };
            let _ = button.set_attribute("type", "button");
            let _ = button.set_attribute("class", "icon-btn");
            let _ = button.set_attribute("data-action", "search");
            let _ = button.set_attribute("title", "Search (Ctrl K)");
            let _ = button.set_attribute("aria-label", "Search apps and settings");
            button.set_inner_html("<svg class=\"i\"><use href=\"#i-search\"></use></svg>");
            let _ = actions.insert_before(&button, actions.first_child().as_ref());
        }
    }

    pub fn go(&mut self, screen_id: &str) {
        if dom::by_id(&format!("screen-{screen_id}")).is_none() {
            return;
        }
        if self.layout_editing
            && (screen_id != self.active_screen || !valid_layout_screen(screen_id))
        {
            self.layout_editing = false;
            self.apply_layout_visibility();
        }
        if screen_id == "banner" && self.active_screen != "banner" {
            self.banner_return = self.active_screen.clone();
        }
        self.active_screen = screen_id.to_string();
        let detail = !matches!(
            screen_id,
            "home" | "apps" | "tweaks" | "more"
        );

        for screen in dom::qsa(".screen") {
            let data_screen = dom::get_attr_el(&screen, "data-screen").unwrap_or_default();
            dom::toggle_class(&screen, "is-active", data_screen == screen_id);
        }
        for tab in dom::qsa(".tab-item") {
            let active = dom::get_attr_el(&tab, "data-tab").as_deref() == Some(screen_id);
            dom::toggle_class(&tab, "is-active", active);
            if active {
                dom::set_attr_el(&tab, "aria-current", "page");
            } else {
                let _ = tab.remove_attribute("aria-current");
            }
        }
        if let Some(tabbar) = dom::by_id("tabbar") {
            dom::toggle_class(&tabbar, "is-detail-hidden", detail);
            dom::set_attr_el(&tabbar, "aria-hidden", if detail { "true" } else { "false" });
            if let Some(html) = tabbar.dyn_ref::<HtmlElement>() {
                html.set_inert(detail);
            }
        }
        if let Some(app) = dom::by_id("app") {
            dom::toggle_class(&app, "detail-mode", detail);
            app.set_scroll_top(0);
        }
        for rail in dom::qsa(".rail-item") {
            let active = dom::get_attr_el(&rail, "data-rail").as_deref() == Some(screen_id);
            dom::toggle_class(&rail, "is-active", active);
            if active {
                dom::set_attr_el(&rail, "aria-current", "page");
            } else {
                let _ = rail.remove_attribute("aria-current");
            }
        }
        if let Some(screen) = dom::by_id(&format!("screen-{screen_id}")) {
            screen.set_scroll_top(0);
        }
        if screen_id == "apps" {
            self.render_apps();
        }
        if screen_id == "banner" {
            self.sync_banner_controls();
        }
        if screen_id == "history" {
            self.render_session_history();
        }
        if screen_id == "archive" {
            self.render_archive();
        }
        if screen_id == "gamespace" {
            self.render_game_space();
            self.render_gs_view();
        }
        if screen_id == "extras" {
            self.refresh_extras_from_host();
        }
        if screen_id == "appearance" || screen_id == "gamespace" {
            self.update_clock();
        }
        if screen_id == "more" {
            self.update_uptime();
        }
        // Launcher icons load one per tick, and only for screens that show
        // them; leaving those screens cancels any queued tick.
        self.schedule_visible_icons();
    }

    pub fn go_back(&mut self) {
        if self.active_screen == "banner" {
            let target = self.banner_return.clone();
            self.go(&target);
            return;
        }
        let current = self.active_screen.clone();
        let parent: String = match current.as_str() {
            "app" => "apps".into(),
            "advanced" | "appearance" | "experimental" | "extras" | "history" => "more".into(),
            "about" => self.about_return.take().unwrap_or_else(|| "more".into()),
            "banner" => "appearance".into(),
            "archive" => "about".into(),
            "fpsgo" | "governor" | "bypass" | "color" | "preferences" => "tweaks".into(),
            _ => "home".into(),
        };
        self.go(&parent);
    }

    /// Handles one Android back press. Layers close first, then the current
    /// detail screen returns to its parent. Home does not consume the press so
    /// Android can leave the app normally.
    pub fn handle_back(&mut self) -> bool {
        if self.layer_open("searchLayer") {
            self.close_search();
            return true;
        }
        if self.layer_open("modalLayer") {
            self.close_modal();
            return true;
        }
        if self.layer_open("sessionLayer") {
            self.close_session_summary();
            return true;
        }
        if self.layer_open("logSheetLayer") {
            self.close_log_sheet();
            return true;
        }
        if self.layer_open("safetySheetLayer") {
            self.close_safety_sheet();
            return true;
        }
        if self.layer_open("timelineSheetLayer") {
            crate::benchmark::close_timeline(self);
            return true;
        }
        if self.layer_open("sheetLayer") {
            self.close_sheet();
            return true;
        }
        if self.layer_open("eggSheetLayer") {
            self.close_egg_sheet();
            return true;
        }
        if self.layer_open("powerLayer") {
            self.close_power_menu();
            return true;
        }
        if self.layer_open("bannerMenuLayer") {
            self.close_banner_menu();
            return true;
        }
        if self.onboard.visible {
            if self.onboard.step > 0 {
                self.onboard_back();
            }
            return true;
        }
        if valid_layout_screen(&self.active_screen) && self.layout_editing {
            let screen = self.active_screen.clone();
            self.toggle_layout_editing(&screen);
            return true;
        }
        if self.active_screen == "apps" {
            if let Some(search) = dom::by_id("appSearch") {
                if let Some(input) = search.dyn_ref::<HtmlInputElement>() {
                    if !input.value().is_empty() {
                        input.set_value("");
                        self.render_apps();
                        return true;
                    }
                }
            }
        }
        if self.active_screen.is_empty() || self.active_screen == "home" {
            return false;
        }
        self.go_back();
        true
    }

    pub fn go_rail(&mut self, screen_id: &str) {
        if screen_id == "app" {
            if let Some(app) = self.current_app() {
                let id = app.id.clone();
                self.open_app(&id);
            } else {
                self.go("apps");
            }
            return;
        }
        self.go(screen_id);
    }

    pub fn open_app(&mut self, id: &str) {
        self.open_app_from(id, None);
    }

    /// Opens App detail, optionally animating the tapped list icon into the
    /// hero icon (FLIP). `source` is the list icon's rect captured before the
    /// screen switched.
    pub fn open_app_from(&mut self, id: &str, source: Option<web_sys::DomRect>) {
        if !self.apps.iter().any(|app| app.id == id) {
            return;
        }
        self.current_app_id = Some(id.to_string());
        self.use_counter += 1;
        let counter = self.use_counter;
        self.last_used.insert(id.to_string(), counter);
        self.populate_app();
        self.render_apps();
        self.go("app");
        self.flip_app_icon(source);
    }

    /// Shared-element transition from the list icon rect to the hero `#appIcon`.
    fn flip_app_icon(&self, source: Option<web_sys::DomRect>) {
        let Some(source) = source else {
            return;
        };
        if self.appearance.reduce_motion {
            return;
        }
        if let Ok(Some(query)) = dom::window().match_media("(prefers-reduced-motion: reduce)") {
            if query.matches() {
                return;
            }
        }
        let Some(icon) = dom::by_id("appIcon") else {
            return;
        };
        let target = icon.get_bounding_client_rect();
        if source.width() <= 0.0
            || source.height() <= 0.0
            || target.width() <= 0.0
            || target.height() <= 0.0
        {
            return;
        }
        let dx = source.left() + source.width() / 2.0 - (target.left() + target.width() / 2.0);
        let dy = source.top() + source.height() / 2.0 - (target.top() + target.height() / 2.0);
        let sx = source.width() / target.width();
        let sy = source.height() / target.height();
        dom::set_style(&icon, "--flip-x", &format!("{dx:.1}px"));
        dom::set_style(&icon, "--flip-y", &format!("{dy:.1}px"));
        dom::set_style(&icon, "--flip-sx", &format!("{sx:.3}"));
        dom::set_style(&icon, "--flip-sy", &format!("{sy:.3}"));
        dom::remove_class(&icon, "is-flipping");
        // Restart the keyframes even when the same icon is opened twice.
        let _ = icon.get_bounding_client_rect();
        dom::add_class(&icon, "is-flipping");
        Timeout::new(480, || {
            if let Some(icon) = dom::by_id("appIcon") {
                dom::remove_class(&icon, "is-flipping");
            }
        })
        .forget();
    }

    pub fn toast(&mut self, message: &str, icon: &str) {
        self.show_toast(message, icon, None, 2_500);
    }

    pub fn toast_action(
        &mut self,
        message: &str,
        icon: &str,
        action_label: &str,
        action_id: &str,
        duration_ms: u32,
    ) {
        self.show_toast(message, icon, Some((action_label, action_id)), duration_ms);
    }

    fn show_toast(
        &mut self,
        message: &str,
        icon: &str,
        action: Option<(&str, &str)>,
        duration_ms: u32,
    ) {
        dom::set_text("#toastText", message);
        dom::set_attr("#toastIcon", "href", &format!("#i-{icon}"));
        let has_action = action.is_some();
        if let Some((label, id)) = action {
            dom::set_text("#toastAction", label);
            dom::set_attr("#toastAction", "data-toast-action", id);
            dom::set_hidden("#toastAction", false);
            self.toast_action_id = Some(id.to_string());
        } else {
            dom::set_text("#toastAction", "");
            dom::set_attr("#toastAction", "data-toast-action", "");
            dom::set_hidden("#toastAction", true);
            self.toast_action_id = None;
        }
        if let Some(toast) = dom::by_id("toast") {
            dom::add_class(&toast, "is-visible");
            dom::toggle_class(&toast, "has-action", has_action);
        }
        if let Some(timer) = self.toast_timer.take() {
            timer.cancel();
        }
        self.toast_timer = Timeout::new(duration_ms, || {
            crate::with_app_mut(|app| {
                if let Some(toast) = dom::by_id("toast") {
                    dom::remove_class(&toast, "is-visible");
                    dom::remove_class(&toast, "has-action");
                }
                dom::set_hidden("#toastAction", true);
                let had_action = app.toast_action_id.take().is_some();
                if had_action {
                    app.prefs_undo = None;
                }
            });
        })
        .into();
    }

    fn update_clock(&mut self) {
        let now = js_sys::Date::new_0();
        let hour = now.get_hours();
        let time = format!("{:02}:{:02}", hour, now.get_minutes());
        dom::set_text("#previewTime", &time);
        dom::set_text("#gsTime", &time);
        if self.appearance.theme == "auto" {
            // Cross the 06:00 / 18:00 boundary without waiting for a reload.
            let resolved = data::auto_theme_for_hour(hour);
            let current = dom::by_id("device")
                .and_then(|device| device.get_attribute("data-theme"))
                .unwrap_or_default();
            if current != resolved {
                self.apply_appearance();
            }
        }
        if self.host_cached {
            // Keep the "Last known" age label honest while the cached Home
            // waits for the live read to replace it.
            self.render_host_telemetry_view(false);
        }
        // The 30-second tick used to rewrite the banner theme, its controls and
        // four labels even when the hour bucket had not changed. Only refresh
        // them when the greeting, saved name or active banner theme differs.
        let greeting = Self::greeting_for_hour(hour);
        let greeting_stale = dom::by_id("homeGreeting")
            .and_then(|el| el.text_content())
            .as_deref()
            != Some(greeting);
        let name_stale = dom::by_id("homeUserName")
            .and_then(|el| el.text_content())
            .as_deref()
            != Some(self.more.display_name.as_str());
        let theme = self.current_banner_theme(hour as i32);
        let theme_stale = dom::by_id("device")
            .and_then(|device| device.get_attribute("data-banner-theme"))
            .as_deref()
            != Some(theme.as_str());
        if greeting_stale || name_stale || theme_stale {
            self.render_greeting();
        }
    }

    fn greeting_for_hour(hour: u32) -> &'static str {
        if (5..12).contains(&hour) {
            "Morning"
        } else if (12..17).contains(&hour) {
            "Afternoon"
        } else if (17..21).contains(&hour) {
            "Evening"
        } else {
            "Night"
        }
    }

    fn update_uptime(&mut self) {
        // The uptime cell only exists on Settings. Skip the per-second format
        // and DOM write while any other screen is showing; go("more") refreshes
        // it on entry.
        if self.active_screen != "more" {
            return;
        }
        let label = if host::present()
            && self.host_live
            && self.host.connected
            && self.host.uptime > 0
        {
            let uptime = self.host.uptime;
            let hours = uptime / 3600;
            let minutes = (uptime % 3600) / 60;
            let seconds = uptime % 60;
            format!("{hours}h {minutes}m {seconds}s")
        } else {
            // Never show a placeholder clock while the first live read is
            // pending, cached, or root is missing; the browser preview has no
            // device uptime to report either.
            "—".to_string()
        };
        dom::set_text("#deviceUptime", &label);
    }

    fn render_greeting(&self) {
        let hour = js_sys::Date::new_0().get_hours();
        self.apply_banner_theme(hour as f64);
        let greeting = Self::greeting_for_hour(hour);
        dom::set_text("#homeGreeting", greeting);
        dom::set_text("#previewGreeting", &format!("Good {},", greeting.to_lowercase()));
        dom::set_text("#homeUserName", &self.more.display_name);
    }

    pub fn layer_open(&self, id: &str) -> bool {
        dom::by_id(id)
            .map(|el| dom::has_class(&el, "is-open"))
            .unwrap_or(false)
    }

    pub(crate) fn open_layer(&mut self, id: &str) {
        if let Some(timer) = self.layer_timers.remove(id) {
            timer.cancel();
        }
        self.last_focus = dom::document().active_element();
        let Some(layer) = dom::by_id(id) else {
            return;
        };
        dom::remove_class(&layer, "is-open");
        dom::set_hidden_el(&layer, false);
        dom::set_attr_el(&layer, "aria-hidden", "false");
        let layer_clone = layer.clone();
        let timer = Timeout::new(16, move || {
            dom::add_class(&layer_clone, "is-open");
        });
        self.layer_timers.insert(id.to_string(), timer);
    }

    pub(crate) fn close_layer(&mut self, id: &str) {
        if let Some(timer) = self.layer_timers.remove(id) {
            timer.cancel();
        }
        let Some(layer) = dom::by_id(id) else {
            return;
        };
        dom::remove_class(&layer, "is-open");
        dom::set_attr_el(&layer, "aria-hidden", "true");
        let layer_clone = layer.clone();
        let timer = Timeout::new(380, move || {
            dom::set_hidden_el(&layer_clone, true);
        });
        self.layer_timers.insert(id.to_string(), timer);
        if let Some(focus) = self.last_focus.take() {
            if dom::is_connected(&focus) {
                dom::focus_el(&focus);
            }
        }
    }

    pub fn close_sheet(&mut self) {
        self.sheet_key = None;
        self.close_layer("sheetLayer");
    }

    pub fn close_modal(&mut self) {
        self.modal_action = None;
        self.pending_risky_toggle = None;
        self.pending_risky_preset = None;
        self.pending_prefs_group = None;
        self.close_layer("modalLayer");
    }

    pub fn open_log_sheet(&mut self) {
        self.log_tail_loading = true;
        self.log_tail_error.clear();
        self.render_log_sheet();
        if !self.layer_open("logSheetLayer") {
            self.open_layer("logSheetLayer");
        }
        Timeout::new(20, || {
            if let Some(target) = dom::qs("#logSheetLayer .log-actions .btn")
                .or_else(|| dom::qs("#logSheetLayer .sheet button"))
            {
                dom::focus_el(&target);
            }
        })
        .forget();
        self.refresh_log_tail();
    }

    pub fn close_log_sheet(&mut self) {
        self.close_layer("logSheetLayer");
    }

    /// Reads the bounded tail of the AZenith daemon log from the bridge. The
    /// sheet never invents lines: when the bridge is absent or the log file
    /// does not exist it says so.
    pub fn refresh_log_tail(&mut self) {
        self.log_tail_error.clear();
        if !host::present() {
            self.log_tail_available = false;
            self.log_tail_exists = false;
            self.log_tail_loading = false;
            self.log_tail_text.clear();
            self.log_tail_error = "Log tail is available in the Android app".into();
            self.render_log_sheet();
            return;
        }
        self.log_tail_loading = true;
        self.render_log_sheet();
        match host::log_tail() {
            Some(value) => {
                let available = value
                    .get("available")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(true);
                self.log_tail_available = available;
                self.log_tail_loading = false;
                let error = value
                    .get("error")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("")
                    .to_string();
                if available {
                    self.log_tail_exists = value
                        .get("exists")
                        .and_then(serde_json::Value::as_bool)
                        .unwrap_or(false);
                    self.log_tail_text = value
                        .get("text")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    if !self.log_tail_exists {
                        self.log_tail_error = error;
                    }
                } else {
                    self.log_tail_exists = false;
                    self.log_tail_text.clear();
                    self.log_tail_error = if error.is_empty() {
                        "Could not read the daemon log".into()
                    } else {
                        error
                    };
                }
            }
            None => {
                self.log_tail_available = false;
                self.log_tail_loading = false;
                self.log_tail_exists = false;
                self.log_tail_text.clear();
                self.log_tail_error = if self.host.root {
                    "Could not read the daemon log".into()
                } else {
                    "Root access is required to read the daemon log".into()
                };
            }
        }
        self.render_log_sheet();
    }

    /// Re-reads the live logging diagnostics after a manual Refresh tap.
    pub fn refresh_logging_status(&mut self) {
        self.apply_logging_status(host::logging_status());
        self.render_logging_status();
        if host::present() {
            if self.host.logging_available {
                self.toast("Logging status refreshed", "refresh");
            } else {
                self.toast("Logging status unavailable", "alert");
            }
        }
    }

    pub fn render_log_sheet(&self) {
        let has_text = self.log_tail_available
            && self.log_tail_exists
            && !self.log_tail_text.trim().is_empty();
        let status = if self.log_tail_loading {
            "Reading daemon log…"
        } else if !self.log_tail_available {
            if self.log_tail_error.is_empty() {
                "No logs yet"
            } else {
                self.log_tail_error.as_str()
            }
        } else if !self.log_tail_exists {
            "No logs yet"
        } else if !has_text {
            "Log file is empty"
        } else {
            "Tail of the AZenith daemon log"
        };
        dom::set_text("#logSheetStatus", status);
        dom::set_hidden("#logSheetText", !has_text);
        if has_text {
            dom::set_text("#logSheetText", &self.log_tail_text);
        }
        let show_empty = !has_text && !self.log_tail_loading;
        let empty_message = if !self.log_tail_available {
            if self.log_tail_error.is_empty() {
                "Log tail is available in the Android app."
            } else {
                self.log_tail_error.as_str()
            }
        } else if self.log_tail_exists {
            "The AZenith log file exists but has no lines yet."
        } else {
            "No logs yet. Lines appear here once the AZenith daemon writes a log file."
        };
        dom::set_hidden("#logSheetEmpty", !show_empty);
        if show_empty {
            dom::set_text("#logSheetEmpty", empty_message);
        }
    }

    fn open_power_menu(&mut self) {
        if self.layer_open("powerLayer") {
            return;
        }
        self.open_layer("powerLayer");
        if let Some(first) = dom::qs("#powerLayer .power-group .row") {
            dom::focus_el(&first);
        }
    }

    fn close_power_menu(&mut self) {
        self.close_layer("powerLayer");
    }

    fn toggle_switch(&mut self, key: &str) {
        match key {
            "appService" => {
                if let Some(app) = self.current_app_mut() {
                    app.service = !app.service;
                    let name = app.name.clone();
                    let on = app.service;
                    self.populate_app();
                    self.render_apps();
                    self.toast(
                        if on {
                            "Profile service active"
                        } else {
                            "Profile service paused"
                        },
                        "zap",
                    );
                    let _ = name;
                }
                if self.host.connected {
                    if let Some(app) = self.current_app() {
                        let pkg = app.pkg.clone();
                        let on = app.service;
                        let overrides = app.overrides.clone();
                        if on {
                            host::set_app_enabled(&pkg, true);
                            for (ui_key, ui_value) in overrides {
                                if let Some((config_key, config_value)) =
                                    host::app_override_to_config(&ui_key, &ui_value)
                                {
                                    host::set_app_config(&pkg, config_key, &config_value);
                                }
                            }
                        } else {
                            host::set_app_enabled(&pkg, false);
                        }
                    }
                }
            }
            "appBypass" => {
                if let Some(app) = self.current_app_mut() {
                    app.bypass = !app.bypass;
                    let name = app.name.clone();
                    let on = app.bypass;
                    app.overrides.insert(
                        "bypass".to_string(),
                        if on { "On" } else { "Off" }.to_string(),
                    );
                    self.sync_switches();
                    self.toast(&format!("Battery bypass {} for {name}", if on { "on" } else { "off" }), "battery");
                }
                if self.host.connected {
                    if let Some(app) = self.current_app() {
                        let pkg = app.pkg.clone();
                        let on = app.bypass;
                        host::set_app_config(
                            &pkg,
                            "bypass_charging",
                            if on { "true" } else { "false" },
                        );
                    }
                }
            }
            "appBoot" => {
                if let Some(app) = self.current_app_mut() {
                    app.boot = !app.boot;
                    let on = app.boot;
                    self.sync_switches();
                    self.toast(&format!("Start on boot {}", if on { "on" } else { "off" }), "power");
                }
                if let Some(app) = self.current_app() {
                    host::set_pref(
                        &format!("app.boot.{}", app.pkg),
                        if app.boot { "true" } else { "false" },
                    );
                }
            }
            "zram" => {
                self.tweaks.zram = !self.tweaks.zram;
                if !self.tweaks.zram {
                    self.tweaks.zram_writeback = false;
                }
                self.save_ui_pref("zram", self.tweaks.zram);
                self.save_ui_pref("zramWriteback", self.tweaks.zram_writeback);
                self.sync_switches();
                self.toast(
                    &format!("ZRAM {}", if self.tweaks.zram { "enabled" } else { "disabled" }),
                    "layers",
                );
            }
            "zramWriteback" => {
                if !self.tweaks.zram {
                    return;
                }
                self.tweaks.zram_writeback = !self.tweaks.zram_writeback;
                self.save_ui_pref("zramWriteback", self.tweaks.zram_writeback);
                self.sync_switches();
                self.toast(
                    &format!(
                        "ZRAM writeback {}",
                        if self.tweaks.zram_writeback { "on" } else { "off" }
                    ),
                    "download",
                );
            }
            "batterySaver" => {
                self.tweaks.battery_saver = !self.tweaks.battery_saver;
                let enabled = self.tweaks.battery_saver;
                host::set_low_power(enabled);
                self.save_ui_pref("batterySaver", enabled);
                // Flip the profile card and status notification immediately;
                // the daemon follows after its short debounce, and the delayed
                // poll below reconciles with the real daemon state.
                if host::present() && self.host.root {
                    if enabled && self.host.profile != 1 {
                        self.host.profile = 3;
                    } else if !enabled && self.host.profile == 3 {
                        self.host.profile = 2;
                    }
                    self.tweaks.thermal = match self.host.profile {
                        1 => "performance".to_string(),
                        3 => "battery".to_string(),
                        _ => "balanced".to_string(),
                    };
                    self.sync_status_notification();
                    self.render_tweaks();
                    self.render_parity_summaries();
                    self.render_game_space();
                    let timer = Timeout::new(1_800, || {
                        with_app_mut(|app| app.refresh_host(false));
                    });
                    self.layer_timers.insert("battery-saver-poll".into(), timer);
                }
                self.sync_switches();
                self.toast(
                    &format!(
                        "Battery saver {}",
                        if self.tweaks.battery_saver { "on" } else { "off" }
                    ),
                    "battery",
                );
            }
            "boost" => {
                self.advanced.boost = !self.advanced.boost;
                self.save_ui_pref("boost", self.advanced.boost);
                self.sync_switches();
                self.toast(
                    &format!("CPU boost {}", if self.advanced.boost { "on" } else { "off" }),
                    "gauge",
                );
            }
            "coreIsolation" => {
                self.advanced.core_isolation = !self.advanced.core_isolation;
                self.save_ui_pref("coreIsolation", self.advanced.core_isolation);
                self.sync_switches();
                self.toast(
                    &format!(
                        "Core isolation {}",
                        if self.advanced.core_isolation { "on" } else { "off" }
                    ),
                    "shield",
                );
            }
            "adb" => {
                self.advanced.adb = !self.advanced.adb;
                host::set_adb(self.advanced.adb);
                self.save_ui_pref("adb", self.advanced.adb);
                self.sync_switches();
                self.toast(
                    &format!(
                        "ADB over network {} · reboot required",
                        if self.advanced.adb { "on" } else { "off" }
                    ),
                    "link",
                );
            }
            "forceGpu" => {
                self.advanced.force_gpu = !self.advanced.force_gpu;
                self.save_ui_pref("forceGpu", self.advanced.force_gpu);
                self.sync_switches();
                self.toast(
                    &format!(
                        "Force GPU rendering {}",
                        if self.advanced.force_gpu { "on" } else { "off" }
                    ),
                    "image",
                );
            }
            "blurEffects" => {
                self.appearance.blur = !self.appearance.blur;
                self.save_ui_pref("blurEffects", self.appearance.blur);
                self.apply_appearance();
                self.toast(
                    &format!("Blur effects {}", if self.appearance.blur { "on" } else { "off" }),
                    "droplet",
                );
            }
            "motion" | "scrollAnimation" => {
                self.appearance.reduce_motion = !self.appearance.reduce_motion;
                self.save_ui_pref("motion", self.appearance.reduce_motion);
                self.apply_appearance();
                self.toast(
                    &format!(
                        "Scroll animation {}",
                        if self.appearance.reduce_motion { "off" } else { "on" }
                    ),
                    "wind",
                );
            }
            "navVibrant" => {
                self.appearance.nav_vibrant = !self.appearance.nav_vibrant;
                self.save_ui_pref("navVibrant", self.appearance.nav_vibrant);
                self.apply_appearance();
                self.toast(
                    &format!(
                        "Navbar vibrant colors {}",
                        if self.appearance.nav_vibrant { "on" } else { "off" }
                    ),
                    "palette",
                );
            }
            "bannerImage" => {
                self.appearance.banner = !self.appearance.banner;
                self.save_ui_pref("bannerImage", self.appearance.banner);
                self.apply_appearance();
                self.toast(
                    &format!(
                        "Banner image {}",
                        if self.appearance.banner { "on" } else { "off" }
                    ),
                    "image",
                );
            }
            _ => {
                if crate::prefs::is_pref_toggle(key) {
                    self.toggle_pref(key);
                    return;
                }
                if let Some(value) = self.parity.toggles.get_mut(key) {
                    let previous = *value;
                    let on = !previous;
                    *value = on;
                    if !self.push_toggle(key, on) {
                        if let Some(slot) = self.parity.toggles.get_mut(key) {
                            *slot = previous;
                        }
                        self.sync_switches();
                        self.toast(
                            &format!("Could not apply {}", data::toggle_label(key)),
                            "alert",
                        );
                        if self.host.connected {
                            self.refresh_host(false);
                        }
                        return;
                    }
                    if key == "showAppIcon" {
                        host::set_launcher_icon(on);
                        self.save_ui_pref("showAppIcon", on);
                    }
                    if key == "gameSpaceShortcut" {
                        host::set_game_space_shortcut(on);
                        self.save_ui_pref("gameSpaceShortcut", on);
                    }
                    if key == "toastNotifications" || key == "profileNotifications" {
                        // Mirror the daemon switch into app-local preferences so
                        // the native receiver and Android toast honour it even
                        // while the WebView is suspended.
                        self.save_ui_pref(key, on);
                    }
                    self.sync_switches();
                    if key == "fpsgoEnabled" || key == "fpsgoGed" {
                        if key == "fpsgoEnabled" {
                            // The daemon's fixed path is missing on some MediaTek
                            // kernels. Write every known force_onoff location
                            // directly so the switch still takes effect.
                            let wrote = host::set_fpsgo(on);
                            if !wrote && self.host.root {
                                self.toast(
                                    "FPSGO force node is not available on this kernel",
                                    "alert",
                                );
                            }
                        }
                        if key == "fpsgoEnabled" && self.host.connected {
                            // Read the node back so the status chip reflects the
                            // kernel, not the switch we just flipped.
                            self.refresh_host(false);
                        }
                        self.render_parity_summaries();
                    }
                    if key == "gameSpaceShortcut" {
                        self.render_apps();
                    }
                    if key == "dndGaming" || key == "bypassEnabled" || key == "gameLaunchBoost" {
                        self.render_game_space();
                    }
                    if key == "disableAutoMode" {
                        // Home shows the profile as read-only while Auto Mode
                        // owns it, so refresh the card immediately.
                        self.render_tweaks();
                        self.render_game_space();
                    }
                    if key == "thermalGuard" || key == "gameLaunchBoost" {
                        self.render_guard_controls();
                    }
                    self.toast(
                        &format!("{} {}", data::toggle_label(key), if on { "on" } else { "off" }),
                        if on { "check" } else { "minus" },
                    );
                }
            }
        }
    }

    /* ------------------------------------------------------------------ */
    /* Parity actions                                                     */
    /* ------------------------------------------------------------------ */

    /// Palette currently applied to the shell, including the sampled photo
    /// palette when `"photo"` is selected.
    pub fn active_palette(&self) -> data::Palette {
        if self.appearance.palette == "photo" {
            if let Some(palette) = &self.appearance.photo_palette {
                return palette.clone();
            }
        }
        data::palette(&self.appearance.palette)
    }

    pub(crate) fn save_ui_pref(&self, key: &str, value: bool) {
        host::set_pref(
            &format!("ui.{key}"),
            if value { "true" } else { "false" },
        );
    }

    fn pref_bool(&self, key: &str) -> bool {
        self.prefs
            .get(key)
            .map(|value| matches!(value.as_str(), "true" | "1" | "on"))
            .unwrap_or(false)
    }

    fn layout_row_hidden(&self, screen: &str, id: &str) -> bool {
        self.pref_bool(&format!("ui.hideRow.{screen}.{id}"))
    }

    fn layout_section_hidden(&self, screen: &str, key: &str) -> bool {
        self.pref_bool(&format!("ui.hideSection.{screen}.{key}"))
    }

    /// Mirrors the visibility preferences of Tweaks and Settings onto the DOM.
    /// Hidden rows and sections collapse only outside customize mode; while
    /// editing they stay visible (dimmed) with a Show affordance so they can
    /// be restored.
    pub fn apply_layout_visibility(&self) {
        for screen_id in ["tweaks", "more"] {
            let Some(screen) = dom::by_id(&format!("screen-{screen_id}")) else {
                continue;
            };
            let editing = self.layout_editing && self.active_screen == screen_id;
            let label_screen = layout_screen_label(screen_id);
            dom::toggle_class(&screen, "is-layout-editing", editing);
            for button in dom::qsa(&format!("[data-layout-edit='{screen_id}']")) {
                if button.class_list().contains("layout-edit-btn") {
                    dom::set_attr_el(
                        &button,
                        "aria-pressed",
                        if editing { "true" } else { "false" },
                    );
                    let aria = if editing {
                        format!("Done customizing {label_screen} layout")
                    } else {
                        format!("Customize {label_screen} layout")
                    };
                    dom::set_attr_el(&button, "aria-label", &aria);
                    dom::set_attr_el(
                        &button,
                        "title",
                        if editing { "Done" } else { "Customize layout" },
                    );
                }
            }
            for row in dom::qsa_within(&screen, "[data-hide-row]") {
                let id = dom::get_attr_el(&row, "data-hide-row").unwrap_or_default();
                let hidden = !id.is_empty() && self.layout_row_hidden(screen_id, &id);
                dom::toggle_class(&row, "is-layout-hidden", hidden);
            }
            for wrapper in dom::qsa_within(&screen, "[data-layout-section]") {
                let key = dom::get_attr_el(&wrapper, "data-layout-section").unwrap_or_default();
                let hidden = !key.is_empty() && self.layout_section_hidden(screen_id, &key);
                dom::toggle_class(&wrapper, "is-layout-hidden", hidden);
                let label = dom::qs_within(&wrapper, "h2")
                    .and_then(|heading| heading.text_content())
                    .map(|text| text.trim().to_string())
                    .filter(|text| !text.is_empty())
                    .unwrap_or_else(|| key.clone());
                for button in dom::qsa_within(&wrapper, "[data-section-hide-toggle]") {
                    dom::set_attr_el(
                        &button,
                        "aria-pressed",
                        if hidden { "true" } else { "false" },
                    );
                    let aria = format!("{} {} section", if hidden { "Show" } else { "Hide" }, label);
                    dom::set_attr_el(&button, "aria-label", &aria);
                    dom::set_attr_el(&button, "title", &aria);
                }
                let rows = dom::qsa_within(&wrapper, "[data-hide-row]");
                let empty = !rows.is_empty()
                    && rows.iter().all(|row| dom::has_class(row, "is-layout-hidden"));
                dom::toggle_class(&wrapper, "is-layout-empty", empty);
            }
            let hidden_rows = dom::qsa_within(&screen, "[data-hide-row].is-layout-hidden").len();
            let hidden_sections =
                dom::qsa_within(&screen, "[data-layout-section].is-layout-hidden").len();
            if let Some(button) = dom::qs(&format!("[data-layout-show-all='{screen_id}']")) {
                if hidden_rows + hidden_sections == 0 {
                    dom::set_attr_el(&button, "disabled", "");
                } else {
                    let _ = button.remove_attribute("disabled");
                }
            }
        }
    }

    fn toggle_layout_editing(&mut self, screen: &str) {
        if !valid_layout_screen(screen) || self.active_screen != screen {
            return;
        }
        self.layout_editing = !self.layout_editing;
        self.apply_layout_visibility();
        if self.layout_editing {
            self.toast("Tap a row or section to hide it", "edit");
        } else {
            self.toast("Layout saved", "check");
        }
    }

    fn toggle_layout_row(&mut self, screen: &str, id: &str) {
        if !valid_layout_screen(screen) || !valid_layout_key(id) {
            return;
        }
        let Some(row) = dom::qs(&format!("#screen-{screen} [data-hide-row='{id}']")) else {
            return;
        };
        let label = dom::qs_within(&row, ".row-title")
            .or_else(|| dom::qs_within(&row, ".governor-copy strong"))
            .and_then(|el| el.text_content())
            .map(|text| text.trim().to_string())
            .filter(|text| !text.is_empty())
            .unwrap_or_else(|| id.to_string());
        let hidden = !self.layout_row_hidden(screen, id);
        self.prefs.insert(
            format!("ui.hideRow.{screen}.{id}"),
            if hidden { "true" } else { "false" }.to_string(),
        );
        self.save_ui_pref(&format!("hideRow.{screen}.{id}"), hidden);
        self.apply_layout_visibility();
        self.toast(
            &format!("{} {}", label, if hidden { "hidden" } else { "shown" }),
            if hidden { "eye-off" } else { "eye" },
        );
    }

    fn toggle_layout_section(&mut self, screen: &str, key: &str) {
        if !valid_layout_screen(screen) || !valid_layout_key(key) {
            return;
        }
        let Some(wrapper) = dom::qs(&format!("#screen-{screen} [data-layout-section='{key}']")) else {
            return;
        };
        let label = dom::qs_within(&wrapper, "h2")
            .and_then(|el| el.text_content())
            .map(|text| text.trim().to_string())
            .filter(|text| !text.is_empty())
            .unwrap_or_else(|| key.to_string());
        let hidden = !self.layout_section_hidden(screen, key);
        self.prefs.insert(
            format!("ui.hideSection.{screen}.{key}"),
            if hidden { "true" } else { "false" }.to_string(),
        );
        self.save_ui_pref(&format!("hideSection.{screen}.{key}"), hidden);
        self.apply_layout_visibility();
        self.toast(
            &format!("{} section {}", label, if hidden { "hidden" } else { "shown" }),
            if hidden { "eye-off" } else { "eye" },
        );
    }

    fn show_all_layout_items(&mut self, screen: &str) {
        if !valid_layout_screen(screen) {
            return;
        }
        let row_prefix = format!("ui.hideRow.{screen}.");
        let section_prefix = format!("ui.hideSection.{screen}.");
        let hidden_keys: Vec<String> = self
            .prefs
            .iter()
            .filter(|(key, value)| {
                (key.starts_with(&row_prefix) || key.starts_with(&section_prefix))
                    && matches!(value.as_str(), "true" | "1" | "on")
            })
            .map(|(key, _)| key.clone())
            .collect();
        if hidden_keys.is_empty() {
            return;
        }
        for key in hidden_keys {
            self.prefs.insert(key.clone(), "false".into());
            if let Some(suffix) = key.strip_prefix("ui.") {
                self.save_ui_pref(suffix, false);
            }
        }
        self.apply_layout_visibility();
        self.toast(
            if screen == "more" {
                "All settings shown"
            } else {
                "All tweaks shown"
            },
            "check",
        );
    }

    pub(crate) fn save_ui_text(&self, key: &str, value: &str) {
        host::set_pref(&format!("ui.{key}"), value);
    }

    pub(crate) fn save_ui_num(&self, key: &str, value: f64) {
        host::set_pref(&format!("ui.{key}"), &format!("{value:.0}"));
    }

    fn retry_host(&mut self) {
        let granted = host::retry_root();
        self.refresh_host(true);
        self.toast(
            if granted {
                "Root granted"
            } else {
                "Root still unavailable — allow Stellarium in KernelSU"
            },
            if granted { "check" } else { "lock" },
        );
    }

    fn start_daemon(&mut self) {
        if host::present() {
            self.restart_daemon("Starting the daemon…");
        } else {
            self.toast("Could not start the daemon", "alert");
        }
    }

    fn export_backup(&mut self) {
        match host::export_backup() {
            Some(path) => self.toast(
                &format!("Backup saved · {}", file_name(&path)),
                "cloud",
            ),
            None if !host::present() => {
                self.toast("Backup is available in the Android app", "cloud")
            }
            None => self.toast("Backup failed — root or storage unavailable", "alert"),
        }
    }

    fn export_log(&mut self) {
        match host::export_log() {
            Some(path) => self.toast(&format!("Log saved · {}", file_name(&path)), "download"),
            None if !host::present() => {
                self.toast("Log export is available in the Android app", "download")
            }
            None => self.toast("Log export failed — root required", "alert"),
        }
    }

    fn fs_trim_now(&mut self) {
        let ok = host::fs_trim();
        self.toast(
            &if ok {
                "Filesystem trim started"
            } else if host::present() {
                "Trim failed — daemon offline"
            } else {
                "Trim needs the Android app"
            },
            "check",
        );
    }

    fn clear_background(&mut self) {
        let ok = host::clear_background();
        self.toast(
            &if ok {
                "Background apps cleared"
            } else if host::present() {
                "Clear failed — daemon offline"
            } else {
                "Clear needs the Android app"
            },
            "trash",
        );
    }

    fn restart_service(&mut self) {
        if host::present() {
            self.restart_daemon("Restarting the daemon…");
        } else {
            self.toast("Restart needs the Android app", "refresh");
        }
    }

    /// Asks the Android bridge to stop and start the AZenith service, then
    /// waits for its background status so the toast only claims success once
    /// a fresh daemon PID reports `running`.
    fn restart_daemon(&mut self, pending: &str) {
        if self.restart_pending {
            self.toast("Restart already in progress…", "refresh");
            return;
        }
        if !host::restart_service() {
            self.toast("Restart failed — check root", "alert");
            return;
        }
        self.restart_pending = true;
        self.toast(pending, "refresh");
        self.poll_restart(0);
    }

    fn poll_restart(&mut self, attempt: u32) {
        // Older shells only expose restartService() without a status method;
        // keep their accepted/denied answer as the final result.
        let Some(state) = host::restart_state() else {
            self.restart_pending = false;
            self.toast("Stellarium daemon restarted", "check");
            self.refresh_host(true);
            return;
        };
        let done = state
            .get("done")
            .and_then(|value| value.as_bool())
            .unwrap_or(false);
        if done {
            let ok = state
                .get("ok")
                .and_then(|value| value.as_bool())
                .unwrap_or(false);
            self.restart_pending = false;
            if ok {
                self.toast("Stellarium daemon restarted", "check");
                self.refresh_host(true);
            } else {
                let message = state
                    .get("message")
                    .and_then(|value| value.as_str())
                    .unwrap_or("");
                if message.is_empty() {
                    self.toast("Restart failed — daemon did not report running", "alert");
                } else {
                    self.toast(&format!("Restart failed · {message}"), "alert");
                }
            }
            return;
        }
        if attempt >= 220 {
            self.restart_pending = false;
            self.toast("Restart timed out — daemon did not report running", "alert");
            return;
        }
        let next = attempt + 1;
        Timeout::new(250, move || {
            with_app_mut(|app| app.poll_restart(next));
        })
        .forget();
    }

    fn enter_game_space(&mut self) {
        if host::present() && host::open_game_space() {
            return;
        }
        self.go("gamespace");
    }

    fn exit_game_space(&mut self) {
        if host::present() {
            host::close_app();
        }
        self.go("home");
    }

    fn start_bypass_scan(&mut self) {
        if !host::present() {
            self.toast("Charge scan needs the Android app", "shield");
            return;
        }
        if self.parity.bypass_running {
            self.toast("A charge scan is already running", "clock");
            return;
        }
        if !host::bypass_scan() {
            self.toast("Could not start the scan — grant root", "lock");
            return;
        }
        self.parity.bypass_running = true;
        self.parity.bypass_done = false;
        self.parity.bypass_message = "Scanning charge nodes…".into();
        self.render_bypass();
        self.toast("Charge compatibility scan started", "shield");
        self.schedule_bypass_poll();
    }

    fn load_bypass_nodes(&mut self) {
        if !host::present() {
            self.toast("Node list needs the Android app", "shield");
            return;
        }
        if self.parity.bypass_running || !host::bypass_nodes() {
            self.toast("Could not list charge nodes", "alert");
            return;
        }
        self.parity.bypass_running = true;
        self.parity.bypass_message = "Reading kernel charge nodes…".into();
        self.render_bypass();
        self.schedule_bypass_poll();
    }

    fn selected_bypass_node(&self) -> String {
        let picked = self.parity.bypass_selected.trim();
        if !picked.is_empty() {
            return picked.to_string();
        }
        let known = self.parity.bypass_node.trim();
        if !known.is_empty() {
            return known.to_string();
        }
        self.parity
            .bypass_nodes
            .first()
            .map(|(name, _)| name.clone())
            .unwrap_or_default()
    }

    fn test_bypass_node(&mut self) {
        let node = self.selected_bypass_node();
        if node.is_empty() {
            self.toast("Pick a charge node first", "info");
            return;
        }
        if !host::bypass_test(&node) {
            self.toast("Could not start the node test", "alert");
            return;
        }
        self.parity.bypass_running = true;
        self.parity.bypass_message = format!("Testing {node}…");
        self.render_bypass();
        self.schedule_bypass_poll();
    }

    fn apply_bypass_node(&mut self) {
        let node = self.selected_bypass_node();
        if node.is_empty() {
            self.toast("Pick a charge node first", "info");
            return;
        }
        if !host::bypass_apply(&node) {
            self.toast("Could not save the charge node", "alert");
            return;
        }
        self.parity.bypass_node = node.clone();
        self.parity.bypass_selected = node;
        self.parity.bypass_message = "Charge node saved to the daemon config.".into();
        self.render_bypass();
        self.toast("Charge node applied", "check");
        self.refresh_host(true);
    }

    fn schedule_bypass_poll(&mut self) {
        let timer = Timeout::new(1200, || {
            with_app_mut(|app| app.poll_bypass());
        });
        self.layer_timers.insert("bypass-poll".into(), timer);
    }

    fn poll_bypass(&mut self) {
        let Some(state) = host::bypass_state() else {
            self.parity.bypass_running = false;
            return;
        };
        let running = state
            .get("running")
            .and_then(|value| value.as_bool())
            .unwrap_or(false);
        let done = state
            .get("done")
            .and_then(|value| value.as_bool())
            .unwrap_or(false);
        let mode = state
            .get("mode")
            .and_then(|value| value.as_str())
            .unwrap_or("");
        let node = state
            .get("node")
            .and_then(|value| value.as_str())
            .unwrap_or("");
        let output = state
            .get("output")
            .and_then(|value| value.as_str())
            .unwrap_or("");

        if let Some(items) = state.get("nodes").and_then(|value| value.as_array()) {
            let nodes: Vec<(String, String)> = items
                .iter()
                .filter_map(|item| {
                    let name = item.get("name")?.as_str()?.to_string();
                    if name.is_empty() {
                        return None;
                    }
                    let path = item
                        .get("path")
                        .and_then(|value| value.as_str())
                        .unwrap_or("")
                        .to_string();
                    Some((name, path))
                })
                .collect();
            let definitive = done && mode == "nodes";
            if definitive {
                self.parity.bypass_nodes_scanned = true;
            }
            if !nodes.is_empty() || definitive {
                self.parity.bypass_nodes = nodes;
                self.render_bypass_nodes();
            }
        }

        self.parity.bypass_running = running;
        self.parity.bypass_done = done;
        if !node.is_empty() {
            self.parity.bypass_node = node.to_string();
            self.parity.bypass_selected = node.to_string();
        }
        if done {
            if !node.is_empty() {
                self.parity.bypass_message =
                    format!("Found a working node: {node}. Tap Apply to save it.");
                self.toast(&format!("Working node found: {node}"), "check");
            } else if mode == "nodes" {
                self.parity.bypass_message = format!(
                    "{} charge node{} detected. Pick one and apply it.",
                    self.parity.bypass_nodes.len(),
                    if self.parity.bypass_nodes.len() == 1 { "" } else { "s" }
                );
            } else if mode == "test" {
                self.parity.bypass_message =
                    "Node is not compatible. Try another candidate.".into();
                self.toast("Node test failed", "alert");
            } else if !output.is_empty() {
                self.parity.bypass_message = summarize_output(output);
                self.toast("Charge scan finished — no working node", "alert");
            } else {
                self.parity.bypass_message = "Scan finished with no output.".into();
            }
        } else if !output.is_empty() {
            self.parity.bypass_message = summarize_output(output);
        }
        self.render_bypass();
        if running {
            self.schedule_bypass_poll();
        } else if done {
            self.refresh_host(true);
        }
    }

    fn share_app(&self) {
        let url = dom::window().location().href().unwrap_or_default();
        modals::copy_text(
            &url,
            "Prototype link copied",
            "The prototype URL is in your address bar",
        );
    }
}

fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

fn summarize_output(raw: &str) -> String {
    let line = raw
        .lines()
        .rev()
        .find(|line| !line.trim().is_empty())
        .unwrap_or("")
        .trim();
    if line.chars().count() > 140 {
        format!("{}…", line.chars().take(140).collect::<String>())
    } else {
        line.to_string()
    }
}
