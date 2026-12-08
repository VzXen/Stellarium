use gloo_timers::callback::Timeout;
use wasm_bindgen::JsCast;
use web_sys::{Element, HtmlElement, PointerEvent};

use crate::data;
use crate::dom;
use crate::modals::ModalOptions;
use crate::state::{App, EggPress, ModalAction};

const EGG_PRESS_MS: u32 = 650;
const EGG_PRESS_TOLERANCE: f64 = 10.0;
const SYNODIC_MONTH: f64 = 29.53058867;
const KNOWN_NEW_MOON: f64 = 947_182_440_000.0;

#[derive(Clone, Debug)]
pub struct EggSheet {
    pub kicker: String,
    pub title: String,
    pub sub: String,
    pub body: String,
    pub visual: String,
    pub icon: String,
    pub meta: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct MoonInfo {
    pub name: String,
    pub illumination: u32,
    pub full: bool,
}

pub fn moon_phase_info() -> MoonInfo {
    let days = (js_sys::Date::now() - KNOWN_NEW_MOON) / 86_400_000.0;
    let phase = days.rem_euclid(SYNODIC_MONTH);
    let fraction = phase / SYNODIC_MONTH;
    let illumination =
        (((1.0 - (2.0 * std::f64::consts::PI * fraction).cos()) / 2.0) * 100.0).round() as u32;
    let index = ((fraction * 8.0).round() as usize) % 8;
    MoonInfo {
        name: data::MOON_PHASE_NAMES[index].to_string(),
        illumination,
        full: illumination >= 98,
    }
}

impl App {
    pub fn update_egg_badges(&self) {
        let count = self.found_count();
        let total = self.live_total();
        let percent = ((count as f64 / total as f64) * 100.0).round() as u32;
        let count_text = format!("{count}/{total}");
        for id in ["archiveNavCount", "archiveCount"] {
            dom::set_text(&format!("#{id}"), &count_text);
        }
        dom::set_text("#archiveLiveNote", &format!("{count} / {total}"));
        dom::set_text("#archiveMeterLabel", &format!("{count} of {total} found"));
        dom::set_text("#archiveMeterPct", &format!("{percent}%"));
        if let Some(fill) = dom::by_id("archiveMeterFill") {
            dom::set_style(&fill, "width", &format!("{percent}%"));
        }
        if let Some(meter) = dom::by_id("archiveMeter") {
            let _ = meter.set_attribute("aria-valuenow", &count.to_string());
        }
        if let Some(demo_switch) = dom::by_id("archiveDemoSwitch") {
            dom::toggle_class(&demo_switch, "is-on", self.egg.demo);
            let _ = demo_switch.set_attribute(
                "aria-checked",
                if self.egg.demo { "true" } else { "false" },
            );
        }
        dom::set_hidden("#archiveResetRow", !self.egg.demo);
    }

    pub fn mark_egg_found(&mut self, id: &str, quiet: bool) -> bool {
        let Some(egg) = self.egg_entry(id).cloned() else {
            return false;
        };
        if self.egg.found.contains(id) {
            return false;
        }
        self.egg.found.insert(id.to_string());
        if id == "stella-tickle" {
            dom::set_hidden("#aboutSecret", false);
        }
        self.update_egg_badges();
        if self.egg.archive_built {
            self.render_archive();
        }
        if !quiet {
            let count = self.found_count();
            let total = self.live_total();
            self.toast(
                &format!("Secret found · {} ({count}/{total})", egg.name),
                "sparkles",
            );
        }
        true
    }

    fn egg_tap(&mut self, id: &str, count: usize, window_ms: f64) -> bool {
        let now = js_sys::Date::now();
        let taps = self.egg.taps.entry(id.to_string()).or_default();
        taps.retain(|time| now - *time < window_ms);
        taps.push(now);
        if taps.len() < count {
            return false;
        }
        self.egg.taps.remove(id);
        true
    }

    pub fn handle_egg_tap(&mut self, id: &str, target: &Element) {
        match id {
            "quiet-moon" => {
                if self.egg_tap("quiet-moon", 7, 3000.0) {
                    self.trigger_quiet_moon(target);
                }
            }
            "stella-tickle" => {
                if self.egg_tap("stella-tickle", 5, 2500.0) {
                    self.trigger_stella_tickle(target);
                }
            }
            "stellar-archive" => {
                if self.egg_tap("stellar-archive", 7, 3000.0) {
                    self.unlock_archive();
                }
            }
            _ => {}
        }
    }

