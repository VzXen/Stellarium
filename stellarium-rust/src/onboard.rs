//! First-run welcome flow.
//!
//! Mirrors the native AZenith "Get started" pass: welcome, root check, a few
//! basic preferences, then a ready screen. The web build can replay it from
//! About > Setup so the flow stays inspectable without an Android shell.

use gloo_timers::callback::Timeout;
use wasm_bindgen::JsCast;

use crate::dom;
use crate::host;
use crate::state::App;
use crate::with_app_mut;

const STORAGE_KEY: &str = storage_key!("onboarded");
const LAST_STEP: u8 = 3;

pub fn app_mode() -> bool {
    let search = dom::window().location().search().unwrap_or_default();
    let agent = dom::window().navigator().user_agent().unwrap_or_default();
    search.contains("app=1")
        || agent.contains("StellariumApp")
        || dom::document()
            .document_element()
            .map(|root| root.has_attribute("data-app-mode"))
            .unwrap_or(false)
}

fn stored_done() -> bool {
    dom::window()
        .local_storage()
        .ok()
        .flatten()
        .and_then(|storage| storage.get_item(STORAGE_KEY).ok().flatten())
        .map(|value| value == "1" || value == "true")
        .unwrap_or(false)
}

fn pref_done(prefs: &std::collections::HashMap<String, String>) -> bool {
    prefs
        .get("ui.onboarded")
        .map(|value| value == "1" || value == "true")
        .unwrap_or(false)
}

fn store_done(done: bool) {
    if let Ok(Some(storage)) = dom::window().local_storage() {
        if done {
            let _ = storage.set_item(STORAGE_KEY, "1");
        } else {
            let _ = storage.remove_item(STORAGE_KEY);
        }
    }
    host::set_pref("ui.onboarded", if done { "true" } else { "false" });
}

/// Opens a link in the Android browser, falling back to a new web tab.
pub fn open_external(url: &str) {
    if host::open_url(url) {
        return;
    }
    let _ = dom::window().open_with_url_and_target(url, "_blank");
}

impl App {
    pub fn init_onboard(&mut self) {
        let search = dom::window().location().search().unwrap_or_default();
        if search.contains("screen=gamespace") {
            self.onboard.visible = false;
            self.render_onboard();
            return;
        }
        let forced = search.contains("onboard=1");
        let skipped = search.contains("onboard=0") || search.contains("skip-onboard=1");
        let show = if forced {
            true
        } else if skipped {
            false
        } else {
            app_mode() && !stored_done() && !pref_done(&self.prefs)
        };
        self.onboard.visible = show;
        self.onboard.step = 0;
        self.onboard.root = if show {
            self.host.root.then_some(true)
        } else {
            None
        };
        self.onboard.checking = false;
        self.render_onboard();
    }

    pub fn render_onboard(&self) {
        dom::set_hidden("#onboard", !self.onboard.visible);
        if !self.onboard.visible {
            return;
        }

        for page in dom::qsa("[data-onboard-page]") {
            let index = dom::get_attr_el(&page, "data-onboard-page")
                .and_then(|raw| raw.parse::<u8>().ok())
                .unwrap_or(0);
            dom::toggle_class(&page, "is-active", index == self.onboard.step);
        }
        for dot in dom::qsa("[data-onboard-goto]") {
            let index = dom::get_attr_el(&dot, "data-onboard-goto")
                .and_then(|raw| raw.parse::<u8>().ok())
                .unwrap_or(0);
            let active = index == self.onboard.step;
            dom::toggle_class(&dot, "is-active", active);
            dom::set_attr_el(&dot, "aria-current", if active { "step" } else { "false" });
        }

        dom::set_hidden("#onboardBack", self.onboard.step == 0);
        dom::set_text(
            "#onboardNext",
            if self.onboard.step == LAST_STEP {
                "Enter Stellarium"
            } else {
                "Next"
            },
        );

        self.render_onboard_root();
        self.render_onboard_setup();
        self.render_onboard_summary();
        self.sync_switches();
    }

