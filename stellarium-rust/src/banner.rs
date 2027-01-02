use std::collections::HashMap;

use gloo_timers::callback::Timeout;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::JsCast;
use web_sys::{Element, File, FileReader, HtmlInputElement, KeyboardEvent, PointerEvent};

use crate::data;
use crate::dom;
use crate::host;
use crate::state::{App, BannerConf, BannerSnapshot, CustomText, TextStyle};
use crate::{with_app_mut};

/// Smallest opacity the Banner Studio slider can reach.
pub const BANNER_MIN_OPACITY: f64 = 0.15;
/// Highest z-order value the studio accepts.
pub const BANNER_MAX_Z: i32 = 9;

/// Coerces one stored element layout entry into the ranges the Banner
/// Studio sliders and drag code accept.
pub fn sanitize_banner_conf(conf: &BannerConf) -> BannerConf {
    let x = if conf.x.is_finite() { conf.x.clamp(0.0, 100.0) } else { 50.0 };
    let y = if conf.y.is_finite() { conf.y.clamp(0.0, 100.0) } else { 50.0 };
    let opacity = if conf.opacity.is_finite() {
        conf.opacity.clamp(BANNER_MIN_OPACITY, 1.0)
    } else {
        1.0
    };
    let z = conf.z.clamp(0, BANNER_MAX_Z);
    BannerConf {
        x,
        y,
        on: conf.on,
        opacity,
        z,
    }
}

/// Starts from the default layout and overlays sanitized stored values so a
/// missing element can never disappear because of a partial or corrupt save.
pub fn sanitize_banner_layout(raw: &HashMap<String, BannerConf>) -> HashMap<String, BannerConf> {
    let mut layout = data::default_banner_layout();
    for (key, conf) in layout.iter_mut() {
        if let Some(stored) = raw.get(key) {
            *conf = sanitize_banner_conf(stored);
        }
    }
    // Custom labels ("label-N") keep opacity and stacking in the same map;
    // unknown keys and absurd counts are dropped before they reach the DOM.
    let mut extras: Vec<&String> = raw
        .keys()
        .filter(|key| key.starts_with("label-") && key.len() <= 32)
        .collect();
    extras.sort();
    for key in extras.into_iter().take(64) {
        if let Some(stored) = raw.get(key) {
            layout.insert(key.clone(), sanitize_banner_conf(stored));
        }
    }
    layout
}

pub fn encode_banner_layout(layout: &HashMap<String, BannerConf>) -> Option<String> {
    serde_json::to_string(&sanitize_banner_layout(layout)).ok()
}

pub fn decode_banner_layout(raw: &str) -> Option<HashMap<String, BannerConf>> {
    let parsed: HashMap<String, BannerConf> = serde_json::from_str(raw).ok()?;
    Some(sanitize_banner_layout(&parsed))
}

/// The preview uses the same validation as imported Banner Studio backups.
/// The original layout-only format is still readable.
fn decode_preview_banner(raw: &str) -> Option<BannerSnapshot> {
    let value: serde_json::Value = serde_json::from_str(raw).ok()?;
    value.get("layout")?.as_object()?;
    let (snapshot, _) = crate::backup::sanitize_backup_banner(&value).ok()?;
    (snapshot.text_seq < u32::MAX).then_some(snapshot)
}

/// Alignment and distribution actions available in Banner Studio.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BannerAlign {
    Left,
    Center,
    Right,
    DistributeH,
    DistributeV,
}

impl BannerAlign {
    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "left" => Some(Self::Left),
            "center" => Some(Self::Center),
            "right" => Some(Self::Right),
            "distribute-h" => Some(Self::DistributeH),
            "distribute-v" => Some(Self::DistributeV),
            _ => None,
        }
    }
}