    fn restart_class(&self, target: &Element, class: &str, duration: u32) {
        dom::remove_class(target, class);
        if let Some(html) = target.dyn_ref::<HtmlElement>() {
            let _ = html.offset_width();
        }
        dom::add_class(target, class);
        let target_clone = target.clone();
        let class = class.to_string();
        Timeout::new(duration, move || {
            dom::remove_class(&target_clone, &class);
        })
        .forget();
    }

    fn trigger_quiet_moon(&mut self, target: &Element) {
        self.restart_class(target, "is-quiet-moon", 1700);
        self.whisper_now("you knocked. it answered.");
        self.mark_egg_found("quiet-moon", false);
    }

    fn trigger_stella_tickle(&mut self, target: &Element) {
        self.restart_class(target, "is-tickled", 900);
        self.mark_egg_found("stella-tickle", true);
        self.toast("Stella says hi. · secret found", "sparkles");
    }

    pub fn unlock_archive(&mut self) {
        let first = !self.egg.archive_unlocked;
        self.egg.archive_unlocked = true;
        dom::set_hidden("#archiveSectionHead", false);
        dom::set_hidden("#archiveRowGroup", false);
        self.update_egg_badges();
        if first {
            self.mark_egg_found("stellar-archive", true);
            self.toast(
                "Stellar Archive unlocked · 6 secrets live here",
                "sparkles",
            );
        }
        self.go("archive");
    }

    pub fn open_egg_sheet(&mut self, config: EggSheet) {
        dom::set_text("#eggSheetKicker", &config.kicker);
        dom::set_text("#eggSheetTitle", &config.title);
        dom::set_text("#eggSheetSub", &config.sub);
        dom::set_text("#eggSheetBody", &config.body);
        if let Some(stage) = dom::by_id("eggStage") {
            let _ = stage.set_attribute("data-visual", &config.visual);
        }
        if let Some(icon) = dom::by_id("eggStageIcon") {
            let _ = icon.set_attribute("href", &format!("#i-{}", config.icon));
        }
        if let Some(meta) = dom::by_id("eggSheetMeta") {
            let html: String = config
                .meta
                .iter()
                .map(|item| {
                    format!(
                        r#"<span class="chip chip-dim">{}</span>"#,
                        dom::html_escape(item)
                    )
                })
                .collect();
            meta.set_inner_html(&html);
        }
        if !self.layer_open("eggSheetLayer") {
            self.open_layer("eggSheetLayer");
        }
        Timeout::new(20, || dom::focus("#eggSheetLayer button[data-close='egg-sheet']")).forget();
    }

    pub fn close_egg_sheet(&mut self) {
        self.close_layer("eggSheetLayer");
    }

    pub fn open_observatory(&mut self) {
        let moon = moon_phase_info();
        let index =
            (js_sys::Math::random() * data::OBSERVATORY_FACTS.len() as f64) as usize
                % data::OBSERVATORY_FACTS.len();
        let fact = data::OBSERVATORY_FACTS[index];
        self.open_egg_sheet(EggSheet {
            kicker: "Hidden result · Apps".into(),
            title: "Observatory".into(),
            sub: "Not installed · the sky is".into(),
            body: format!(
                "The search found a small sky instead of an app.\n\nRight now the moon is a {}, {}% lit. {fact}\n\nType “moon” or “observatory” again whenever you want to come back.",
                moon.name.to_lowercase(),
                moon.illumination
            ),
            meta: vec!["Secret".into(), "Apps · search".into(), "Live".into()],
            visual: "moon".into(),
            icon: "moon".into(),
        });
        self.mark_egg_found("observatory", false);
    }