    fn render_onboard_root(&self) {
        let (class, body) = if self.onboard.checking {
            (
                "is-checking",
                format!(
                    "{}<span class=\"onboard-spinner\" aria-hidden=\"true\"></span><span><strong>Checking root access</strong><small>Waiting for the superuser grant.</small></span>",
                    dom::mascot_svg("curious", "onboard-mascot")
                ),
            )
        } else {
            match self.onboard.root {
                Some(true) => (
                    "is-ok",
                    format!(
                        "{}<span><strong>Root access granted</strong><small>The AZenith daemon is reachable.</small></span>",
                        dom::mascot_svg("happy", "onboard-mascot")
                    ),
                ),
                Some(false) => (
                    "is-bad",
                    format!(
                        "{}<span><strong>Root access denied</strong><small>Allow Stellarium in your root manager, then check again.</small></span>",
                        dom::mascot_svg("offline", "onboard-mascot")
                    ),
                ),
                None => (
                    "is-warn",
                    format!(
                        "{}<span><strong>Preview mode</strong><small>The Android root bridge is not connected.</small></span>",
                        dom::mascot_svg("sleepy", "onboard-mascot")
                    ),
                ),
            }
        };
        if let Some(status) = dom::by_id("onboardRootStatus") {
            let _ = status.set_attribute("class", &format!("onboard-status {class}"));
            status.set_inner_html(&body);
            dom::set_hidden_el(&status, false);
        }
        dom::set_text(
            "#onboardCheckLabel",
            if self.onboard.checking {
                "Checking..."
            } else if self.onboard.root.is_some() {
                "Check again"
            } else {
                "Check environment"
            },
        );
        if let Some(button) = dom::by_id("onboardCheck") {
            if let Some(html) = button.dyn_ref::<web_sys::HtmlButtonElement>() {
                html.set_disabled(self.onboard.checking);
            }
        }
    }

    fn render_onboard_setup(&self) {
        let native = host::present();
        if let Some(row) = dom::by_id("onboardLauncherRow") {
            dom::toggle_class(&row, "is-disabled", !native);
            if let Some(switch) = dom::qs_within(&row, ".switch") {
                if let Some(button) = switch.dyn_ref::<web_sys::HtmlButtonElement>() {
                    button.set_disabled(!native);
                }
            }
        }
        dom::set_text(
            "#onboardLauncherSub",
            if native {
                "Show or hide the launcher alias. The KSU Action still opens the app."
            } else {
                "Android app only. This switch stays read-only in the browser preview."
            },
        );
        dom::set_text(
            "#onboardSetupHint",
            if !native {
                "Preview mode: the switches remember your choice here, then apply in the app."
            } else if !self.host.root {
                "The toast and auto-mode switches will reach the daemon after root is granted."
            } else {
                "These write straight to the daemon, the same keys the native manager uses."
            },
        );
    }

    fn render_onboard_summary(&self) {
        let root = match self.onboard.root {
            Some(true) => "Granted",
            Some(false) => "Not granted",
            None => "Preview",
        };
        let profile = match self.host.profile {
            1 => "Performance",
            3 => "Battery Saver",
            _ => "Balanced",
        };
        let service = if self.host.service {
            "Running"
        } else if self.host.connected {
            "Stopped"
        } else {
            "Unavailable"
        };
        dom::set_text("#onboardSummaryRoot", root);
        dom::set_text("#onboardSummaryProfile", profile);
        dom::set_text("#onboardSummaryService", service);
    }

    pub fn onboard_next(&mut self) {
        if self.onboard.step >= LAST_STEP {
            self.finish_onboard();
            return;
        }
        self.set_onboard_step(self.onboard.step + 1);
    }

    pub fn onboard_back(&mut self) {
        if self.onboard.step > 0 {
            self.set_onboard_step(self.onboard.step - 1);
        }
    }

    pub fn onboard_goto(&mut self, step: u8) {
        self.set_onboard_step(step.min(LAST_STEP));
    }

    fn set_onboard_step(&mut self, step: u8) {
        self.onboard.step = step;
        self.render_onboard();
        if step == 1 && self.onboard.root.is_none() && !self.onboard.checking {
            self.start_onboard_check();
        }
    }

    pub fn start_onboard_check(&mut self) {
        if self.onboard.checking {
            return;
        }
        self.onboard.checking = true;
        self.render_onboard();
        Timeout::new(320, || {
            with_app_mut(|app| app.finish_onboard_check());
        })
        .forget();
    }

    pub fn finish_onboard_check(&mut self) {
        self.onboard.checking = false;
        self.onboard.root = if host::present() {
            Some(host::available())
        } else {
            None
        };
        if self.onboard.root == Some(true) {
            self.refresh_host(true);
        }
        self.render_onboard();
    }

    pub fn finish_onboard(&mut self) {
        self.onboard.visible = false;
        self.onboard.step = 0;
        self.onboard.checking = false;
        store_done(true);
        self.render_onboard();
        let replay = self.onboard.return_screen.is_some();
        let target = self
            .onboard
            .return_screen
            .take()
            .unwrap_or_else(|| "home".into());
        self.go(&target);
        self.toast(
            if replay {
                "Setup complete"
            } else {
                "Welcome to Stellarium"
            },
            "moon",
        );
    }

    pub fn replay_onboard(&mut self) {
        self.onboard.return_screen = Some(self.active_screen.clone());
        self.onboard.visible = true;
        self.onboard.step = 0;
        self.onboard.checking = false;
        self.onboard.root = self.host.root.then_some(true);
        self.render_onboard();
    }
}
