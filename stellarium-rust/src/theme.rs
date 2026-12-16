//! Material 3 color roles for the Noph UI engine.
//!
//! Noph UI exposes its Material You palette as `--np-color-*` custom
//! properties. The web build cannot import a Svelte theme at runtime, so the
//! same role names are generated here from the selected source colour. Tones
//! are produced in OKLCH and gamut-mapped back to sRGB, which keeps the ramps
//! even in both light and dark schemes.

const FALLBACK: &str = "#bcc7ff";

#[derive(Clone, Copy, Debug, Default)]
pub struct Rgb {
    pub r: f64,
    pub g: f64,
    pub b: f64,
}

impl Rgb {
    pub fn from_hex(hex: &str) -> Self {
        let raw = hex.trim().trim_start_matches('#');
        let expanded;
        let hex = if raw.len() == 3 {
            expanded = raw
                .chars()
                .flat_map(|ch| [ch, ch])
                .collect::<String>();
            expanded.as_str()
        } else if raw.len() >= 6 {
            &raw[..6]
        } else {
            return Self::from_hex(FALLBACK);
        };
        let parse = |start: usize| {
            u8::from_str_radix(&hex[start..start + 2], 16).unwrap_or(0) as f64 / 255.0
        };
        Self {
            r: parse(0),
            g: parse(2),
            b: parse(4),
        }
    }