    pub fn open_egg_preview(&mut self, id: &str) {
        let Some(egg) = self.egg_entry(id).cloned() else {
            return;
        };
        let (icon, visual) = data::egg_look(&egg.preview);
        let mut body = data::egg_demo(id).to_string();
        if body == "Demo · not wired" && !egg.notes.is_empty() {
            body = egg.notes.clone();
        }
        self.open_egg_sheet(EggSheet {
            kicker: format!("Concept {}", egg.code),
            title: egg.name.clone(),
            sub: "Demo · not wired".into(),
            body: format!("{body}\n\nSurface: {}.", egg.surface),
            meta: vec![
                egg.category.clone(),
                format!("Effort {}", egg.effort),
                format!("Phase {}", egg.phase),
            ],
            visual: visual.into(),
            icon: icon.into(),
        });
    }

    pub fn render_archive(&mut self) {
        let Some(live_grid) = dom::by_id("archiveLiveGrid") else {
            return;
        };
        let Some(concept_grid) = dom::by_id("archiveConceptGrid") else {
            return;
        };
        let live: String = self
            .catalog
            .iter()
            .filter(|egg| egg.kind == "live")
            .map(|egg| {
                let found = self.egg.found.contains(&egg.id);
                let (icon, _) = data::egg_look(&egg.preview);
                format!(
                    r##"<article class="egg-card {}" data-egg-card="{}">
        <div class="egg-card-top">
          <span class="egg-code">{}</span>
          <span class="chip {}">{}</span>
        </div>
        <span class="egg-glyph"><svg class="i"><use href="#i-{}"></use></svg></span>
        <h3>{}</h3>
        <p class="egg-surface">{}</p>
        <p class="egg-hint">{}</p>
        <span class="egg-state-line">{}</span>
      </article>"##,
                    if found { "is-found" } else { "is-undiscovered" },
                    dom::html_escape(&egg.id),
                    dom::html_escape(&egg.code),
                    if found { "chip-green" } else { "chip-dim" },
                    if found { "Found" } else { "Hidden" },
                    icon,
                    dom::html_escape(&egg.name),
                    dom::html_escape(&egg.surface),
                    dom::html_escape(if found { &egg.found } else { &egg.hint }),
                    if found {
                        r##"<svg class="i"><use href="#i-check-circle"></use></svg>Found in this session"##
                    } else {
                        r##"<svg class="i"><use href="#i-lock"></use></svg>Still out there"##
                    }
                )
            })
            .collect();
        let concepts: String = self
            .catalog
            .iter()
            .filter(|egg| egg.kind == "concept")
            .map(|egg| {
                let (icon, _) = data::egg_look(&egg.preview);
                format!(
                    r##"<article class="egg-card is-concept" data-egg-card="{}">
        <div class="egg-card-top">
          <span class="egg-code">{}</span>
          <span class="chip chip-accent">Concept</span>
        </div>
        <span class="egg-glyph"><svg class="i"><use href="#i-{}"></use></svg></span>
        <h3>{}</h3>
        <p class="egg-surface">{}</p>
        <p class="egg-hint">{}</p>
        <button class="btn btn-ghost btn-mini egg-preview-btn" type="button" data-egg-preview="{}" {}>Preview</button>
      </article>"##,
                    dom::html_escape(&egg.id),
                    dom::html_escape(&egg.code),
                    icon,
                    dom::html_escape(&egg.name),
                    dom::html_escape(&egg.surface),
                    dom::html_escape(&egg.trigger),
                    dom::html_escape(&egg.id),
                    if self.egg.demo { "" } else { "hidden" }
                )
            })
            .collect();
        live_grid.set_inner_html(&live);
        concept_grid.set_inner_html(&concepts);
        self.egg.archive_built = true;
        self.update_egg_badges();
    }

    pub fn toggle_archive_demo(&mut self, force: Option<bool>) {
        self.egg.demo = force.unwrap_or(!self.egg.demo);
        self.update_egg_badges();
        self.render_archive();
        self.toast(
            if self.egg.demo {
                "Demo mode · concept previews unlocked"
            } else {
                "Demo mode off"
            },
            "sparkles",
        );
    }

    pub fn confirm_egg_reset(&mut self) {
        let mut options = ModalOptions::new("Reset egg progress?");
        options.body = "Found secrets will be hidden again. The Stellar Archive stays unlocked so you can keep exploring the shelf.".into();
        options.icon = "i-rotate".into();
        options.tone = "danger".into();
        options.confirm_label = "Reset progress".into();
        options.action = Some(ModalAction::ResetEggs);
        self.open_modal(options);
    }