fn round2(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

/// Aligns or spreads a list of percentage positions in place. Returns true
/// when at least one coordinate changed. Distribution needs three or more
/// points with a non-zero span so an already stacked group is left alone.
pub fn align_banner_positions(points: &mut [(f64, f64)], align: BannerAlign) -> bool {
    let n = points.len();
    if n == 0 {
        return false;
    }
    let clean = |value: f64| {
        if value.is_finite() {
            round2(value.clamp(0.0, 100.0))
        } else {
            50.0
        }
    };
    let mut changed = false;
    match align {
        BannerAlign::Left => {
            let min_x = points
                .iter()
                .map(|(x, _)| *x)
                .filter(|x| x.is_finite())
                .fold(None::<f64>, |acc, x| Some(acc.map_or(x, |cur| cur.min(x))));
            let Some(min_x) = min_x else {
                return false;
            };
            for point in points.iter_mut() {
                let next = clean(min_x);
                if (point.0 - next).abs() > 0.001 {
                    changed = true;
                    point.0 = next;
                }
            }
        }
        BannerAlign::Center => {
            for point in points.iter_mut() {
                let next = 50.0;
                if (point.0 - next).abs() > 0.001 {
                    changed = true;
                    point.0 = next;
                }
            }
        }
        BannerAlign::Right => {
            let max_x = points
                .iter()
                .map(|(x, _)| *x)
                .filter(|x| x.is_finite())
                .fold(None::<f64>, |acc, x| Some(acc.map_or(x, |cur| cur.max(x))));
            let Some(max_x) = max_x else {
                return false;
            };
            for point in points.iter_mut() {
                let next = clean(max_x);
                if (point.0 - next).abs() > 0.001 {
                    changed = true;
                    point.0 = next;
                }
            }
        }
        BannerAlign::DistributeH | BannerAlign::DistributeV => {
            if n < 3 {
                return false;
            }
            let horizontal = align == BannerAlign::DistributeH;
            let coord = |point: &(f64, f64)| if horizontal { point.0 } else { point.1 };
            let mut order: Vec<usize> = (0..n).collect();
            order.sort_by(|&a, &b| coord(&points[a]).total_cmp(&coord(&points[b])));
            let first = coord(&points[order[0]]);
            let last = coord(&points[order[n - 1]]);
            if !first.is_finite() || !last.is_finite() {
                return false;
            }
            let span = last - first;
            if span <= 0.0 {
                return false;
            }
            for (rank, &index) in order.iter().enumerate() {
                let next = if rank == 0 {
                    clean(first)
                } else if rank == n - 1 {
                    clean(last)
                } else {
                    clean(first + span * rank as f64 / (n - 1) as f64)
                };
                let current = if horizontal {
                    &mut points[index].0
                } else {
                    &mut points[index].1
                };
                if (*current - next).abs() > 0.001 {
                    *current = next;
                    changed = true;
                }
            }
        }
    }
    changed
}

const BANNER_LABEL_SLOTS: [(f64, f64); 7] = [
    (50.0, 45.0),
    (20.0, 40.0),
    (78.0, 42.0),
    (36.0, 14.0),
    (82.0, 74.0),
    (66.0, 86.0),
    (88.0, 58.0),
];

const BANNER_THEME_LABELS: [(&str, &str); 4] = [
    ("morning", "Morning"),
    ("afternoon", "Afternoon"),
    ("evening", "Evening"),
    ("night", "Night"),
];

impl App {
    pub fn init_banner_studio(&self) {
        if let Some(studio) = dom::by_id("bannerStudioPreview") {
            dom::on_element(&studio, "keydown", |event| {
                if let Some(keyboard) = event.dyn_ref::<KeyboardEvent>() {
                    with_app_mut(|app| app.nudge_banner_element(keyboard));
                }
            });
        }
        if let Some(input) = dom::by_id("bannerCustomInput") {
            dom::on_element(&input, "keydown", |event| {
                if let Some(keyboard) = event.dyn_ref::<KeyboardEvent>() {
                    if keyboard.key() == "Enter" {
                        keyboard.prevent_default();
                        with_app_mut(|app| app.add_banner_custom_text());
                    }
                }
            });
        }
        self.render_banner_custom_texts();
        self.render_banner_custom_list();
        self.render_banner_type_options(None);
        self.sync_banner_composer();
    }

    pub fn banner_follows_clock(&self) -> bool {
        self.appearance.banner_theme_mode != "fixed"
    }

    fn banner_theme_for_hour(hour: i32) -> &'static str {
        if (5..12).contains(&hour) {
            "morning"
        } else if (12..17).contains(&hour) {
            "afternoon"
        } else if (17..21).contains(&hour) {
            "evening"
        } else {
            "night"
        }
    }

    pub fn current_banner_theme(&self, hour: i32) -> String {
        if !self.banner_follows_clock()
            && BANNER_THEME_LABELS
                .iter()
                .any(|(key, _)| *key == self.appearance.banner_theme)
        {
            return self.appearance.banner_theme.clone();
        }
        Self::banner_theme_for_hour(hour).to_string()
    }

    pub fn apply_banner_theme(&self, hour: f64) -> String {
        let theme = self.current_banner_theme(hour as i32);
        if let Some(device) = dom::by_id("device") {
            let _ = device.set_attribute("data-banner-theme", &theme);
            dom::toggle_class(&device, "banner-automatic", self.banner_follows_clock());
        }
        self.sync_banner_theme_controls(&theme);
        theme
    }

    fn sync_banner_theme_controls(&self, theme: &str) {
        let fixed = !self.banner_follows_clock();
        let label = BANNER_THEME_LABELS
            .iter()
            .find(|(key, _)| *key == theme)
            .map(|(_, label)| *label)
            .unwrap_or("Night");
        if let Some(value) = dom::by_id("bannerThemeValue") {
            dom::set_text_el(&value, label);
            dom::toggle_class(&value, "accent", fixed);
        }
        let theme_sub = if fixed {
            format!("Locked to {}. Ignores the clock.", label.to_lowercase())
        } else {
            "Following your local clock.".to_string()
        };
        dom::set_text("#bannerThemeSub", &theme_sub);
        if let Some(follow) = dom::qs("[data-banner-follow]") {
            dom::toggle_class(&follow, "is-on", !fixed);
            dom::set_attr_el(&follow, "aria-checked", if fixed { "false" } else { "true" });
        }
        dom::set_text(
            "#bannerFollowSub",
            if fixed {
                "Off. The selected banner stays all day."
            } else {
                "On. The banner follows morning, afternoon, evening, and night."
            },
        );
        for button in dom::qsa(".theme-choice") {
            let active =
                dom::get_attr_el(&button, "data-banner-theme-choice").as_deref() == Some(theme);
            dom::toggle_class(&button, "is-active", active);
            dom::set_attr_el(&button, "aria-pressed", if active { "true" } else { "false" });
        }
    }

    fn set_banner_theme_panel(&self, open: bool) {
        if let Some(panel) = dom::by_id("bannerThemeChoices") {
            dom::set_hidden_el(&panel, !open);
        }
        if let Some(trigger) = dom::qs("[data-action='banner-theme-picker']") {
            dom::set_attr_el(&trigger, "aria-expanded", if open { "true" } else { "false" });
        }
    }

    pub fn toggle_banner_theme_panel(&self) {
        if let Some(panel) = dom::by_id("bannerThemeChoices") {
            self.set_banner_theme_panel(panel.has_attribute("hidden"));
        }
    }

    pub fn choose_banner_theme(&mut self, theme: &str) {
        if !BANNER_THEME_LABELS.iter().any(|(key, _)| *key == theme) {
            return;
        }
        self.appearance.banner_theme = theme.to_string();
        self.appearance.banner_theme_mode = "fixed".into();
        self.apply_banner_theme(js_sys::Date::new_0().get_hours() as f64);
        self.set_banner_theme_panel(false);
        let label = BANNER_THEME_LABELS
            .iter()
            .find(|(key, _)| *key == theme)
            .map(|(_, label)| *label)
            .unwrap_or("Night");
        self.toast(&format!("Banner locked · {label}"), "lock");
    }

    pub fn set_banner_follow(&mut self, follow: bool) {
        if follow {
            self.appearance.banner_theme_mode = "auto".into();
            let theme = self.apply_banner_theme(js_sys::Date::new_0().get_hours() as f64);
            let label = BANNER_THEME_LABELS
                .iter()
                .find(|(key, _)| *key == theme)
                .map(|(_, label)| *label)
                .unwrap_or("Night");
            self.toast(&format!("Following time of day · {label}"), "clock");
            return;
        }
        self.appearance.banner_theme = self.current_banner_theme(js_sys::Date::new_0().get_hours() as i32);
        self.appearance.banner_theme_mode = "fixed".into();
        self.apply_banner_theme(js_sys::Date::new_0().get_hours() as f64);
        let label = BANNER_THEME_LABELS
            .iter()
            .find(|(key, _)| *key == self.appearance.banner_theme)
            .map(|(_, label)| *label)
            .unwrap_or("Night");
        self.toast(&format!("Banner locked · {label}"), "lock");
    }

    pub fn banner_text_style(&self, key: &str) -> TextStyle {
        let stored = self.appearance.banner_text_styles.get(key);
        let mut font = "default".to_string();
        let mut size = 100.0;
        if let Some(style) = stored {
            font = style.font.clone();
            if style.size.is_finite() {
                size = style.size.clamp(60.0, 180.0);
            }
        }
        TextStyle { font, size }
    }

    fn banner_font_family(&self, value: &str) -> Option<String> {
        if value.is_empty() || value == "default" {
            return None;
        }
        if let Some(stack) = data::banner_font_stack(value) {
            return Some(stack.to_string());
        }
        if let Some(id) = value.strip_prefix("font:") {
            if let Some(font) = self.appearance.banner_fonts.iter().find(|font| font.id == id) {
                return Some(format!("\"{}\", var(--sans)", font.family));
            }
        }
        None
    }

    pub fn apply_banner_text_styles(&self) {
        if let Some(device) = dom::by_id("device") {
            // Custom labels and typography preserve the Home profile overlay.
            dom::toggle_class(&device, "banner-composed", false);
        }
        for el in dom::qsa("[data-banner-el], [data-banner-custom]") {
            let key = dom::get_attr_el(&el, "data-banner-el")
                .or_else(|| dom::get_attr_el(&el, "data-banner-custom"))
                .unwrap_or_default();
            if key.is_empty() {
                continue;
            }
            let style = self.banner_text_style(&key);
            dom::set_style(
                &el,
                "--banner-text-scale",
                &format!("{}", style.size / 100.0),
            );
            let Some(label) = el.first_element_child() else {
                continue;
            };
            if let Some(family) = self.banner_font_family(&style.font) {
                dom::set_style(&label, "font-family", &family);
            } else {
                dom::remove_style(&label, "font-family");
            }
        }
    }

    pub fn banner_text_keys(&self) -> Vec<String> {
        let mut keys = Vec::new();
        keys.extend(self.appearance.banner_custom_texts.iter().map(|item| item.id.clone()));
        keys
    }

    pub fn banner_type_target(&self) -> String {
        if let Some(target) = dom::by_id("bannerTextTarget") {
            if let Some(input) = target.dyn_ref::<web_sys::HtmlSelectElement>() {
                let value = input.value();
                if self.banner_text_keys().contains(&value) {
                    return value;
                }
            }
        }
        String::new()
    }

    pub fn render_banner_font_options(&self) {
        let Some(select) = dom::by_id("bannerFontSelect") else {
            return;
        };
        let mut html = String::from(
            r#"<option value="default">Default</option>
      <option value="sans">Google Sans</option>
      <option value="serif">Instrument Serif</option>
      <option value="mono">JetBrains Mono</option>"#,
        );
        for font in &self.appearance.banner_fonts {
            html.push_str(&format!(
                r#"<option value="font:{}">{}</option>"#,
                dom::html_escape(&font.id),
                dom::html_escape(&font.name)
            ));
        }
        select.set_inner_html(&html);
    }

    pub fn render_banner_type_options(&self, preferred: Option<&str>) {
        let Some(target) = dom::by_id("bannerTextTarget") else {
            return;
        };
        let current = preferred
            .map(|value| value.to_string())
            .unwrap_or_else(|| self.banner_type_target());
        let mut html = String::from(r#"<option value="">Select a text label</option>"#);
        if !self.appearance.banner_custom_texts.is_empty() {
            html.push_str(r#"<optgroup label="Custom labels">"#);
            for item in &self.appearance.banner_custom_texts {
                html.push_str(&format!(
                    r#"<option value="{}">{}</option>"#,
                    dom::html_escape(&item.id),
                    dom::html_escape(&item.text)
                ));
            }
            html.push_str("</optgroup>");
        }
        target.set_inner_html(&html);
        if let Some(select) = target.dyn_ref::<web_sys::HtmlSelectElement>() {
            let value = if self.banner_text_keys().contains(&current) {
                current
            } else {
                String::new()
            };
            select.set_value(&value);
        }
        self.render_banner_font_options();
        self.sync_banner_type_controls();
    }

    pub fn sync_banner_type_controls(&self) {
        let key = self.banner_type_target();
        for control in dom::qsa("#bannerSelectedContent, #bannerPositionX, #bannerPositionY, #bannerFontSelect, #bannerTextSize, #bannerOpacity, [data-banner-z], [data-action='banner-type-reset']") {
            if key.is_empty() { let _ = control.set_attribute("disabled", ""); }
            else { let _ = control.remove_attribute("disabled"); }
        }
        let text = self.appearance.banner_custom_texts.iter().find(|item| item.id == key);
        dom::set_text("#bannerEditingLabel", &text.map(|item| format!("Editing: {}", item.text)).unwrap_or_else(|| "Select a label to edit.".into()));
        dom::set_input_value_if_unfocused("#bannerSelectedContent", &text.map(|item| item.text.clone()).unwrap_or_default());
        if let Some(item) = text {
            dom::set_input_value_if_unfocused("#bannerPositionX", &format!("{:.0}", item.x));
            dom::set_input_value_if_unfocused("#bannerPositionY", &format!("{:.0}", item.y));
        }
        let style = self.banner_text_style(&key);
        if let Some(select) = dom::by_id("bannerFontSelect") {
            if let Some(select) = select.dyn_ref::<web_sys::HtmlSelectElement>() {
                select.set_value(&style.font);
                if select.value() != style.font {
                    select.set_value("default");
                }
            }
        }
        dom::set_input_value_if_unfocused("#bannerTextSize", &style.size.to_string());
        dom::set_text("#bannerTextSizeVal", &format!("{}%", style.size));
        dom::paint_range_sel("#bannerTextSize");
        let conf = self.banner_conf_for(&key).unwrap_or_default();
        let opacity_pct = (conf.opacity * 100.0).round();
        dom::set_input_value_if_unfocused("#bannerOpacity", &format!("{opacity_pct:.0}"));
        dom::set_text("#bannerOpacityVal", &format!("{opacity_pct:.0}%"));
        dom::paint_range_sel("#bannerOpacity");
        dom::set_text("#bannerZVal", &format!("z {}", conf.z));
        let count = self.appearance.banner_fonts.len();
        let font_count = if count > 0 {
            format!("{count} custom")
        } else {
            "3 built-in".to_string()
        };
        dom::set_text("#bannerFontCount", &font_count);
        for el in dom::qsa(".studio-frame [data-banner-el], .studio-frame [data-banner-custom]") {
            let el_key = dom::get_attr_el(&el, "data-banner-el")
                .or_else(|| dom::get_attr_el(&el, "data-banner-custom"))
                .unwrap_or_default();
            dom::toggle_class(&el, "is-selected", el_key == key);
        }
    }

    pub fn set_banner_text_style(&mut self, key: &str, font: Option<String>, size: Option<f64>) {
        if key.is_empty() {
            return;
        }
        let before = self.banner_snapshot();
        let mut style = self.banner_text_style(key);
        if let Some(font) = font {
            style.font = font;
        }
        if let Some(size) = size {
            style.size = size.clamp(60.0, 180.0);
        }
        self.appearance
            .banner_text_styles
            .insert(key.to_string(), style);
        self.apply_banner_text_styles();
        if let Some(item) = self.appearance.banner_custom_texts.iter().find(|item| item.id == key).cloned() {
            if !self.try_set_banner_position(key, item.x, item.y) {
                self.set_banner_snapshot(before);
                self.apply_banner_text_styles();
                self.sync_banner_type_controls();
                dom::set_text("#bannerStudioHint", "That size does not fit. Shorten the label or choose a smaller size.");
                return;
            }
        }
        self.sync_banner_type_controls();
        if self.banner_slider_before.is_none() {
            self.commit_banner_edit(before);
        }
    }

    pub fn reset_banner_text_style(&mut self, key: &str) {
        if key.is_empty() {
            return;
        }
        let before = self.banner_snapshot();
        self.appearance.banner_text_styles.remove(key);
        self.apply_banner_text_styles();
        self.sync_banner_type_controls();
        self.commit_banner_edit(before);
        self.toast("Text style reset", "rotate");
    }

    pub fn select_banner_type_target(&mut self, key: &str) {
        if !self.banner_text_keys().iter().any(|item| item == key) {
            return;
        }
        if let Some(target) = dom::by_id("bannerTextTarget") {
            if let Some(select) = target.dyn_ref::<web_sys::HtmlSelectElement>() {
                select.set_value(key);
            }
        }
        self.sync_banner_type_controls();
    }

    pub fn render_banner_custom_texts(&self) {
        for layer in dom::qsa("[data-banner-custom-layer]") {
            layer.set_text_content(Some(""));
            let studio = dom::closest(&layer, ".studio-frame").is_some();
            for item in &self.appearance.banner_custom_texts {
                let Ok(el) = dom::document().create_element("div") else {
                    continue;
                };
                let _ = el.set_attribute("class", "banner-el");
                let _ = el.set_attribute("data-banner-custom", &item.id);
                dom::set_style(&el, "--bx", &item.x.to_string());
                dom::set_style(&el, "--by", &item.y.to_string());
                let conf = self
                    .appearance
                    .banner_layout
                    .get(&item.id)
                    .map(sanitize_banner_conf)
                    .unwrap_or_default();
                dom::set_style(&el, "--bo", &format!("{:.2}", conf.opacity));
                dom::set_style(&el, "--bz", &conf.z.to_string());
                if studio {
                    let _ = el.set_attribute("tabindex", "0");
                    let _ = el.set_attribute("role", "button");
                    let _ = el.set_attribute("aria-describedby", "bannerStudioHint");
                    let _ = el.set_attribute(
                        "aria-label",
                        &format!("Move custom text {}", item.text),
                    );
                }
                let Ok(label) = dom::document().create_element("span") else {
                    continue;
                };
                let _ = label.set_attribute("class", "banner-custom-label");
                label.set_text_content(Some(&item.text));
                let _ = el.append_child(&label);
                let _ = layer.append_child(&el);
            }
        }
        self.apply_banner_text_styles();
    }

    pub fn render_banner_custom_list(&self) {
        let Some(list) = dom::by_id("bannerCustomList") else {
            return;
        };
        if self.appearance.banner_custom_texts.is_empty() {
            list.set_inner_html(
                r#"<p class="custom-empty">No custom text yet. Type a label above and tap Add. Place it in the space beside your profile.</p>"#,
            );
        } else {
            let rows: String = self
                .appearance
                .banner_custom_texts
                .iter()
                .map(|item| {
                    format!(
                        r##"<div class="custom-row">
          <span class="custom-row-icon"><svg class="i"><use href="#i-file-lines"/></svg></span>
          <span class="custom-row-main">
            <button class="custom-row-text" data-banner-select="{}">{}</button>
            <span class="custom-row-sub">Draggable label</span>
          </span>
          <button class="icon-btn sm custom-delete" data-banner-text-delete="{}" aria-label="Delete custom text {}">
            <svg class="i"><use href="#i-trash"/></svg>
          </button>
        </div>"##,
                        dom::html_escape(&item.id),
                        dom::html_escape(&item.text),
                        dom::html_escape(&item.id),
                        dom::html_escape(&item.text)
                    )
                })
                .collect();
            list.set_inner_html(&rows);
        }
        dom::set_text(
            "#bannerCustomCount",
            &format!(
                "{} {}",
                self.appearance.banner_custom_texts.len(),
                if self.appearance.banner_custom_texts.len() == 1 {
                    "label"
                } else {
                    "labels"
                }
            ),
        );
    }

    pub fn sync_banner_composer(&self) {
        if let Some(button) = dom::qs("[data-action='banner-text-add']") {
            let empty = dom::input_value("#bannerCustomInput").trim().is_empty();
            if empty {
                let _ = button.set_attribute("disabled", "");
            } else {
                let _ = button.remove_attribute("disabled");
            }
        }
    }

    pub fn update_selected_banner_content(&mut self) {
        let key = self.banner_type_target();
        let value: String = dom::input_value("#bannerSelectedContent").split_whitespace().collect::<Vec<_>>().join(" ").chars().take(32).collect();
        if value.is_empty() { self.sync_banner_type_controls(); return; }
        let before = self.banner_snapshot();
        if let Some(item) = self.appearance.banner_custom_texts.iter_mut().find(|item| item.id == key) { item.text = value; }
        self.render_banner_custom_texts();
        if let Some(item) = self.appearance.banner_custom_texts.iter().find(|item| item.id == key).cloned() {
            if !self.try_set_banner_position(&key, item.x, item.y) {
                self.set_banner_snapshot(before);
                self.render_banner_custom_texts();
                self.sync_banner_type_controls();
                dom::set_text("#bannerStudioHint", "That text does not fit. Use fewer characters or a smaller font.");
                return;
            }
        }
        self.render_banner_custom_list();
        self.render_banner_type_options(Some(&key));
        self.commit_banner_edit(before);
    }

    pub fn revalidate_banner_positions(&mut self) {
        let before = self.banner_snapshot();
        for item in self.appearance.banner_custom_texts.clone() { self.set_banner_position(&item.id, item.x, item.y); }
        if before != self.banner_snapshot() { let _ = self.persist_banner_layout(); }
        self.sync_banner_type_controls();
    }

    pub fn add_banner_custom_text(&mut self) {
        let text = dom::input_value("#bannerCustomInput")
            .trim()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if text.is_empty() {
            self.toast("Type a label first", "alert");
            dom::focus("#bannerCustomInput");
            return;
        }
        let before = self.banner_snapshot();
        self.banner_text_seq += 1;
        let seq = self.banner_text_seq;
        let slot = BANNER_LABEL_SLOTS.get((seq - 1) as usize).copied();
        let (x, y) = slot.unwrap_or((
            12.0 + ((seq as f64 * 29.0) % 76.0),
            10.0 + ((seq as f64 * 37.0) % 78.0),
        ));
        let entry = CustomText {
            id: format!("label-{seq}"),
            text: text.chars().take(32).collect(),
            x,
            y,
            base_x: x,
            base_y: y,
        };
        let id = entry.id.clone();
        self.appearance.banner_custom_texts.push(entry);
        dom::set_input_value("#bannerCustomInput", "");
        self.sync_banner_composer();
        self.render_banner_custom_texts();
        self.render_banner_custom_list();
        self.render_banner_type_options(Some(&id));
        if !self.try_set_banner_position(&id, x, y) {
            self.set_banner_snapshot(before);
            self.render_banner_custom_texts();
            self.render_banner_custom_list();
            self.render_banner_type_options(None);
            dom::set_text("#bannerStudioHint", "No room for this label. Use fewer characters or a smaller font.");
            return;
        }
        self.commit_banner_edit(before);
        self.toast("Custom text added", "sparkles");
        if let Some(preview) = dom::qs(&format!(
            "#bannerStudioPreview [data-banner-custom='{id}']"
        )) {
            dom::focus_el(&preview);
        }
    }

    pub fn remove_banner_custom_text(&mut self, id: &str) {
        let mut was_selected = false;
        if let Some(target) = dom::by_id("bannerTextTarget") {
            if let Some(select) = target.dyn_ref::<web_sys::HtmlSelectElement>() {
                was_selected = select.value() == id;
            }
        }
        let Some(index) = self
            .appearance
            .banner_custom_texts
            .iter()
            .position(|item| item.id == id)
        else {
            return;
        };
        let before = self.banner_snapshot();
        self.appearance.banner_custom_texts.remove(index);
        self.appearance.banner_text_styles.remove(id);
        if self.appearance.banner_layout.remove(id).is_some() {
            let _ = self.persist_banner_layout();
        }
        self.render_banner_custom_texts();
        self.render_banner_custom_list();
        self.render_banner_type_options(if was_selected { Some("word") } else { None });
        self.sync_banner_composer();
        self.commit_banner_edit(before);
        self.toast("Custom text removed", "trash");
        dom::focus("#bannerCustomInput");
    }

    pub fn apply_banner_look(&self) {
        let look = &self.appearance;
        let photo = look.banner_photo.clone();
        if let Some(device) = dom::by_id("device") {
            dom::toggle_class(&device, "has-banner-photo", !photo.is_empty());
            dom::toggle_class(&device, "banner-automatic", self.banner_follows_clock());
        }
        for layer in dom::qsa("[data-banner-photo]") {
            if photo.is_empty() {
                dom::set_style(&layer, "background-image", "");
            } else {
                dom::set_style(&layer, "background-image", &format!("url(\"{photo}\")"));
            }
        }
        for el in dom::qsa("[data-banner-el]") {
            let key = dom::get_attr_el(&el, "data-banner-el").unwrap_or_default();
            let conf = look
                .banner_layout
                .get(&key)
                .cloned()
                .or_else(|| data::default_banner_layout().remove(&key));
            let Some(conf) = conf else {
                continue;
            };
            let conf = sanitize_banner_conf(&conf);
            dom::set_style(&el, "--bx", &conf.x.to_string());
            dom::set_style(&el, "--by", &conf.y.to_string());
            dom::set_style(&el, "--bo", &format!("{:.2}", conf.opacity));
            dom::set_style(&el, "--bz", &conf.z.to_string());
            dom::toggle_class(&el, "is-hidden", !conf.on);
        }
        self.render_banner_custom_texts();
        self.apply_banner_text_styles();
        self.sync_banner_controls();
    }

    pub fn load_banner_layout(&mut self) {
        let Some(raw) = host::load_banner_layout_raw() else {
            return;
        };
        if let Some(snapshot) = decode_preview_banner(&raw) {
            self.set_banner_snapshot(snapshot);
            self.render_banner_custom_list();
            self.render_banner_type_options(None);
            return;
        }
        if let Some(layout) = decode_banner_layout(&raw) {
            self.appearance.banner_layout = layout;
        }
    }

    /// Persists the element positions, visibility, opacity and z-order as a
    /// small JSON map. Returns false when local storage rejects the write.
    pub fn persist_banner_layout(&self) -> bool {
        let encoded = serde_json::to_string(&self.banner_snapshot()).ok();
        encoded.is_some_and(|raw| host::save_banner_layout_raw(&raw))
    }

    /// Layout entry for a built-in or custom banner element. Custom labels
    /// without an explicit entry fall back to neutral opacity and stacking.
    fn banner_conf_for(&self, key: &str) -> Option<BannerConf> {
        if let Some(conf) = self.appearance.banner_layout.get(key) {
            return Some(sanitize_banner_conf(conf));
        }
        self.appearance
            .banner_custom_texts
            .iter()
            .find(|item| item.id == key)
            .map(|item| BannerConf {
                x: item.x,
                y: item.y,
                on: true,
                ..Default::default()
            })
    }

    pub fn set_banner_opacity(&mut self, key: &str, opacity: f64) {
        if key.is_empty() {
            return;
        }
        let opacity = if opacity.is_finite() {
            opacity.clamp(BANNER_MIN_OPACITY, 1.0)
        } else {
            1.0
        };
        let Some(mut conf) = self.banner_conf_for(key) else {
            return;
        };
        let before = self.banner_snapshot();
        conf.opacity = opacity;
        conf = sanitize_banner_conf(&conf);
        self.appearance.banner_layout.insert(key.to_string(), conf);
        let saved = self.persist_banner_layout();
        self.apply_banner_look();
        if self.banner_slider_before.is_none() {
            self.commit_banner_edit(before);
        }
        if !saved {
            self.toast("Opacity changed — banner layout not saved on this device", "alert");
        }
    }

    pub fn adjust_banner_z(&mut self, key: &str, to_front: bool) {
        if key.is_empty() {
            return;
        }
        let before = self.banner_snapshot();
        if !self.appearance.banner_layout.contains_key(key) {
            let Some(conf) = self.banner_conf_for(key) else {
                return;
            };
            self.appearance.banner_layout.insert(key.to_string(), conf);
        }
        let mut keys: Vec<String> = self
            .appearance
            .banner_layout
            .iter()
            .filter(|(_, conf)| conf.on)
            .map(|(key, _)| key.clone())
            .collect();
        keys.sort_by(|a, b| {
            let za = self.appearance.banner_layout.get(a).map(|c| c.z).unwrap_or(0);
            let zb = self.appearance.banner_layout.get(b).map(|c| c.z).unwrap_or(0);
            za.cmp(&zb).then_with(|| a.cmp(b))
        });
        keys.retain(|item| item != key);
        if to_front {
            keys.push(key.to_string());
        } else {
            keys.insert(0, key.to_string());
        }
        let total = keys.len().max(1) as i32;
        for (index, item) in keys.iter().enumerate() {
            if let Some(conf) = self.appearance.banner_layout.get_mut(item) {
                // Spread visible elements across 1..=9 so front/back always
                // change the stacking order even near the cap.
                let step = if total <= 1 {
                    1
                } else {
                    (index as i32 * BANNER_MAX_Z) / (total - 1)
                };
                conf.z = step.clamp(0, BANNER_MAX_Z);
            }
        }
        let saved = self.persist_banner_layout();
        self.apply_banner_look();
        self.commit_banner_edit(before);
        if !saved {
            self.toast("Stack order changed — banner layout not saved on this device", "alert");
        }
    }

    pub fn apply_banner_preset(&mut self, preset_key: &str) {
        let Some(layout) = data::banner_preset(preset_key) else {
            return;
        };
        let before = self.banner_snapshot();
        self.appearance.banner_layout = sanitize_banner_layout(&layout);
        let saved = self.persist_banner_layout();
        self.apply_banner_look();
        self.commit_banner_edit(before);
        let label = data::BANNER_PRESETS
            .iter()
            .find(|(key, _)| *key == preset_key)
            .map(|(_, label)| *label)
            .unwrap_or("Layout");
        if saved {
            self.toast(&format!("Layout preset · {label}"), "layers");
        } else {
            self.toast(
                &format!("Layout preset · {label} — not saved on this device"),
                "alert",
            );
        }
    }

    pub fn sync_banner_controls(&self) {
        for button in dom::qsa("[data-banner-toggle]") {
            let key = dom::get_attr_el(&button, "data-banner-toggle").unwrap_or_default();
            let on = self
                .appearance
                .banner_layout
                .get(&key)
                .map(|conf| conf.on)
                .unwrap_or(true);
            dom::toggle_class(&button, "is-on", on);
            dom::set_attr_el(&button, "aria-checked", if on { "true" } else { "false" });
        }
        let visible = self
            .appearance
            .banner_layout
            .values()
            .filter(|conf| conf.on)
            .count();
        dom::set_text("#bannerVisibilityCount", &format!("{visible} shown"));
        dom::set_text(
            "#bannerPhotoSub",
            if self.appearance.banner_photo.is_empty() {
                "Using the default MoonShot artwork."
            } else {
                "Custom photo applied. Select another file to replace it."
            },
        );
        dom::set_text(
            "#bannerPhotoValue",
            if self.appearance.banner_photo.is_empty() {
                "Default art"
            } else {
                "Custom photo"
            },
        );
        self.apply_banner_theme(js_sys::Date::new_0().get_hours() as f64);
        self.sync_banner_type_controls();
        if let Some(frame) = dom::by_id("bannerStudioPreview") {
            dom::toggle_class(&frame, "is-safe-preview", self.banner_safe_area);
        }
        for button in dom::qsa("[data-banner-safe-area]") {
            dom::toggle_class(&button, "is-on", self.banner_safe_area);
            dom::set_attr_el(
                &button,
                "aria-checked",
                if self.banner_safe_area { "true" } else { "false" },
            );
        }
        self.sync_banner_history_controls();
    }

    pub fn set_banner_position(&mut self, key: &str, x: f64, y: f64) {
        if !self.try_set_banner_position(key, x, y) { dom::set_text("#bannerStudioHint", "No room here. Shorten the label or use a smaller size."); }
    }

    fn try_set_banner_position(&mut self, key: &str, x: f64, y: f64) -> bool {
        let x = if x.is_finite() { x.clamp(0.0, 100.0) } else { 50.0 };
        let y = if y.is_finite() { y.clamp(0.0, 100.0) } else { 50.0 };
        let (mut x, mut y) = (x, y);
        // Resolve against the actual Home geometry, including user font size.
        // Studio coordinates map proportionally to the Home photo.
        if self.appearance.banner_custom_texts.iter().any(|item| item.id == key) {
            let scope = if self.active_screen == "banner" { "#bannerStudioPreview" } else { "#screen-home" };
            if let (Some(photo), Some(label)) = (
                dom::qs(&format!("{scope} .profile-panel .hero-banner")),
                dom::qs(&format!("{scope} .profile-panel [data-banner-custom='{key}']")),
            ) {
                let r = photo.get_bounding_client_rect();
                let l = label.get_bounding_client_rect();
                if r.width() > 0.0 && (l.width() >= r.width() || l.height() >= r.height()) { return false; }
                if r.width() > l.width() && r.height() > l.height() {
                    let hw = l.width() / 2.0 + 6.0;
                    let hh = l.height() / 2.0 + 6.0;
                    let mut cx = (x * r.width() / 100.0).clamp(hw.min(r.width()/2.0), (r.width()-hw).max(r.width()/2.0));
                    let mut cy = (y * r.height() / 100.0).clamp(hh.min(r.height()/2.0), (r.height()-hh).max(r.height()/2.0));
                    let obstacles: Vec<_> = dom::qsa(&format!("{scope} .profile-info, {scope} .edit-banner")).iter().map(|protected| {
                        let p = protected.get_bounding_client_rect();
                        (p.left()-r.left()-hw, p.right()-r.left()+hw, p.top()-r.top()-hh, p.bottom()-r.top()+hh)
                    }).collect();
                    let mut xs = vec![cx, hw, r.width()-hw];
                    let mut ys = vec![cy, hh, r.height()-hh];
                    for &(left,right,top,bottom) in &obstacles { xs.extend([left,right]); ys.extend([top,bottom]); }
                    let mut candidates = Vec::new();
                    for a in xs { for &b in &ys {
                        if a >= hw && a <= r.width()-hw && b >= hh && b <= r.height()-hh && obstacles.iter().all(|&(left,right,top,bottom)| !(a>left && a<right && b>top && b<bottom)) { candidates.push((a,b)); }
                    }}
                    candidates.sort_by(|a,b| ((a.0-cx).powi(2)+(a.1-cy).powi(2)).total_cmp(&((b.0-cx).powi(2)+(b.1-cy).powi(2))));
                    if let Some(&(a,b)) = candidates.first() { cx = a; cy = b; }
                    else { dom::set_text("#bannerStudioHint", "No room here. Shorten the label or use a smaller size."); return false; }
                    x = cx / r.width() * 100.0;
                    y = cy / r.height() * 100.0;
                }
            }
        }
        // Custom labels keep their own coordinates; built-in elements live in
        // the layout map. A custom label may also have a layout entry for its
        // opacity and stacking, so check the custom list first.
        let mut matched_custom = false;
        if let Some(item) = self
            .appearance
            .banner_custom_texts
            .iter_mut()
            .find(|item| item.id == key)
        {
            item.x = x;
            item.y = y;
            matched_custom = true;
        }
        if matched_custom {
            if let Some(conf) = self.appearance.banner_layout.get_mut(key) {
                conf.x = x;
                conf.y = y;
            }
        } else if let Some(conf) = self.appearance.banner_layout.get_mut(key) {
            conf.x = x;
            conf.y = y;
        } else {
            return false;
        }
        for el in dom::qsa("[data-banner-el], [data-banner-custom]") {
            let el_key = dom::get_attr_el(&el, "data-banner-el")
                .or_else(|| dom::get_attr_el(&el, "data-banner-custom"))
                .unwrap_or_default();
            if el_key != key {
                continue;
            }
            dom::set_style(&el, "--bx", &x.to_string());
            dom::set_style(&el, "--by", &y.to_string());
        }
        true
    }

    pub fn reset_banner_layout(&mut self) {
        let before = self.banner_snapshot();
        self.appearance.banner_layout = data::default_banner_layout();
        self.appearance.banner_text_styles.clear();
        self.banner_drag = None;
        self.set_banner_guides(None, None);
        for item in &mut self.appearance.banner_custom_texts {
            item.x = if item.base_x.is_finite() { item.base_x } else { 50.0 };
            item.y = if item.base_y.is_finite() { item.base_y } else { 38.0 };
        }
        let saved = self.persist_banner_layout();
        self.apply_banner_look();
        self.render_banner_custom_texts();
        self.commit_banner_edit(before);
        self.toast(
            if saved {
                "Banner layout reset"
            } else {
                "Banner layout reset — not saved on this device"
            },
            if saved { "rotate" } else { "alert" },
        );
    }

    pub fn toggle_banner_element(&mut self, key: &str) {
        let before = self.banner_snapshot();
        let Some(conf) = self.appearance.banner_layout.get_mut(key) else {
            return;
        };
        conf.on = !conf.on;
        let on = conf.on;
        let saved = self.persist_banner_layout();
        self.apply_banner_look();
        self.commit_banner_edit(before);
        let label = data::banner_label(key);
        self.toast(
            &if saved {
                format!("{label} {}", if on { "shown" } else { "hidden" })
            } else {
                format!(
                    "{label} {} — layout not saved on this device",
                    if on { "shown" } else { "hidden" }
                )
            },
            if on { "check" } else { "x" },
        );
    }

    fn open_banner_file_picker(&self) {
        // Defer the click out of the document click handler: dispatching it
        // synchronously would re-enter the handler's closure.
        Timeout::new(0, || {
            if let Some(input) = dom::by_id("bannerFileInput") {
                if let Some(input) = input.dyn_ref::<HtmlInputElement>() {
                    input.set_value("");
                    if let Some(html) = input.dyn_ref::<web_sys::HtmlElement>() {
                        let _ = html.click();
                    }
                }
            }
        })
        .forget();
    }

    pub fn pick_banner_photo(&mut self) {
        self.palette_pick_pending = false;
        self.open_banner_file_picker();
    }

    /// Opens the picker in palette mode: the chosen photo becomes the banner
    /// and its colors are sampled as soon as the file is read.
    pub fn pick_photo_for_palette(&mut self) {
        self.palette_pick_pending = true;
        self.open_banner_file_picker();
    }

    /// Samples the current banner photo into a palette and selects it. When
    /// there is no banner photo yet, asks for one first.
    pub fn match_palette_from_photo(&mut self) {
        let photo = self.appearance.banner_photo.trim().to_string();
        if photo.is_empty() {
            self.pick_photo_for_palette();
            return;
        }
        self.apply_photo_palette(&photo);
    }

    fn apply_photo_palette(&mut self, url: &str) {
        let source = url.to_string();
        crate::photo::palette_from_image_url(url, move |palette| {
            let source = source.clone();
            with_app_mut(|app| {
                let Some(palette) = palette else {
                    app.toast("Couldn't read colors from that photo", "alert");
                    return;
                };
                let name = palette.name.clone();
                let fingerprint = crate::photo::photo_fingerprint(&source);
                app.save_ui_text("photoPalette", &palette.encode());
                app.save_ui_text("photoPaletteFp", &fingerprint.to_string());
                app.save_ui_text("palette", "photo");
                app.appearance.photo_palette = Some(palette);
                app.appearance.photo_palette_fp = Some(fingerprint);
                app.appearance.palette = "photo".into();
                app.apply_appearance();
                app.render_game_space();
                let message = if app.banner_photo_unsaved {
                    format!("Photo palette · {name} · photo not saved")
                } else {
                    format!("Photo palette · {name}")
                };
                app.toast(&message, "palette");
            });
        });
    }

    pub fn use_default_banner(&mut self) {
        self.appearance.banner_photo.clear();
        self.appearance.banner = true;
        self.banner_photo_unsaved = false;
        crate::host::clear_banner_photo();
        self.apply_appearance();
        self.render_game_space();
        self.toast("Default banner restored", "rotate");
    }

    pub fn handle_banner_file_input(&mut self) {
        let Some(input) = dom::by_id("bannerFileInput") else {
            return;
        };
        let Some(input) = input.dyn_ref::<HtmlInputElement>() else {
            return;
        };
        let file = input.files().and_then(|files| files.get(0));
        input.set_value("");
        if let Some(file) = file {
            self.handle_banner_file(file);
        }
    }

    fn handle_banner_file(&mut self, file: File) {
        let kind = file.type_();
        if !kind.starts_with("image/") {
            self.palette_pick_pending = false;
            self.toast("Choose an image file", "alert");
            return;
        }
        if file.size() > 12.0 * 1024.0 * 1024.0 {
            self.palette_pick_pending = false;
            self.toast("Image is too large · max 12 MB", "alert");
            return;
        }
        let Ok(reader) = FileReader::new() else {
            self.palette_pick_pending = false;
            self.toast("Could not read that image", "alert");
            return;
        };
        let reader_clone = reader.clone();
        let onload = Closure::wrap(Box::new(move || {
            if let Ok(result) = reader_clone.result() {
                if let Some(url) = result.as_string() {
                    if !url.is_empty() {
                        let (wants_palette, keeps_photo_palette) = with_app_mut(|app| {
                            let wants_palette = app.palette_pick_pending;
                            let keeps_photo_palette = app.appearance.palette == "photo";
                            app.palette_pick_pending = false;
                            (wants_palette, keeps_photo_palette)
                        });
                        // Re-encode the picked file into a compact stored copy
                        // before it becomes the banner and the palette source.
                        crate::photo::compress_banner_photo(&url, move |compact| {
                            with_app_mut(|app| {
                                let saved = crate::host::save_banner_photo(&compact);
                                if !saved {
                                    // Never leave an older photo on disk that
                                    // would silently replace this one later.
                                    crate::host::clear_banner_photo();
                                }
                                app.banner_photo_unsaved = !saved;
                                app.appearance.banner_photo = compact.clone();
                                app.appearance.banner = true;
                                app.apply_appearance();
                                app.render_game_space();
                                if wants_palette || keeps_photo_palette {
                                    // Keep an active photo accent in step with
                                    // the photo the user just chose.
                                    app.apply_photo_palette(&compact);
                                } else if saved {
                                    app.toast("Banner photo applied", "image");
                                } else {
                                    app.toast("Banner photo applied · not saved", "alert");
                                }
                            });
                        });
                    }
                }
            }
        }) as Box<dyn FnMut()>);
        reader.set_onload(Some(onload.as_ref().unchecked_ref()));
        onload.forget();
        let onerror = Closure::wrap(Box::new(|| {
            with_app_mut(|app| {
                app.palette_pick_pending = false;
                app.toast("Could not read that image", "alert");
            });
        }) as Box<dyn FnMut()>);
        reader.set_onerror(Some(onerror.as_ref().unchecked_ref()));
        onerror.forget();
        let _ = reader.read_as_data_url(&file);
    }

    pub fn pick_banner_font(&self) {
        if let Some(input) = dom::by_id("bannerFontInput") {
            if let Some(input) = input.dyn_ref::<HtmlInputElement>() {
                input.set_value("");
                if let Some(html) = input.dyn_ref::<web_sys::HtmlElement>() {
                    let _ = html.click();
                }
            }
        }
    }

    pub fn handle_banner_font_input(&mut self) {
        self.toast("Custom fonts are not supported in this build", "alert");
    }

    pub fn open_banner_menu(&mut self) {
        if self.layer_open("bannerMenuLayer") {
            return;
        }
        self.open_layer("bannerMenuLayer");
        if let Some(first) = dom::qs("#bannerMenuLayer .banner-menu-btn") {
            dom::focus_el(&first);
        }
    }

    pub fn close_banner_menu(&mut self) {
        self.close_layer("bannerMenuLayer");
    }

    pub fn schedule_banner_whisper(&mut self, delay: u32) {
        if let Some(timer) = self.banner_whisper_timer.take() {
            timer.cancel();
        }
        self.banner_whisper_timer = Timeout::new(delay, || {
            with_app_mut(|app| app.show_banner_whisper());
        })
        .into();
    }

    pub fn show_banner_whisper(&mut self) {
        if self.active_screen != "home" {
            self.schedule_banner_whisper(12_000 + (js_sys::Math::random() * 16_000.0) as u32);
            return;
        }
        let special = self.special_whisper_for_now();
        let line = special
            .as_ref()
            .map(|(_, text)| text.clone())
            .unwrap_or_else(|| {
                data::BANNER_WHISPERS
                    [(js_sys::Math::random() * data::BANNER_WHISPERS.len() as f64) as usize
                        % data::BANNER_WHISPERS.len()]
                    .to_string()
            });
        let shown = self.spawn_banner_whisper(&line);
        if shown {
            if let Some((key, _)) = special {
                if self.egg.whisper_flags.insert(key.clone()) {
                    self.mark_egg_found("night-whisper", false);
                }
            }
        }
        self.schedule_banner_whisper(12_000 + (js_sys::Math::random() * 16_000.0) as u32);
    }

    pub fn whisper_now(&self, text: &str) -> bool {
        self.spawn_banner_whisper(text)
    }

    fn spawn_banner_whisper(&self, text: &str) -> bool {
        let Some(layer) = dom::by_id("bannerWhisperLayer") else {
            return false;
        };
        let spot = data::BANNER_WHISPER_SPOTS
            [(js_sys::Math::random() * data::BANNER_WHISPER_SPOTS.len() as f64) as usize
                % data::BANNER_WHISPER_SPOTS.len()];
        let x = spot.0 + (js_sys::Math::random() * 10.0 - 5.0);
        let y = spot.1 + (js_sys::Math::random() * 10.0 - 5.0);
        let rotation = js_sys::Math::random() * 5.0 - 2.5;
        let Ok(node) = dom::document().create_element("span") else {
            return false;
        };
        let _ = node.set_attribute("class", "banner-whisper");
        node.set_text_content(Some(text));
        dom::set_style(&node, "--wx", &format!("{x:.1}%"));
        dom::set_style(&node, "--wy", &format!("{y:.1}%"));
        dom::set_style(&node, "--wr", &format!("{rotation:.1}deg"));
        let _ = layer.append_child(&node);
        if self.appearance.reduce_motion {
            dom::add_class(&node, "is-visible");
            let node_clone = node.clone();
            Timeout::new(5_000, move || {
                let _ = node_clone.remove();
            })
            .forget();
        } else {
            let node_visible = node.clone();
            Timeout::new(16, move || {
                dom::add_class(&node_visible, "is-visible");
            })
            .forget();
            let node_leaving = node.clone();
            Timeout::new(4_400, move || {
                dom::add_class(&node_leaving, "is-leaving");
            })
            .forget();
            let node_remove = node.clone();
            Timeout::new(5_400, move || {
                let _ = node_remove.remove();
            })
            .forget();
        }
        true
    }

    /// Shows or hides the snap guide lines in the Banner Studio frame.
    pub fn set_banner_guides(&self, x: Option<f64>, y: Option<f64>) {
        let Some(frame) = dom::by_id("bannerStudioPreview") else {
            return;
        };
        if let Some(guide) = dom::qs_within(&frame, "[data-guide-x]") {
            dom::toggle_class(&guide, "is-visible", x.is_some());
            if let Some(value) = x {
                dom::set_style(&guide, "left", &format!("{value:.2}%"));
            }
        }
        if let Some(guide) = dom::qs_within(&frame, "[data-guide-y]") {
            dom::toggle_class(&guide, "is-visible", y.is_some());
            if let Some(value) = y {
                dom::set_style(&guide, "top", &format!("{value:.2}%"));
            }
        }
    }

    pub fn start_banner_drag(&mut self, event: &PointerEvent) {
        let Some(frame) = dom::by_id("bannerStudioPreview") else {
            return;
        };
        if event.pointer_type() == "mouse" && event.button() != 0 {
            return;
        }
        let Some(target) = event.target().and_then(|t| t.dyn_into::<Element>().ok()) else {
            return;
        };
        let Some(el) = dom::closest(&target, "[data-banner-el], [data-banner-custom]") else {
            return;
        };
        if !frame.contains(Some(el.as_ref())) {
            return;
        }
        let key = dom::get_attr_el(&el, "data-banner-el")
            .or_else(|| dom::get_attr_el(&el, "data-banner-custom"))
            .unwrap_or_default();
        if key.is_empty() {
            return;
        }
        let visible = if let Some(conf) = self.appearance.banner_layout.get(&key) {
            conf.on
        } else {
            self.appearance
                .banner_custom_texts
                .iter()
                .any(|item| item.id == key)
        };
        if !visible {
            return;
        }
        self.select_banner_type_target(&key);

        let frame_rect = frame.get_bounding_client_rect();
        let el_rect = el.get_bounding_client_rect();
        let offset_x = (el_rect.left() - frame_rect.left() + el_rect.width() / 2.0)
            - (event.client_x() as f64 - frame_rect.left());
        let offset_y = (el_rect.top() - frame_rect.top() + el_rect.height() / 2.0)
            - (event.client_y() as f64 - frame_rect.top());
        let before = self.banner_snapshot();
        self.banner_drag = Some(crate::state::BannerDrag {
            el: el.clone(),
            key,
            pointer_id: event.pointer_id(),
            offset_x,
            offset_y,
            half_w: el_rect.width() / 2.0,
            half_h: el_rect.height() / 2.0,
            moved: false,
            before,
        });
        dom::add_class(&el, "is-dragging");
        dom::focus_el(&el);
        event.prevent_default();
    }

    pub fn move_banner_drag(&mut self, event: &PointerEvent) {
        let Some(drag) = self.banner_drag.as_mut() else {
            return;
        };
        if event.pointer_id() != drag.pointer_id {
            return;
        }
        let Some(frame) = dom::by_id("bannerStudioPreview") else {
            return;
        };
        let rect = frame.get_bounding_client_rect();
        let min_x = drag.half_w.min(rect.width() / 2.0);
        let max_x = (rect.width() - drag.half_w).max(rect.width() / 2.0);
        let min_y = drag.half_h.min(rect.height() / 2.0);
        let max_y = (rect.height() - drag.half_h).max(rect.height() / 2.0);
        let center_x = (event.client_x() as f64 - rect.left() + drag.offset_x)
            .clamp(min_x, max_x);
        let center_y = (event.client_y() as f64 - rect.top() + drag.offset_y)
            .clamp(min_y, max_y);
        let mut x = (center_x / rect.width() * 100.0 * 100.0).round() / 100.0;
        let mut y = (center_y / rect.height() * 100.0 * 100.0).round() / 100.0;
        let key = drag.key.clone();
        drag.moved = true;
        // Snap to the center line and to the other visible elements' centers.
        let threshold = 2.4_f64;
        let mut xs: Vec<f64> = vec![50.0, 25.0, 75.0];
        let mut ys: Vec<f64> = vec![50.0, 25.0, 75.0];
        for (other_key, conf) in &self.appearance.banner_layout {
            if other_key == &key || !conf.on {
                continue;
            }
            if conf.x.is_finite() {
                xs.push(conf.x);
            }
            if conf.y.is_finite() {
                ys.push(conf.y);
            }
        }
        for item in &self.appearance.banner_custom_texts {
            if item.id == key {
                continue;
            }
            let on = self
                .appearance
                .banner_layout
                .get(&item.id)
                .map(|conf| conf.on)
                .unwrap_or(true);
            if on {
                if item.x.is_finite() {
                    xs.push(item.x);
                }
                if item.y.is_finite() {
                    ys.push(item.y);
                }
            }
        }
        let mut guide_x = None;
        if let Some(target) = xs
            .iter()
            .copied()
            .filter(|candidate| (x - candidate).abs() <= threshold)
            .min_by(|a, b| (x - a).abs().total_cmp(&(x - b).abs()))
        {
            x = target;
            guide_x = Some(target);
        }
        let mut guide_y = None;
        if let Some(target) = ys
            .iter()
            .copied()
            .filter(|candidate| (y - candidate).abs() <= threshold)
            .min_by(|a, b| (y - a).abs().total_cmp(&(y - b).abs()))
        {
            y = target;
            guide_y = Some(target);
        }
        self.set_banner_guides(guide_x, guide_y);
        self.set_banner_position(&key, x, y);
        event.prevent_default();
    }

    pub fn end_banner_drag(&mut self) {
        let Some(drag) = self.banner_drag.take() else {
            return;
        };
        dom::remove_class(&drag.el, "is-dragging");
        self.set_banner_guides(None, None);
        if drag.moved {
            let saved = self.persist_banner_layout();
            let label = data::banner_label(&drag.key);
            self.commit_banner_edit(drag.before);
            if saved {
                self.toast(&format!("{label} moved"), "sliders");
            } else {
                self.toast(
                    &format!("{label} moved — layout not saved on this device"),
                    "alert",
                );
            }
        }
    }

    pub fn nudge_banner_element(&mut self, event: &KeyboardEvent) {
        let Some(target) = event.target().and_then(|t| t.dyn_into::<Element>().ok()) else {
            return;
        };
        let Some(el) = dom::closest(&target, "[data-banner-el], [data-banner-custom]") else {
            return;
        };
        let Some(frame) = dom::by_id("bannerStudioPreview") else {
            return;
        };
        let delta = match event.key().as_str() {
            "ArrowLeft" => (-1.0, 0.0),
            "ArrowRight" => (1.0, 0.0),
            "ArrowUp" => (0.0, -1.0),
            "ArrowDown" => (0.0, 1.0),
            _ => return,
        };
        let key = dom::get_attr_el(&el, "data-banner-el")
            .or_else(|| dom::get_attr_el(&el, "data-banner-custom"))
            .unwrap_or_default();
        let conf = self
            .appearance
            .banner_layout
            .get(&key)
            .cloned()
            .or_else(|| {
                self.appearance
                    .banner_custom_texts
                    .iter()
                    .find(|item| item.id == key)
                    .map(|item| BannerConf {
                        x: item.x,
                        y: item.y,
                        on: true,
                        ..Default::default()
                    })
            });
        let Some(conf) = conf else {
            return;
        };
        if !conf.on {
            return;
        }
        event.prevent_default();
        let rect = frame.get_bounding_client_rect();
        let el_rect = el.get_bounding_client_rect();
        let pct_half_w = el_rect.width() / 2.0 / rect.width() * 100.0;
        let pct_half_h = el_rect.height() / 2.0 / rect.height() * 100.0;
        let step = if event.shift_key() { 2.0 } else { 0.5 };
        let x = (conf.x + delta.0 * step).clamp(pct_half_w, 100.0 - pct_half_w);
        let y = (conf.y + delta.1 * step).clamp(pct_half_h, 100.0 - pct_half_h);
        let before = self.banner_snapshot();
        self.set_banner_position(
            &key,
            (x * 100.0).round() / 100.0,
            (y * 100.0).round() / 100.0,
        );
        let _ = self.persist_banner_layout();
        self.commit_banner_edit(before);
    }

    pub fn banner_snapshot(&self) -> BannerSnapshot {
        BannerSnapshot {
            layout: self.appearance.banner_layout.clone(),
            custom_texts: self.appearance.banner_custom_texts.clone(),
            text_styles: self.appearance.banner_text_styles.clone(),
            text_seq: self.banner_text_seq,
        }
    }

    /// Records one completed edit in the undo stack and refreshes the
    /// undo/redo buttons. No-op edits are ignored.
    pub fn commit_banner_edit(&mut self, before: BannerSnapshot) {
        let after = self.banner_snapshot();
        // Position and visibility edits already save as they are applied.
        // Adding a label or changing typography can leave the map unchanged.
        if before != after {
            let saved = self.persist_banner_layout();
            dom::set_text("#bannerSaveStatus", if saved { "Saved" } else { "Could not save" });
        }
        if self.banner_history.record(before, after) {
            self.sync_banner_history_controls();
        }
    }

    /// Starts a slider gesture: the snapshot from the first input event is
    /// kept until the matching change event finishes the gesture.
    pub fn begin_banner_slider_edit(&mut self) {
        if self.banner_slider_before.is_none() {
            self.banner_slider_before = Some(self.banner_snapshot());
        }
    }

    pub fn finish_banner_slider_edit(&mut self) {
        if let Some(before) = self.banner_slider_before.take() {
            self.commit_banner_edit(before);
        }
    }

    pub fn sync_banner_history_controls(&self) {
        for (id, enabled) in [
            ("bannerUndoBtn", self.banner_history.can_undo()),
            ("bannerRedoBtn", self.banner_history.can_redo()),
        ] {
            let Some(button) = dom::by_id(id) else {
                continue;
            };
            if enabled {
                let _ = button.remove_attribute("disabled");
            } else {
                let _ = button.set_attribute("disabled", "");
            }
        }
    }

    fn set_banner_snapshot(&mut self, snapshot: BannerSnapshot) {
        self.appearance.banner_layout = snapshot.layout;
        self.appearance.banner_custom_texts = snapshot.custom_texts;
        self.appearance.banner_text_styles = snapshot.text_styles;
        self.banner_text_seq = snapshot.text_seq;
    }

    pub fn restore_banner_snapshot(&mut self, snapshot: BannerSnapshot) -> bool {
        self.set_banner_snapshot(snapshot);
        self.banner_drag = None;
        self.banner_slider_before = None;
        self.set_banner_guides(None, None);
        let saved = self.persist_banner_layout();
        self.apply_banner_look();
        self.render_banner_custom_list();
        self.render_banner_type_options(None);
        self.sync_banner_composer();
        self.sync_banner_history_controls();
        saved
    }

    pub fn undo_banner_edit(&mut self) {
        let current = self.banner_snapshot();
        let Some(previous) = self.banner_history.undo(&current) else {
            self.toast("Nothing to undo", "info");
            return;
        };
        let saved = self.restore_banner_snapshot(previous);
        if saved {
            self.toast("Banner edit undone", "undo");
        } else {
            self.toast("Banner edit undone — not saved on this device", "alert");
        }
    }

    pub fn redo_banner_edit(&mut self) {
        let current = self.banner_snapshot();
        let Some(next) = self.banner_history.redo(&current) else {
            self.toast("Nothing to redo", "info");
            return;
        };
        let saved = self.restore_banner_snapshot(next);
        if saved {
            self.toast("Banner edit redone", "redo");
        } else {
            self.toast("Banner edit redone — not saved on this device", "alert");
        }
    }

    pub fn align_banner_elements(&mut self, align: BannerAlign) {
        let mut keys: Vec<String> = Vec::new();
        let mut points: Vec<(f64, f64)> = Vec::new();
        for key in ["kernel", "alive", "word", "beta", "status"] {
            if let Some(conf) = self.banner_conf_for(key) {
                if conf.on {
                    keys.push(key.to_string());
                    points.push((conf.x, conf.y));
                }
            }
        }
        for item in &self.appearance.banner_custom_texts {
            let on = self
                .appearance
                .banner_layout
                .get(&item.id)
                .map(|conf| conf.on)
                .unwrap_or(true);
            if on {
                keys.push(item.id.clone());
                points.push((item.x, item.y));
            }
        }
        if points.is_empty() {
            self.toast("No visible banner elements to align", "alert");
            return;
        }
        let before = self.banner_snapshot();
        if !align_banner_positions(&mut points, align) {
            let message = match align {
                BannerAlign::DistributeH | BannerAlign::DistributeV => {
                    "Spread at least three elements with different positions to distribute"
                }
                _ => "Elements are already aligned",
            };
            self.toast(message, "info");
            return;
        }
        for (key, (x, y)) in keys.iter().zip(points.iter()) {
            self.set_banner_position(key, *x, *y);
        }
        let saved = self.persist_banner_layout();
        self.commit_banner_edit(before);
        let label = match align {
            BannerAlign::Left => "Aligned left",
            BannerAlign::Center => "Centered elements",
            BannerAlign::Right => "Aligned right",
            BannerAlign::DistributeH => "Distributed horizontally",
            BannerAlign::DistributeV => "Distributed vertically",
        };
        if saved {
            self.toast(label, "sliders");
        } else {
            self.toast(&format!("{label} — not saved on this device"), "alert");
        }
    }

    pub fn toggle_banner_safe_area(&mut self) {
        self.banner_safe_area = !self.banner_safe_area;
        let on = self.banner_safe_area;
        if let Some(frame) = dom::by_id("bannerStudioPreview") {
            dom::toggle_class(&frame, "is-safe-preview", on);
        }
        for button in dom::qsa("[data-banner-safe-area]") {
            dom::toggle_class(&button, "is-on", on);
            dom::set_attr_el(&button, "aria-checked", if on { "true" } else { "false" });
        }
        self.toast(
            if on {
                "Safe area preview on"
            } else {
                "Safe area preview off"
            },
            "smartphone",
        );
    }

    /// True while a keyboard shortcut must not trigger undo/redo: another
    /// screen, an open layer or onboarding, or focus inside a text field.
    pub fn banner_shortcut_blocked(&self) -> bool {
        if self.onboard.visible || self.active_screen != "banner" {
            return true;
        }
        for layer in [
            "searchLayer",
            "modalLayer",
            "sheetLayer",
            "powerLayer",
            "bannerMenuLayer",
            "eggSheetLayer",
            "sessionLayer",
            "logSheetLayer",
        ] {
            if self.layer_open(layer) {
                return true;
            }
        }
        if let Some(active) = dom::document().active_element() {
            let tag = active.tag_name().to_ascii_uppercase();
            if matches!(tag.as_str(), "INPUT" | "TEXTAREA" | "SELECT") {
                return true;
            }
            if let Some(node) = dom::closest(&active, "[contenteditable]") {
                if dom::get_attr_el(&node, "contenteditable")
                    .map(|value| value != "false")
                    .unwrap_or(false)
                {
                    return true;
                }
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::BannerHistory;

    #[cfg(feature = "pages")]
    #[test]
    fn preview_restores_labels_and_type_without_trusting_storage() {
        let mut snapshot = BannerSnapshot::default();
        snapshot.custom_texts.push(CustomText {
            id: "label-2".into(), text: "Starlight".into(),
            x: 150.0, y: 25.0, base_x: 50.0, base_y: 25.0,
        });
        snapshot.text_styles.insert(
            "label-2".into(),
            TextStyle { font: "default".into(), size: 130.0 },
        );
        let raw = serde_json::to_string(&snapshot).unwrap();
        let restored = decode_preview_banner(&raw).unwrap();
        assert_eq!(restored.custom_texts[0].text, "Starlight");
        assert_eq!(restored.custom_texts[0].x, 100.0);
        assert_eq!(restored.text_styles["label-2"].size, 130.0);
        assert_eq!(restored.text_seq, 2);
        assert!(decode_preview_banner(&encode_banner_layout(&snapshot.layout).unwrap()).is_none());
        assert!(decode_preview_banner("invalid").is_none());
    }

    #[test]
    fn sanitize_banner_conf_clamps_opacity_z_and_position() {
        let clean = sanitize_banner_conf(&BannerConf {
            x: 155.0,
            y: -20.0,
            on: false,
            opacity: 0.01,
            z: 99,
        });
        assert_eq!(clean.x, 100.0);
        assert_eq!(clean.y, 0.0);
        assert!(!clean.on);
        assert_eq!(clean.opacity, BANNER_MIN_OPACITY);
        assert_eq!(clean.z, BANNER_MAX_Z);

        let non_finite = sanitize_banner_conf(&BannerConf {
            x: f64::NAN,
            y: f64::INFINITY,
            on: true,
            opacity: f64::NAN,
            z: -4,
        });
        assert_eq!(non_finite.x, 50.0);
        assert_eq!(non_finite.y, 50.0);
        assert_eq!(non_finite.opacity, 1.0);
        assert_eq!(non_finite.z, 0);

        let full = sanitize_banner_conf(&BannerConf {
            opacity: 3.0,
            z: BANNER_MAX_Z + 3,
            ..Default::default()
        });
        assert_eq!(full.opacity, 1.0);
        assert_eq!(full.z, BANNER_MAX_Z);
    }

    #[test]
    fn sanitize_banner_layout_merges_defaults_and_bounds_custom_labels() {
        let mut raw = HashMap::new();
        raw.insert(
            "kernel".into(),
            BannerConf {
                x: -5.0,
                y: 140.0,
                on: false,
                opacity: 0.02,
                z: 42,
            },
        );
        raw.insert(
            "label-keep".into(),
            BannerConf {
                x: 30.0,
                y: 40.0,
                on: true,
                opacity: 0.5,
                z: 8,
            },
        );
        raw.insert(format!("label-{}", "x".repeat(40)), BannerConf::default());
        raw.insert("not-a-label".into(), BannerConf::default());

        let layout = sanitize_banner_layout(&raw);
        let defaults = data::default_banner_layout();
        // All five built-in slots survive even when storage is partial.
        for key in ["kernel", "alive", "word", "beta", "status"] {
            assert!(layout.contains_key(key), "missing {key}");
        }
        let kernel = &layout["kernel"];
        assert_eq!(kernel.x, 0.0);
        assert_eq!(kernel.y, 100.0);
        assert!(!kernel.on);
        assert_eq!(kernel.opacity, BANNER_MIN_OPACITY);
        assert_eq!(kernel.z, BANNER_MAX_Z);
        assert_eq!(layout["alive"].x, defaults["alive"].x);
        assert_eq!(layout["label-keep"].x, 30.0);
        assert_eq!(layout["label-keep"].opacity, 0.5);
        assert!(!layout.keys().any(|key| key.len() > 32));
        assert!(!layout.contains_key("not-a-label"));

        let mut many = HashMap::new();
        for index in 0..80 {
            many.insert(format!("label-{index:02}"), BannerConf::default());
        }
        let capped = sanitize_banner_layout(&many);
        let labels = capped.keys().filter(|key| key.starts_with("label-")).count();
        assert_eq!(labels, 64);
        assert!(capped.contains_key("label-00"));
        assert!(capped.contains_key("label-63"));
        assert!(!capped.contains_key("label-64"));
    }

    #[test]
    fn banner_layout_encoding_roundtrips_and_repairs_storage() {
        let mut layout = data::default_banner_layout();
        if let Some(word) = layout.get_mut("word") {
            word.opacity = 0.6;
            word.z = 9;
        }
        layout.insert(
            "label-1".into(),
            BannerConf {
                x: 12.5,
                y: 88.0,
                on: true,
                opacity: 0.4,
                z: 5,
            },
        );
        let raw = encode_banner_layout(&layout).expect("encodes");
        let decoded = decode_banner_layout(&raw).expect("decodes");
        assert_eq!(decoded["word"].opacity, 0.6);
        assert_eq!(decoded["word"].z, 9);
        assert_eq!(decoded["label-1"].x, 12.5);
        assert_eq!(decoded["label-1"].opacity, 0.4);

        // Old entries without opacity/z get safe defaults instead of failing.
        let legacy =
            decode_banner_layout(r##"{"kernel":{"x":10.0,"y":20.0,"on":true}}"##)
                .expect("legacy layout decodes");
        assert_eq!(legacy["kernel"].x, 10.0);
        assert_eq!(legacy["kernel"].y, 20.0);
        assert_eq!(legacy["kernel"].opacity, 1.0);
        assert_eq!(legacy["kernel"].z, 0);
        assert_eq!(
            legacy["status"].x,
            data::default_banner_layout()["status"].x
        );

        assert!(decode_banner_layout("not json").is_none());
        assert!(decode_banner_layout(r#"{"kernel":"nope"}"#).is_none());
        assert!(decode_banner_layout("[]").is_none());
    }

    #[test]
    fn every_banner_preset_sanitizes_inside_studio_ranges() {
        assert_eq!(data::BANNER_PRESETS.len(), 6);
        for (key, _) in data::BANNER_PRESETS {
            let preset = data::banner_preset(key).unwrap_or_else(|| panic!("preset {key}"));
            let clean = sanitize_banner_layout(&preset);
            for slot in ["kernel", "alive", "word", "beta", "status"] {
                let conf = clean
                    .get(slot)
                    .unwrap_or_else(|| panic!("{key} missing {slot}"));
                let original = &preset[slot];
                assert!((0.0..=100.0).contains(&conf.x), "{key} {slot} x");
                assert!((0.0..=100.0).contains(&conf.y), "{key} {slot} y");
                assert_eq!(conf.opacity, 1.0, "{key} {slot} opacity");
                assert!((0..=BANNER_MAX_Z).contains(&conf.z), "{key} {slot} z");
                assert_eq!(conf.x, original.x, "{key} {slot} x changed");
                assert_eq!(conf.y, original.y, "{key} {slot} y changed");
            }
        }
        assert!(data::banner_preset("missing").is_none());
    }

    fn snapshot(seq: u32) -> BannerSnapshot {
        BannerSnapshot {
            layout: HashMap::new(),
            custom_texts: Vec::new(),
            text_styles: HashMap::new(),
            text_seq: seq,
        }
    }

    #[test]
    fn align_and_distribute_positions() {
        let mut points = [(10.0, 20.0), (30.0, 40.0), (80.0, 60.0)];
        assert!(align_banner_positions(&mut points, BannerAlign::Left));
        assert_eq!(points, [(10.0, 20.0), (10.0, 40.0), (10.0, 60.0)]);
        assert!(!align_banner_positions(&mut points, BannerAlign::Left));

        // Right aligns to the current maximum x.
        let mut right = [(12.0, 1.0), (88.0, 2.0), (40.0, 3.0)];
        assert!(align_banner_positions(&mut right, BannerAlign::Right));
        assert_eq!(right.iter().map(|p| p.0).collect::<Vec<_>>(), [88.0, 88.0, 88.0]);

        let mut centered = [(12.0, 1.0), (88.0, 2.0)];
        assert!(align_banner_positions(&mut centered, BannerAlign::Center));
        assert_eq!(centered.iter().map(|p| p.0).collect::<Vec<_>>(), [50.0, 50.0]);
        assert!(!align_banner_positions(&mut centered, BannerAlign::Center));

        let mut spread = [(0.0, 0.0), (10.0, 0.0), (25.0, 0.0), (100.0, 0.0)];
        assert!(align_banner_positions(&mut spread, BannerAlign::DistributeH));
        assert_eq!(spread[0].0, 0.0);
        assert_eq!(spread[1].0, 33.33);
        assert_eq!(spread[2].0, 66.67);
        assert_eq!(spread[3].0, 100.0);
        assert!(!align_banner_positions(&mut spread, BannerAlign::DistributeH));

        let mut vertical = [(0.0, 20.0), (0.0, 50.0), (0.0, 90.0), (0.0, 10.0)];
        assert!(align_banner_positions(&mut vertical, BannerAlign::DistributeV));
        assert_eq!(vertical[3].1, 10.0);
        assert_eq!(vertical[0].1, 36.67);
        assert_eq!(vertical[1].1, 63.33);
        assert_eq!(vertical[2].1, 90.0);
    }

    #[test]
    fn distribute_needs_three_points_with_span() {
        let mut two = [(10.0, 0.0), (90.0, 0.0)];
        let original = two;
        assert!(!align_banner_positions(&mut two, BannerAlign::DistributeH));
        assert_eq!(two, original);

        let mut stacked = [(50.0, 10.0), (50.0, 20.0), (50.0, 30.0)];
        let original = stacked;
        assert!(!align_banner_positions(&mut stacked, BannerAlign::DistributeH));
        assert_eq!(stacked, original);

        let mut empty: [(f64, f64); 0] = [];
        assert!(!align_banner_positions(&mut empty, BannerAlign::Left));
    }

    #[test]
    fn align_keys_map_and_reject_unknown() {
        assert_eq!(BannerAlign::from_key("left"), Some(BannerAlign::Left));
        assert_eq!(BannerAlign::from_key("center"), Some(BannerAlign::Center));
        assert_eq!(BannerAlign::from_key("right"), Some(BannerAlign::Right));
        assert_eq!(
            BannerAlign::from_key("distribute-h"),
            Some(BannerAlign::DistributeH)
        );
        assert_eq!(
            BannerAlign::from_key("distribute-v"),
            Some(BannerAlign::DistributeV)
        );
        assert_eq!(BannerAlign::from_key("diagonal"), None);
    }

    #[test]
    fn banner_history_undo_redo_and_cap() {
        let mut history = BannerHistory::default();
        assert!(!history.can_undo());
        assert!(!history.can_redo());
        assert!(!history.record(snapshot(1), snapshot(1)));
        assert!(history.record(snapshot(1), snapshot(2)));
        assert!(history.can_undo());
        assert!(!history.can_redo());

        let prev = history.undo(&snapshot(2)).expect("undo snapshot");
        assert_eq!(prev, snapshot(1));
        assert!(!history.can_undo());
        assert!(history.can_redo());
        let next = history.redo(&snapshot(1)).expect("redo snapshot");
        assert_eq!(next, snapshot(2));
        assert!(history.can_undo());
        assert!(!history.can_redo());

        // A fresh edit clears the redo branch.
        assert!(history.undo(&snapshot(2)).is_some());
        assert!(history.can_redo());
        assert!(history.record(snapshot(1), snapshot(3)));
        assert!(!history.can_redo());

        let mut capped = BannerHistory::default();
        for step in 0..50u32 {
            assert!(capped.record(snapshot(step), snapshot(step + 1)));
        }
        let mut current = snapshot(50);
        let mut oldest = 0;
        let mut count = 0;
        while let Some(previous) = capped.undo(&current) {
            current = previous;
            oldest = current.text_seq;
            count += 1;
        }
        assert_eq!(count, BannerHistory::MAX);
        assert_eq!(oldest, 10);
    }

    #[test]
    fn studio_markup_and_styles_expose_history_and_safe_area() {
        let html = include_str!("../index.html");
        let css = include_str!("../styles.css");
        for needle in [
            "id=\"bannerUndoBtn\"",
            "data-action=\"banner-undo\"",
            "id=\"bannerRedoBtn\"",
            "data-action=\"banner-redo\"",
            "class=\"studio-safe-area\"",
            "id=\"i-undo\"",
            "id=\"i-redo\"",
            "id=\"i-align-left\"",
            "id=\"i-align-center\"",
            "id=\"i-align-right\"",
            "id=\"i-distribute-x\"",
            "id=\"i-distribute-y\"",
        ] {
            assert!(html.contains(needle), "index.html missing {needle}");
        }
        for needle in [
            ".studio-safe-area",
            ".studio-frame.is-safe-preview .studio-safe-area",
            ".banner-align-grid",
            ".banner-history-btn",
        ] {
            assert!(css.contains(needle), "styles.css missing {needle}");
        }
    }
}
