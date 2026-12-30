//! One-tap theme packs and user-saved theme presets.
//!
//! Built-in packs are compiled in so they always work offline. Custom packs
//! are stored as a small JSON list under `stellarium.customThemePack`, with
//! every field validated before it can touch the appearance state.

use serde::{Deserialize, Serialize};

use crate::data;
use crate::dom;
use crate::host;
use crate::modals::{ModalInput, ModalOptions};
use crate::state::{App, ModalAction};

/// Maximum number of user-saved packs. Built-ins are always available.
pub const MAX_CUSTOM_PACKS: usize = 6;
const MAX_NAME_CHARS: usize = 24;
const STORAGE_VERSION: u8 = 1;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ThemePack {
    pub name: String,
    pub theme: String,
    pub palette: String,
    pub corners: String,
    pub nav_style: String,
    pub tab_labels: String,
    pub gradient: f64,
    pub accent_intensity: f64,
    pub nav_radius: f64,
    pub nav_vibrant: bool,
    pub blur: bool,
    pub banner_theme_mode: String,
    pub banner_theme: String,
    /// True only for the compiled-in packs; never serialized.
    #[serde(skip)]
    pub builtin: bool,
}

impl Default for ThemePack {
    fn default() -> Self {
        Self {
            name: String::new(),
            theme: "dark".into(),
            palette: "periwinkle".into(),
            corners: "rounded".into(),
            nav_style: "floating".into(),
            tab_labels: "selected".into(),
            gradient: 50.0,
            accent_intensity: 100.0,
            nav_radius: 20.0,
            nav_vibrant: false,
            blur: true,
            banner_theme_mode: "auto".into(),
            banner_theme: "night".into(),
            builtin: false,
        }
    }
}

impl ThemePack {
    fn builtin(
        name: &str,
        theme: &str,
        palette: &str,
        corners: &str,
        nav_style: &str,
        tab_labels: &str,
        gradient: f64,
        accent_intensity: f64,
        nav_radius: f64,
        nav_vibrant: bool,
        blur: bool,
        banner_theme: &str,
    ) -> Self {
        Self {
            name: name.into(),
            theme: theme.into(),
            palette: palette.into(),
            corners: corners.into(),
            nav_style: nav_style.into(),
            tab_labels: tab_labels.into(),
            gradient,
            accent_intensity,
            nav_radius,
            nav_vibrant,
            blur,
            banner_theme_mode: "auto".into(),
            banner_theme: banner_theme.into(),
            builtin: true,
        }
    }

    pub fn tagline(&self) -> &'static str {
        if !self.builtin {
            return "Saved preset";
        }
        match self.name.as_str() {
            "Moonlit" => "Dark · Periwinkle",
            "Solar" => "Light · Gold",
            "Nebula" => "Black · Rose",
            "Paper" => "Light · Mint",
            "Monochrome" => "Black · Muted",
            _ => "Theme pack",
        }
    }

    /// Preview background used by the mini cards; auto/system resolve to dark.
    fn preview_tone(&self) -> &'static str {
        match self.theme.as_str() {
            "light" => "is-light",
            "black" => "is-black",
            _ => "is-dark",
        }
    }
}

/// The five built-in theme packs shown in Personalization.
pub fn builtin_packs() -> Vec<ThemePack> {
    vec![
        ThemePack::builtin(
            "Moonlit",
            "dark",
            "periwinkle",
            "rounded",
            "floating",
            "selected",
            50.0,
            100.0,
            20.0,
            false,
            true,
            "night",
        ),
        ThemePack::builtin(
            "Solar",
            "light",
            "gold",
            "rounded",
            "floating",
            "always",
            30.0,
            110.0,
            20.0,
            true,
            true,
            "afternoon",
        ),
        ThemePack::builtin(
            "Nebula",
            "black",
            "rose",
            "smooth",
            "floating",
            "selected",
            70.0,
            125.0,
            26.0,
            true,
            true,
            "night",
        ),
        ThemePack::builtin(
            "Paper",
            "light",
            "mint",
            "soft",
            "floating",
            "always",
            20.0,
            70.0,
            14.0,
            false,
            false,
            "morning",
        ),
        ThemePack::builtin(
            "Monochrome",
            "black",
            "periwinkle",
            "soft",
            "floating",
            "selected",
            45.0,
            0.0,
            12.0,
            false,
            false,
            "night",
        ),
    ]
}