    pub fn to_hex(self) -> String {
        let channel = |value: f64| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
        format!(
            "#{:02x}{:02x}{:02x}",
            channel(self.r),
            channel(self.g),
            channel(self.b)
        )
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Oklch {
    pub l: f64,
    pub c: f64,
    pub h: f64,
}

fn to_linear(value: f64) -> f64 {
    if value <= 0.040_45 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

fn to_srgb(value: f64) -> f64 {
    if value <= 0.003_130_8 {
        12.92 * value
    } else {
        1.055 * value.powf(1.0 / 2.4) - 0.055
    }
}

fn linear_to_oklab(r: f64, g: f64, b: f64) -> (f64, f64, f64) {
    let l = 0.412_221_470_8 * r + 0.536_332_536_3 * g + 0.051_445_992_9 * b;
    let m = 0.211_903_498_2 * r + 0.680_699_545_1 * g + 0.107_396_956_6 * b;
    let s = 0.088_302_461_9 * r + 0.281_718_837_6 * g + 0.629_978_700_5 * b;

    let l = l.cbrt();
    let m = m.cbrt();
    let s = s.cbrt();

    (
        0.210_454_255_3 * l + 0.793_617_785_0 * m - 0.004_072_046_8 * s,
        1.977_998_495_1 * l - 2.428_592_205_0 * m + 0.450_593_709_9 * s,
        0.025_904_037_1 * l + 0.782_771_766_2 * m - 0.808_675_766_0 * s,
    )
}

fn oklab_to_linear(l: f64, a: f64, b: f64) -> (f64, f64, f64) {
    let l_ = l + 0.396_337_777_4 * a + 0.215_803_757_3 * b;
    let m_ = l - 0.105_561_345_8 * a - 0.063_854_172_8 * b;
    let s_ = l - 0.089_484_177_5 * a - 1.291_485_548_0 * b;

    let l = l_ * l_ * l_;
    let m = m_ * m_ * m_;
    let s = s_ * s_ * s_;

    (
        4.076_741_662_1 * l - 3.307_711_591_3 * m + 0.230_969_929_2 * s,
        -1.268_438_004_6 * l + 2.609_757_401_1 * m - 0.341_319_396_5 * s,
        -0.004_196_086_3 * l - 0.703_418_614_7 * m + 1.707_614_701_0 * s,
    )
}

/// Converts an sRGB colour (channels in 0..=1) to OKLCH.
pub fn rgb_to_oklch(r: f64, g: f64, b: f64) -> Oklch {
    let (l, a, b) = linear_to_oklab(to_linear(r), to_linear(g), to_linear(b));
    let c = (a * a + b * b).sqrt();
    let h = b.atan2(a).to_degrees().rem_euclid(360.0);
    Oklch { l, c, h }
}

pub fn hex_to_oklch(hex: &str) -> Oklch {
    let rgb = Rgb::from_hex(hex);
    rgb_to_oklch(rgb.r, rgb.g, rgb.b)
}

/// Formats an OKLCH colour as sRGB hex, reducing chroma until it fits the gamut.
pub fn oklch_to_hex(l: f64, c: f64, h: f64) -> String {
    oklch_to_rgb(l, c, h).to_hex()
}

fn relative_luminance(hex: &str) -> f64 {
    let rgb = Rgb::from_hex(hex);
    0.2126 * to_linear(rgb.r) + 0.7152 * to_linear(rgb.g) + 0.0722 * to_linear(rgb.b)
}

/// WCAG contrast ratio between two sRGB hex colours.
pub fn contrast_ratio(a: &str, b: &str) -> f64 {
    let la = relative_luminance(a);
    let lb = relative_luminance(b);
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

fn oklch_to_rgb(l: f64, c: f64, h: f64) -> Rgb {
    let radians = h.to_radians();
    let mut chroma = c.max(0.0);
    for _ in 0..16 {
        let (lr, lg, lb) = oklab_to_linear(
            l.clamp(0.0, 1.0),
            chroma * radians.cos(),
            chroma * radians.sin(),
        );
        if (-0.000_5..=1.000_5).contains(&lr)
            && (-0.000_5..=1.000_5).contains(&lg)
            && (-0.000_5..=1.000_5).contains(&lb)
        {
            return Rgb {
                r: to_srgb(lr.clamp(0.0, 1.0)),
                g: to_srgb(lg.clamp(0.0, 1.0)),
                b: to_srgb(lb.clamp(0.0, 1.0)),
            };
        }
        chroma *= 0.9;
    }
    let (lr, lg, lb) = oklab_to_linear(l.clamp(0.0, 1.0), 0.0, 0.0);
    Rgb {
        r: to_srgb(lr.clamp(0.0, 1.0)),
        g: to_srgb(lg.clamp(0.0, 1.0)),
        b: to_srgb(lb.clamp(0.0, 1.0)),
    }
}

fn tone_lightness(tone: f64) -> f64 {
    // Material tones are perceptual. OKLab L is close enough to a straight
    // tone/100 ramp, and it keeps the dark surfaces genuinely dark.
    (tone / 100.0).clamp(0.0, 1.0)
}

fn tone(source: &Oklch, tone: f64, chroma: f64) -> String {
    oklch_to_rgb(
        tone_lightness(tone),
        chroma.max(0.0),
        source.h,
    )
    .to_hex()
}

fn shifted(source: &Oklch, hue: f64) -> Oklch {
    Oklch {
        l: source.l,
        c: source.c,
        h: (source.h + hue).rem_euclid(360.0),
    }
}

/// Applies the accent-intensity slider to a normal palette colour. Lightness
/// stays put so the palette keeps its identity while chroma moves.
pub fn accent_hex(hex: &str, intensity: f64) -> String {
    let source = hex_to_oklch(hex);
    let factor = (0.12 + 0.88 * intensity.clamp(0.0, 2.0)).clamp(0.1, 1.9);
    let chroma = (source.c * factor).clamp(0.0, 0.21);
    oklch_to_rgb(source.l, chroma, source.h).to_hex()
}

pub fn rgb_string(hex: &str) -> String {
    let rgb = Rgb::from_hex(hex);
    format!(
        "{}, {}, {}",
        (rgb.r * 255.0).round() as u8,
        (rgb.g * 255.0).round() as u8,
        (rgb.b * 255.0).round() as u8
    )
}

pub fn role<'a>(roles: &'a [(&'static str, String)], name: &str) -> &'a str {
    roles
        .iter()
        .find(|(key, _)| *key == name)
        .map(|(_, value)| value.as_str())
        .unwrap_or(FALLBACK)
}

/// The Noph UI role set, resolved for the active light or dark scheme.
pub fn noph_scheme(source_hex: &str, dark: bool, intensity: f64) -> Vec<(&'static str, String)> {
    let source = hex_to_oklch(source_hex);
    let boost = (0.34 + 0.66 * intensity.clamp(0.0, 2.0)).clamp(0.3, 1.7);
    let primary_c = (source.c.max(0.045) * 1.55 * boost).clamp(0.03, 0.20);
    let secondary_c = (primary_c * 0.34).max(0.008);
    let tertiary_c = (primary_c * 0.56).max(0.012);
    let neutral_c = (primary_c * 0.032).max(0.002);
    let variant_c = (primary_c * 0.075).max(0.004);
    let error_c = (0.15 * boost).clamp(0.05, 0.2);
    let tertiary = shifted(&source, 62.0);
    let error = Oklch {
        l: source.l,
        c: error_c,
        h: 27.0,
    };

    let neutral = Oklch {
        l: source.l,
        c: neutral_c,
        h: source.h,
    };
    let variant = Oklch {
        l: source.l,
        c: variant_c,
        h: source.h,
    };

    let t = |palette: &Oklch, tone_value: f64, chroma: f64| tone(palette, tone_value, chroma);

    let mut roles: Vec<(&'static str, String)> = Vec::with_capacity(42);
    let mut push = |name: &'static str, value: String| roles.push((name, value));

    if dark {
        push("primary", t(&source, 80.0, primary_c));
        push("on-primary", t(&source, 20.0, primary_c * 0.2));
        push("primary-container", t(&source, 30.0, primary_c));
        push("on-primary-container", t(&source, 90.0, primary_c * 0.2));
        push("primary-fixed", t(&source, 80.0, primary_c));
        push("primary-fixed-dim", t(&source, 70.0, primary_c));
        push("on-primary-fixed", t(&source, 20.0, primary_c * 0.2));
        push("on-primary-fixed-variant", t(&source, 30.0, primary_c * 0.2));

        push("secondary", t(&source, 80.0, secondary_c));
        push("on-secondary", t(&source, 20.0, secondary_c * 0.2));
        push("secondary-container", t(&source, 30.0, secondary_c));
        push("on-secondary-container", t(&source, 90.0, secondary_c * 0.2));
        push("secondary-fixed", t(&source, 80.0, secondary_c));
        push("secondary-fixed-dim", t(&source, 70.0, secondary_c));
        push("on-secondary-fixed", t(&source, 20.0, secondary_c * 0.2));
        push("on-secondary-fixed-variant", t(&source, 30.0, secondary_c * 0.2));

        push("tertiary", t(&tertiary, 80.0, tertiary_c));
        push("on-tertiary", t(&tertiary, 20.0, tertiary_c * 0.2));
        push("tertiary-container", t(&tertiary, 30.0, tertiary_c));
        push("on-tertiary-container", t(&tertiary, 90.0, tertiary_c * 0.2));
        push("tertiary-fixed", t(&tertiary, 80.0, tertiary_c));
        push("tertiary-fixed-dim", t(&tertiary, 70.0, tertiary_c));
        push("on-tertiary-fixed", t(&tertiary, 20.0, tertiary_c * 0.2));
        push("on-tertiary-fixed-variant", t(&tertiary, 30.0, tertiary_c * 0.2));

        push("error", t(&error, 80.0, error_c));
        push("on-error", t(&error, 20.0, error_c * 0.2));
        push("error-container", t(&error, 30.0, error_c));
        push("on-error-container", t(&error, 90.0, error_c * 0.2));

        push("background", t(&neutral, 6.0, neutral_c));
        push("on-background", t(&neutral, 90.0, neutral_c));
        push("surface", t(&neutral, 6.0, neutral_c));
        push("on-surface", t(&neutral, 90.0, neutral_c));
        push("surface-variant", t(&variant, 30.0, variant_c));
        push("on-surface-variant", t(&variant, 80.0, variant_c));
        push("surface-dim", t(&neutral, 6.0, neutral_c));
        push("surface-bright", t(&neutral, 24.0, neutral_c));
        push("surface-container-lowest", t(&neutral, 4.0, neutral_c));
        push("surface-container-low", t(&neutral, 10.0, neutral_c));
        push("surface-container", t(&neutral, 12.0, neutral_c));
        push("surface-container-high", t(&neutral, 17.0, neutral_c));
        push("surface-container-highest", t(&neutral, 22.0, neutral_c));
        push("outline", t(&variant, 60.0, variant_c));
        push("outline-variant", t(&variant, 30.0, variant_c));
        push("inverse-surface", t(&neutral, 90.0, neutral_c));
        push("inverse-on-surface", t(&neutral, 20.0, neutral_c));
        push("inverse-primary", t(&source, 40.0, primary_c));
    } else {
        push("primary", t(&source, 40.0, primary_c));
        push("on-primary", t(&source, 100.0, 0.0));
        push("primary-container", t(&source, 90.0, primary_c * 0.6));
        push("on-primary-container", t(&source, 10.0, primary_c * 0.2));
        push("primary-fixed", t(&source, 80.0, primary_c));
        push("primary-fixed-dim", t(&source, 70.0, primary_c));
        push("on-primary-fixed", t(&source, 20.0, primary_c * 0.2));
        push("on-primary-fixed-variant", t(&source, 30.0, primary_c * 0.2));

        push("secondary", t(&source, 40.0, secondary_c));
        push("on-secondary", t(&source, 100.0, 0.0));
        push("secondary-container", t(&source, 90.0, secondary_c));
        push("on-secondary-container", t(&source, 10.0, secondary_c * 0.2));
        push("secondary-fixed", t(&source, 80.0, secondary_c));
        push("secondary-fixed-dim", t(&source, 70.0, secondary_c));
        push("on-secondary-fixed", t(&source, 20.0, secondary_c * 0.2));
        push("on-secondary-fixed-variant", t(&source, 30.0, secondary_c * 0.2));

        push("tertiary", t(&tertiary, 40.0, tertiary_c));
        push("on-tertiary", t(&tertiary, 100.0, 0.0));
        push("tertiary-container", t(&tertiary, 90.0, tertiary_c * 0.6));
        push("on-tertiary-container", t(&tertiary, 10.0, tertiary_c * 0.2));
        push("tertiary-fixed", t(&tertiary, 80.0, tertiary_c));
        push("tertiary-fixed-dim", t(&tertiary, 70.0, tertiary_c));
        push("on-tertiary-fixed", t(&tertiary, 20.0, tertiary_c * 0.2));
        push("on-tertiary-fixed-variant", t(&tertiary, 30.0, tertiary_c * 0.2));

        push("error", t(&error, 40.0, error_c));
        push("on-error", t(&error, 100.0, 0.0));
        push("error-container", t(&error, 90.0, error_c * 0.6));
        push("on-error-container", t(&error, 10.0, error_c * 0.2));

        push("background", t(&neutral, 98.0, neutral_c));
        push("on-background", t(&neutral, 10.0, neutral_c));
        push("surface", t(&neutral, 98.0, neutral_c));
        push("on-surface", t(&neutral, 10.0, neutral_c));
        push("surface-variant", t(&variant, 90.0, variant_c));
        push("on-surface-variant", t(&variant, 30.0, variant_c));
        push("surface-dim", t(&neutral, 87.0, neutral_c));
        push("surface-bright", t(&neutral, 98.0, neutral_c));
        push("surface-container-lowest", t(&neutral, 100.0, neutral_c));
        push("surface-container-low", t(&neutral, 96.0, neutral_c));
        push("surface-container", t(&neutral, 94.0, neutral_c));
        push("surface-container-high", t(&neutral, 92.0, neutral_c));
        push("surface-container-highest", t(&neutral, 90.0, neutral_c));
        push("outline", t(&variant, 50.0, variant_c));
        push("outline-variant", t(&variant, 80.0, variant_c));
        push("inverse-surface", t(&neutral, 20.0, neutral_c));
        push("inverse-on-surface", t(&neutral, 95.0, neutral_c));
        push("inverse-primary", t(&source, 80.0, primary_c));
    }

    push("surface-tint", t(&source, if dark { 80.0 } else { 40.0 }, primary_c));
    push("scrim", "#000000".into());
    push("shadow", "#000000".into());
    roles
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data;

    const PALETTE_KEYS: [&str; 6] = ["periwinkle", "mint", "peach", "rose", "sky", "gold"];
    const LIGHT_SURFACES: [&str; 3] = ["#f5f3f9", "#ffffff", "#f8f7fb"];
    const DARK_SURFACES: [&str; 3] = ["#08080c", "#121217", "#17171e"];
    const BLACK_SURFACES: [&str; 3] = ["#000000", "#0a0a0d", "#101014"];

    #[test]
    fn every_palette_keeps_text_contrast_on_light_dark_and_black() {
        assert!(contrast_ratio("#000000", "#ffffff") > 20.0);
        assert!((contrast_ratio("#777777", "#ffffff") - 4.48).abs() < 0.05);
        for key in PALETTE_KEYS {
            let palette = data::palette(key);
            let light = accent_hex(&palette.light_text, 1.0);
            let dark = accent_hex(&palette.dark_text, 1.0);
            let accent = accent_hex(&palette.hex, 1.0);
            for surface in LIGHT_SURFACES {
                let ratio = contrast_ratio(&light, surface);
                assert!(
                    ratio >= 4.5,
                    "{key} light accent text on {surface}: {ratio:.2}"
                );
            }
            for surface in DARK_SURFACES.iter().chain(BLACK_SURFACES.iter()) {
                let ratio = contrast_ratio(&dark, surface);
                assert!(
                    ratio >= 4.5,
                    "{key} dark accent text on {surface}: {ratio:.2}"
                );
            }
            let ink_on_accent = contrast_ratio(&palette.ink, &accent);
            assert!(
                ink_on_accent >= 4.5,
                "{key} ink on solid accent: {ink_on_accent:.2}"
            );
        }
    }

    #[test]
    fn text_tokens_keep_secondary_contrast_on_light_dark_and_black() {
        // Mirrors --text-3 in styles.css (.device[data-theme=...]).
        for surface in LIGHT_SURFACES {
            let ratio = contrast_ratio("#655f73", surface);
            assert!(ratio >= 4.5, "light --text-3 on {surface}: {ratio:.2}");
            let text2 = contrast_ratio("#514c64", surface);
            assert!(text2 >= 4.5, "light --text-2 on {surface}: {text2:.2}");
        }
        for surface in DARK_SURFACES.iter().chain(BLACK_SURFACES.iter()) {
            let ratio = contrast_ratio("#8b8799", surface);
            assert!(ratio >= 4.5, "dark --text-3 on {surface}: {ratio:.2}");
            let text2 = contrast_ratio("#b8b5c7", surface);
            assert!(text2 >= 4.5, "dark --text-2 on {surface}: {text2:.2}");
        }
    }

    #[test]
    fn noph_scheme_roles_keep_contrast_in_light_and_dark() {
        for key in PALETTE_KEYS {
            let source = data::palette(key).hex;
            for dark in [false, true] {
                let scheme = noph_scheme(&source, dark, 1.0);
                let color = |name: &str| {
                    scheme
                        .iter()
                        .find(|(role, _)| *role == name)
                        .map(|(_, value)| value.as_str())
                        .unwrap_or_else(|| panic!("missing role {name}"))
                };
                let pairs = [
                    ("on-primary", "primary"),
                    ("on-secondary", "secondary"),
                    ("on-tertiary", "tertiary"),
                    ("on-error", "error"),
                    ("on-primary-container", "primary-container"),
                    ("on-secondary-container", "secondary-container"),
                    ("on-surface", "surface"),
                    ("on-surface", "surface-container-low"),
                    ("on-surface", "surface-container-high"),
                    ("on-surface", "background"),
                    ("on-surface-variant", "surface"),
                    ("on-surface-variant", "surface-container"),
                    ("primary", "surface"),
                    ("primary", "surface-container-low"),
                    ("primary", "surface-container-high"),
                ];
                for (fg, bg) in pairs {
                    let ratio = contrast_ratio(color(fg), color(bg));
                    assert!(
                        ratio >= 4.5,
                        "{key} dark={dark} {fg} on {bg}: {ratio:.2}"
                    );
                }
                let outline = contrast_ratio(color("outline"), color("surface-container"));
                assert!(
                    outline >= 3.0,
                    "{key} dark={dark} outline on surface-container: {outline:.2}"
                );
            }
        }
    }
}