    pub fn reset_egg_progress(&mut self) {
        let archive_unlocked = self.egg.archive_unlocked;
        self.egg.found.clear();
        if archive_unlocked {
            self.egg.found.insert("stellar-archive".to_string());
        }
        self.egg.taps.clear();
        self.egg.whisper_flags.clear();
        self.egg.demo = false;
        dom::set_hidden("#aboutSecret", true);
        self.update_egg_badges();
        self.render_archive();
        self.toast("Egg progress reset · archive stays unlocked", "rotate");
    }

    pub fn special_whisper_for_now(&self) -> Option<(String, String)> {
        let now = js_sys::Date::new_0();
        let hour = now.get_hours();
        let minute = now.get_minutes();
        let mut candidate: Option<(&str, &str)> = None;
        if hour == 0 && minute < 3 {
            candidate = Some(("midnight", "you're up late"));
        } else if hour == 3 && (33..36).contains(&minute) {
            candidate = Some(("333", "3:33, make a wish"));
        } else if moon_phase_info().full {
            candidate = Some(("full-moon", "the moon is full tonight"));
        }
        let (key, text) = candidate?;
        if self.egg.whisper_flags.contains(key) {
            return None;
        }
        Some((key.to_string(), text.to_string()))
    }

    pub fn trigger_wish_star(&mut self, banner: &Element) {
        let hour = js_sys::Date::new_0().get_hours();
        if !(hour >= 21 || hour < 4) {
            return;
        }
        self.restart_class(banner, "is-wish-star", 1800);
        self.whisper_now("wish received · look up");
        self.mark_egg_found("wish-star", false);
    }

    pub fn start_egg_press(&mut self, event: &PointerEvent) {
        let Some(target) = event
            .target()
            .and_then(|target| target.dyn_into::<Element>().ok())
        else {
            return;
        };
        let Some(press_target) = dom::closest(&target, "[data-egg-press]") else {
            return;
        };
        if event.pointer_type() == "mouse" && event.button() != 0 {
            return;
        }
        let Some(id) = dom::get_attr_el(&press_target, "data-egg-press") else {
            return;
        };
        if id == "wish-star" {
            let hour = js_sys::Date::new_0().get_hours();
            if !(hour >= 21 || hour < 4) {
                return;
            }
        }
        self.cancel_egg_press();
        self.egg_press = Some(EggPress {
            id: id.clone(),
            target: press_target.clone(),
            x: event.client_x() as f64,
            y: event.client_y() as f64,
            timer: None,
            fired: false,
        });
        let fire_id = id;
        let fire_target = press_target.clone();
        let timer = Timeout::new(EGG_PRESS_MS, move || {
            crate::with_app_mut(|app| {
                if app.egg_press.is_none() {
                    return;
                }
                if let Some(press) = app.egg_press.as_mut() {
                    press.fired = true;
                }
                if fire_id == "wish-star" {
                    app.trigger_wish_star(&fire_target);
                    app.suppress_banner_menu_once = true;
                    Timeout::new(900, || {
                        crate::with_app_mut(|app| app.suppress_banner_menu_once = false);
                    })
                    .forget();
                }
            });
        });
        if let Some(press) = self.egg_press.as_mut() {
            press.timer = Some(timer);
        }
    }

    pub fn move_egg_press(&mut self, event: &PointerEvent) {
        let cancel = if let Some(press) = self.egg_press.as_ref() {
            let moved = ((event.client_x() as f64 - press.x).powi(2)
                + (event.client_y() as f64 - press.y).powi(2))
            .sqrt();
            moved > EGG_PRESS_TOLERANCE
        } else {
            false
        };
        if cancel {
            self.cancel_egg_press();
        }
    }

    pub fn end_egg_press(&mut self) {
        if let Some(press) = self.egg_press.take() {
            if let Some(timer) = press.timer {
                timer.cancel();
            }
        }
    }

    fn cancel_egg_press(&mut self) {
        if let Some(press) = self.egg_press.take() {
            if let Some(timer) = press.timer {
                timer.cancel();
            }
        }
    }
}