/// Trims and normalizes a pack name. Returns an empty string when nothing
/// usable is left.
pub fn clean_pack_name(raw: &str) -> String {
    let joined = raw
        .chars()
        .filter(|ch| !ch.is_control())
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    joined.chars().take(MAX_NAME_CHARS).collect()
}

fn valid_theme(value: &str) -> bool {
    matches!(value, "dark" | "light" | "black" | "system" | "auto")
}

fn valid_palette(value: &str) -> bool {
    matches!(
        value,
        "copper" | "periwinkle" | "mint" | "peach" | "rose" | "sky" | "gold" | "photo"
    )
}

fn valid_corners(value: &str) -> bool {
    matches!(value, "rounded" | "smooth" | "soft")
}

fn valid_tab_labels(value: &str) -> bool {
    matches!(value, "always" | "selected" | "never")
}

fn valid_banner_theme(value: &str) -> bool {
    matches!(value, "morning" | "afternoon" | "evening" | "night")
}

/// Coerces every field of a stored or saved pack into a safe shape. Unknown
/// enum values fall back to defaults and numbers are clamped to the same
/// ranges the Appearance controls accept. Empty names are rejected.
pub fn sanitize_pack(mut pack: ThemePack) -> Option<ThemePack> {
    let name = clean_pack_name(&pack.name);
    if name.is_empty() {
        return None;
    }
    pack.name = name;
    if !valid_theme(&pack.theme) {
        pack.theme = "dark".into();
    }
    if !valid_palette(&pack.palette) {
        pack.palette = "periwinkle".into();
    }
    if !valid_corners(&pack.corners) {
        pack.corners = "rounded".into();
    }
    if !matches!(pack.nav_style.as_str(), "floating" | "docked") {
        pack.nav_style = "floating".into();
    }
    if !valid_tab_labels(&pack.tab_labels) {
        pack.tab_labels = "selected".into();
    }
    if !pack.gradient.is_finite() {
        pack.gradient = 50.0;
    }
    pack.gradient = pack.gradient.clamp(0.0, 100.0);
    if !pack.accent_intensity.is_finite() {
        pack.accent_intensity = 100.0;
    }
    pack.accent_intensity = pack.accent_intensity.clamp(0.0, 200.0);
    if !pack.nav_radius.is_finite() {
        pack.nav_radius = 20.0;
    }
    pack.nav_radius = pack.nav_radius.clamp(0.0, 28.0);
    if !matches!(pack.banner_theme_mode.as_str(), "auto" | "fixed") {
        pack.banner_theme_mode = "auto".into();
    }
    if !valid_banner_theme(&pack.banner_theme) {
        pack.banner_theme = "night".into();
    }
    pack.builtin = false;
    Some(pack)
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
struct StoredPacks {
    version: u8,
    packs: Vec<ThemePack>,
}

impl Default for StoredPacks {
    fn default() -> Self {
        Self {
            version: STORAGE_VERSION,
            packs: Vec::new(),
        }
    }
}

fn reserved_name(name: &str) -> bool {
    builtin_packs()
        .iter()
        .any(|pack| pack.name.eq_ignore_ascii_case(name))
}

/// Serializes the custom packs into the compact stored form.
pub fn encode_custom(packs: &[ThemePack]) -> Option<String> {
    let cleaned: Vec<ThemePack> = packs
        .iter()
        .filter_map(|pack| sanitize_pack(pack.clone()))
        .take(MAX_CUSTOM_PACKS)
        .collect();
    let stored = StoredPacks {
        version: STORAGE_VERSION,
        packs: cleaned,
    };
    serde_json::to_string(&stored).ok()
}

/// Validates raw preset entries one at a time, dropping malformed entries,
/// duplicates, built-in names and entries past the preset limit. Returns the
/// accepted packs and how many entries were rejected.
pub fn sanitize_preset_values(entries: &[serde_json::Value]) -> (Vec<ThemePack>, usize) {
    let mut out: Vec<ThemePack> = Vec::new();
    let mut rejected = 0usize;
    // Parse each entry on its own so one malformed pack cannot discard the
    // rest of the list.
    for entry in entries {
        let Ok(pack) = serde_json::from_value::<ThemePack>(entry.clone()) else {
            rejected += 1;
            continue;
        };
        let Some(pack) = sanitize_pack(pack) else {
            rejected += 1;
            continue;
        };
        if reserved_name(&pack.name)
            || out
                .iter()
                .any(|existing| existing.name.eq_ignore_ascii_case(&pack.name))
            || out.len() >= MAX_CUSTOM_PACKS
        {
            rejected += 1;
            continue;
        }
        out.push(pack);
    }
    (out, rejected)
}

/// Parses and sanitizes stored custom packs, dropping malformed entries,
/// duplicates, and names that collide with the built-ins.
pub fn decode_custom(raw: &str) -> Vec<ThemePack> {
    let Ok(stored) = serde_json::from_str::<serde_json::Value>(raw) else {
        return Vec::new();
    };
    let Some(packs) = stored.get("packs").and_then(|value| value.as_array()) else {
        return Vec::new();
    };
    sanitize_preset_values(packs).0
}

impl App {
    /// Built-in packs followed by the user's saved presets.
    pub fn all_theme_packs(&self) -> Vec<ThemePack> {
        let mut packs = builtin_packs();
        packs.extend(self.theme_custom.iter().cloned());
        packs
    }

    fn pack_matches(&self, pack: &ThemePack) -> bool {
        let look = &self.appearance;
        look.theme == pack.theme
            && look.palette == pack.palette
            && look.corners == pack.corners
            && look.nav_style == pack.nav_style
            && look.tab_labels == pack.tab_labels
            && (look.gradient - pack.gradient).abs() < 0.01
            && (look.accent_intensity - pack.accent_intensity).abs() < 0.01
            && (look.nav_radius - pack.nav_radius).abs() < 0.01
            && look.nav_vibrant == pack.nav_vibrant
            && look.blur == pack.blur
            && look.banner_theme_mode == pack.banner_theme_mode
            && look.banner_theme == pack.banner_theme
    }

    pub fn render_theme_packs(&self) {
        let packs = self.all_theme_packs();
        let html: String = packs
            .iter()
            .map(|pack| {
                let active = self.pack_matches(pack);
                let preview_palette = if pack.palette == "photo" {
                    data::palette("periwinkle")
                } else {
                    data::palette(&pack.palette)
                };
                let name = dom::html_escape(&pack.name);
                let delete = if pack.builtin {
                    String::new()
                } else {
                    format!(
                        r##"<button class="theme-pack-del" type="button" data-theme-pack-delete="{}" aria-label="Delete {} preset" title="Delete preset"><svg class="i"><use href="#i-x"/></svg></button>"##,
                        name, name
                    )
                };
                format!(
                    r##"<div class="theme-pack{}">
  <button class="theme-pack-main" type="button" data-theme-pack="{}" aria-pressed="{}" aria-label="Apply {} theme pack">
    <span class="theme-pack-preview {}" style="--tp-accent:{};--tp-accent2:{};--tp-ink:{}" aria-hidden="true">
      <span class="tp-banner"></span>
      <span class="tp-card"></span>
      <span class="tp-card is-short"></span>
      <span class="tp-nav"><i></i><i></i><i></i><i></i></span>
    </span>
    <span class="theme-pack-copy">
      <strong>{}</strong>
      <small>{}</small>
    </span>
  </button>
  {}
</div>"##,
                    if active { " is-active" } else { "" },
                    name,
                    active,
                    name,
                    pack.preview_tone(),
                    preview_palette.hex,
                    preview_palette.hex2,
                    preview_palette.ink,
                    name,
                    dom::html_escape(pack.tagline()),
                    delete
                )
            })
            .collect();
        dom::set_html("#themePackGrid", &html);
    }

    /// Applies a built-in or saved pack to the current appearance and mirrors
    /// each changed preference. Returns false when the name is unknown.
    pub fn apply_theme_pack(&mut self, name: &str) -> bool {
        let Some(pack) = self.all_theme_packs().into_iter().find(|pack| pack.name == name) else {
            return false;
        };
        let palette = if pack.palette == "photo" && self.appearance.photo_palette.is_none() {
            "periwinkle".to_string()
        } else {
            pack.palette.clone()
        };
        self.appearance.theme = pack.theme.clone();
        self.appearance.palette = palette.clone();
        self.appearance.corners = pack.corners.clone();
        self.appearance.nav_style = pack.nav_style.clone();
        self.appearance.tab_labels = pack.tab_labels.clone();
        self.appearance.gradient = pack.gradient;
        self.appearance.accent_intensity = pack.accent_intensity;
        self.appearance.nav_radius = pack.nav_radius;
        self.appearance.nav_vibrant = pack.nav_vibrant;
        self.appearance.blur = pack.blur;
        self.appearance.banner_theme_mode = pack.banner_theme_mode.clone();
        self.appearance.banner_theme = pack.banner_theme.clone();

        self.save_ui_text("theme", &pack.theme);
        self.save_ui_text("palette", &palette);
        self.save_ui_text("corners", &pack.corners);
        self.save_ui_text("navStyle", &pack.nav_style);
        self.save_ui_text("tabLabels", &pack.tab_labels);
        self.save_ui_text("bannerThemeMode", &pack.banner_theme_mode);
        self.save_ui_text("bannerTheme", &pack.banner_theme);
        self.save_ui_num("gradient", pack.gradient);
        self.save_ui_num("accentIntensity", pack.accent_intensity);
        self.save_ui_num("navRadius", pack.nav_radius);
        self.save_ui_pref("navVibrant", pack.nav_vibrant);
        self.save_ui_pref("blurEffects", pack.blur);

        self.apply_appearance();
        self.render_theme_packs();
        self.render_game_space();
        self.toast(&format!("Theme pack · {}", pack.name), "sparkles");
        true
    }

    pub fn prompt_save_theme_preset(&mut self) {
        let mut options = ModalOptions::new("Save theme preset");
        options.body = "Save the current theme, palette, corners and navigation as a preset on this device.".into();
        options.icon = "i-sparkles".into();
        options.tone = "neutral".into();
        options.input = Some(ModalInput {
            value: String::new(),
            placeholder: "Preset name".into(),
            max_length: 24,
            label: "Preset name".into(),
        });
        options.cancel_label = "Cancel".into();
        options.confirm_label = "Save preset".into();
        options.action = Some(ModalAction::SaveThemePreset);
        self.open_modal(options);
    }

    /// Saves the current appearance as a named preset. `Ok(true)` means it
    /// was persisted; `Ok(false)` means it only lives in this session because
    /// local storage rejected the write.
    pub fn save_theme_preset(&mut self, raw_name: &str) -> Result<bool, String> {
        let name = clean_pack_name(raw_name);
        if name.is_empty() {
            return Err("Name cannot be empty".into());
        }
        if reserved_name(&name)
            || self
                .theme_custom
                .iter()
                .any(|pack| pack.name.eq_ignore_ascii_case(&name))
        {
            return Err("That name is already in use".into());
        }
        if self.theme_custom.len() >= MAX_CUSTOM_PACKS {
            return Err("Preset limit reached · delete one first".into());
        }
        let look = &self.appearance;
        let palette = if look.palette == "photo" && look.photo_palette.is_none() {
            "periwinkle".to_string()
        } else {
            look.palette.clone()
        };
        let pack = ThemePack {
            name: name.clone(),
            theme: look.theme.clone(),
            palette,
            corners: look.corners.clone(),
            nav_style: look.nav_style.clone(),
            tab_labels: look.tab_labels.clone(),
            gradient: look.gradient,
            accent_intensity: look.accent_intensity,
            nav_radius: look.nav_radius,
            nav_vibrant: look.nav_vibrant,
            blur: look.blur,
            banner_theme_mode: look.banner_theme_mode.clone(),
            banner_theme: look.banner_theme.clone(),
            builtin: false,
        };
        let Some(pack) = sanitize_pack(pack) else {
            return Err("Could not save that preset".into());
        };
        self.theme_custom.push(pack);
        let persisted = self.persist_theme_presets();
        self.render_theme_packs();
        Ok(persisted)
    }

    pub fn delete_theme_preset(&mut self, name: &str) {
        let Some(index) = self
            .theme_custom
            .iter()
            .position(|pack| pack.name == name)
        else {
            return;
        };
        self.theme_custom.remove(index);
        let persisted = self.persist_theme_presets();
        if self.theme_custom.is_empty() {
            host::clear_theme_packs();
        }
        self.render_theme_packs();
        self.toast(
            &if persisted {
                format!("Preset deleted · {name}")
            } else {
                "Preset removed — storage could not be updated".to_string()
            },
            "trash",
        );
    }

    pub(crate) fn persist_theme_presets(&self) -> bool {
        let Some(raw) = encode_custom(&self.theme_custom) else {
            return false;
        };
        host::save_theme_packs_raw(&raw)
    }

    pub fn load_custom_theme_packs(&mut self) {
        let Some(raw) = host::load_theme_packs_raw() else {
            self.theme_custom.clear();
            return;
        };
        self.theme_custom = decode_custom(&raw);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copper_and_legacy_palette_packs_roundtrip_without_migration() {
        for key in ["copper", "periwinkle", "mint", "photo"] {
            let pack = ThemePack {
                name: "Saved palette".into(),
                palette: key.into(),
                accent_intensity: 40.0,
                ..ThemePack::default()
            };
            let encoded = encode_custom(&[pack.clone()]).expect("encodes palette pack");
            assert_eq!(decode_custom(&encoded), vec![pack]);
        }
        let legacy = decode_custom(r#"{"version":1,"packs":[{"name":"Older pack"}]}"#);
        assert_eq!(legacy[0].palette, "periwinkle");
    }

    #[test]
    fn builtin_packs_are_valid_and_unique() {
        let packs = builtin_packs();
        assert_eq!(packs.len(), 5);
        for pack in &packs {
            assert!(pack.builtin);
            let clean = sanitize_pack(pack.clone()).expect("builtin pack is valid");
            assert_eq!(clean.name, pack.name);
            assert!(!reserved_name("not-a-builtin"));
        }
        let mut names: Vec<String> = packs.iter().map(|pack| pack.name.to_lowercase()).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), 5);
    }

    #[test]
    fn encode_decode_roundtrip_sanitizes_values() {
        let mut packs = vec![ThemePack {
            name: "  My   Pack  ".into(),
            theme: "light".into(),
            palette: "mint".into(),
            corners: "soft".into(),
            nav_style: "docked".into(),
            tab_labels: "always".into(),
            gradient: 250.0,
            accent_intensity: -20.0,
            nav_radius: 99.0,
            nav_vibrant: true,
            blur: false,
            banner_theme_mode: "fixed".into(),
            banner_theme: "evening".into(),
            builtin: false,
        }];
        let raw = encode_custom(&packs).expect("encodes");
        assert!(!raw.contains("builtin"));
        let decoded = decode_custom(&raw);
        assert_eq!(decoded.len(), 1);
        let pack = &decoded[0];
        assert_eq!(pack.name, "My Pack");
        assert_eq!(pack.gradient, 100.0);
        assert_eq!(pack.accent_intensity, 0.0);
        assert_eq!(pack.nav_radius, 28.0);
        assert!(!pack.builtin);
        packs.clear();
        let _ = packs;
    }

    #[test]
    fn decode_drops_bad_entries_and_reserved_names() {
        let raw = r##"{
          "version": 1,
          "packs": [
            {"name": "", "theme": "dark"},
            {"name": "Broken", "accent_intensity": "oops"},
            {"name": "Moonlit", "theme": "light"},
            {"name": "Keep", "theme": "weird", "palette": "nope", "corners": "x", "nav_style": "y", "tab_labels": "z", "gradient": 9999, "accent_intensity": -20},
            {"name": "keep", "theme": "dark"},
            {"name": "Second", "theme": "black"}
          ]
        }"##;
        let decoded = decode_custom(raw);
        assert_eq!(decoded.len(), 2);
        assert_eq!(decoded[0].name, "Keep");
        assert_eq!(decoded[0].theme, "dark");
        assert_eq!(decoded[0].palette, "periwinkle");
        assert_eq!(decoded[0].corners, "rounded");
        assert_eq!(decoded[0].nav_style, "floating");
        assert_eq!(decoded[0].tab_labels, "selected");
        assert_eq!(decoded[0].gradient, 100.0);
        assert_eq!(decoded[0].accent_intensity, 0.0);
        assert_eq!(decoded[1].name, "Second");
    }

    #[test]
    fn decode_rejects_garbage() {
        assert!(decode_custom("not json").is_empty());
        assert!(decode_custom("{}").is_empty());
        assert!(decode_custom(r#"{"packs": "nope"}"#).is_empty());
    }

    #[test]
    fn clean_pack_name_truncates_and_collapses() {
        let long = format!("  {}  ", "a".repeat(40));
        assert_eq!(clean_pack_name(&long).chars().count(), 24);
        assert_eq!(clean_pack_name("  Hello \n  World "), "Hello World");
        assert_eq!(clean_pack_name("   "), "");
    }
}
