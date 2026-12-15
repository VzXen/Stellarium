//! Samples the banner photo to build an accent palette.
//!
//! The photo is drawn cover-cropped onto a tiny offscreen canvas, then its
//! pixels are clustered in OKLCH so the derived palette follows the same
//! perceptual model as the built-in accents.

use std::rc::Rc;

use wasm_bindgen::closure::Closure;
use wasm_bindgen::JsCast;
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement, HtmlImageElement};

use crate::data::Palette;
use crate::theme;

const SAMPLE_W: u32 = 48;
const SAMPLE_H: u32 = 24;
const HUE_BINS: usize = 36;
const BIN_WIDTH: f64 = 360.0 / HUE_BINS as f64;

/// Longest side of the stored copy of the banner photo. The banner is drawn
/// cover-cropped on a phone-width card, so anything larger is wasted bytes.
const STORED_MAX_DIM: u32 = 1600;
/// Upper bound for the stored data URL so it fits comfortably in localStorage
/// (base64 inflates by a third and UTF-16 doubles it again).
pub const MAX_DATA_URL_CHARS: usize = 1_050_000;

#[derive(Clone, Copy)]
struct Sample {
    l: f64,
    c: f64,
    h: f64,
}

/// True only for base64 `data:image/...` URLs, the sole shape accepted for a
/// restored banner photo. Keeps arbitrary strings out of the CSS `url(...)`.
pub fn is_image_data_url(value: &str) -> bool {
    let Some(rest) = value.strip_prefix("data:image/") else {
        return false;
    };
    let Some((meta, payload)) = rest.split_once(',') else {
        return false;
    };
    let Some(kind) = meta.strip_suffix(";base64") else {
        return false;
    };
    !kind.is_empty()
        && kind
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'))
        && !payload.is_empty()
        && payload.len() <= MAX_DATA_URL_CHARS
        && payload
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'='))
}

/// Cheap FNV-1a fingerprint of the banner photo, used to tell whether the
/// saved photo palette still belongs to the photo on the banner.
pub fn photo_fingerprint(url: &str) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in url.as_bytes() {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

fn hue_distance(a: f64, b: f64) -> f64 {
    let diff = (a - b).abs() % 360.0;
    diff.min(360.0 - diff)
}

fn bin_center(bin: usize) -> f64 {
    (bin as f64 + 0.5) * BIN_WIDTH
}

fn hue_name(hue: f64, neutral: bool) -> &'static str {
    if neutral {
        return "Slate";
    }
    if hue >= 345.0 || hue < 20.0 {
        "Rose"
    } else if hue < 55.0 {
        "Coral"
    } else if hue < 110.0 {
        "Amber"
    } else if hue < 150.0 {
        "Fern"
    } else if hue < 195.0 {
        "Jade"
    } else if hue < 240.0 {
        "Lagoon"
    } else if hue < 285.0 {
        "Dusk"
    } else if hue < 320.0 {
        "Iris"
    } else {
        "Orchid"
    }
}

fn readable_light_text(hue: f64, chroma: f64) -> String {
    let mut lightness = 0.51;
    let mut color = theme::oklch_to_hex(lightness, chroma, hue);
    while lightness > 0.34 && theme::contrast_ratio(&color, "#f5f3f9") < 4.6 {
        lightness -= 0.02;
        color = theme::oklch_to_hex(lightness, chroma, hue);
    }
    color
}

/// Picks the weighted mean of the pixels around `center_h`, optionally
/// ignoring pixels closer than 28° to `exclude_h` so two accents stay distinct.
fn cluster(samples: &[Sample], center_h: f64, exclude_h: Option<f64>) -> Option<(f64, f64, f64)> {
    let mut sw = 0.0;
    let mut sl = 0.0;
    let mut sc = 0.0;
    let mut sx = 0.0;
    let mut sy = 0.0;
    for sample in samples {
        if hue_distance(sample.h, center_h) > 28.0 {
            continue;
        }
        if let Some(exclude) = exclude_h {
            if hue_distance(sample.h, exclude) < 28.0 {
                continue;
            }
        }
        let weight = sample.c + 0.002;
        sw += weight;
        sl += sample.l * weight;
        sc += sample.c * weight;
        let radians = sample.h.to_radians();
        sx += radians.cos() * weight;
        sy += radians.sin() * weight;
    }
    if sw <= 0.0 {
        return None;
    }
    let hue = sy.atan2(sx).to_degrees().rem_euclid(360.0);
    Some((sl / sw, sc / sw, hue))
}

/// Derives an accent palette from raw RGBA pixels (any size). Returns `None`
/// when there are no opaque pixels.
pub fn derive_palette(rgba: &[u8]) -> Option<Palette> {
    let mut samples: Vec<Sample> = Vec::new();
    let mut hist = [0.0f64; HUE_BINS];
    let mut sum_r = 0.0;
    let mut sum_g = 0.0;
    let mut sum_b = 0.0;
    let mut total_chroma = 0.0;
    for pixel in rgba.chunks_exact(4) {
        if pixel[3] < 128 {
            continue;
        }
        let r = pixel[0] as f64 / 255.0;
        let g = pixel[1] as f64 / 255.0;
        let b = pixel[2] as f64 / 255.0;
        let oklch = theme::rgb_to_oklch(r, g, b);
        samples.push(Sample {
            l: oklch.l,
            c: oklch.c,
            h: oklch.h,
        });
        total_chroma += oklch.c;
        sum_r += r;
        sum_g += g;
        sum_b += b;
        let mid = (1.0 - (oklch.l - 0.55).abs() / 0.55).clamp(0.0, 1.0);
        let weight = (oklch.c + 0.004) * (0.45 + 0.55 * mid);
        let bin = ((oklch.h / BIN_WIDTH).floor() as usize) % HUE_BINS;
        hist[bin] += weight;
    }
    let count = samples.len();
    if count == 0 {
        return None;
    }
    let avg_chroma = total_chroma / count as f64;
    let neutral = avg_chroma < 0.028;

    let mut primary: Option<(f64, f64, f64)> = None;
    let mut secondary: Option<(f64, f64, f64)> = None;
    let mut primary_hue = 265.0;

    if neutral {
        let n = count as f64;
        let mean = theme::rgb_to_oklch(sum_r / n, sum_g / n, sum_b / n);
        primary_hue = if mean.c >= 0.018 { mean.h } else { 265.0 };
    } else {
        let mut scores = [0.0f64; HUE_BINS];
        for index in 0..HUE_BINS {
            let prev = hist[(index + HUE_BINS - 1) % HUE_BINS];
            let next = hist[(index + 1) % HUE_BINS];
            scores[index] = prev * 0.35 + hist[index] + next * 0.35;
        }
        let best = (0..HUE_BINS)
            .max_by(|a, b| scores[*a].total_cmp(&scores[*b]))
            .unwrap_or(0);
        if let Some(found) = cluster(&samples, bin_center(best), None) {
            primary_hue = found.2;
            primary = Some(found);
            let peak = scores[best].max(f64::EPSILON);
            let second_bin = (0..HUE_BINS)
                .filter(|index| hue_distance(bin_center(*index), primary_hue) >= 40.0)
                .max_by(|a, b| scores[*a].total_cmp(&scores[*b]));
            if let Some(second_bin) = second_bin {
                if scores[second_bin] >= peak * 0.14 {
                    if let Some(found) = cluster(&samples, bin_center(second_bin), Some(primary_hue)) {
                        if found.1 > 0.02 {
                            secondary = Some(found);
                        }
                    }
                }
            }
        }
    }

    let (hex, hex2, ink, light_text, name) = if neutral {
        let hex = theme::oklch_to_hex(0.835, 0.03, primary_hue);
        let hex2 = theme::oklch_to_hex(0.755, 0.045, primary_hue);
        let ink = theme::oklch_to_hex(0.265, 0.03, primary_hue);
        let light = readable_light_text(primary_hue, 0.085);
        (hex.clone(), hex2, ink, light, hue_name(primary_hue, true))
    } else if let Some((p_l, p_c, h1)) = primary {
        let l1 = (0.845 + (p_l - 0.55) * 0.12).clamp(0.80, 0.885);
        let c1 = (p_c * 1.18).clamp(0.062, 0.112);
        let hex = theme::oklch_to_hex(l1, c1, h1);
        let hex2 = if let Some((s_l, s_c, h2)) = secondary {
            let l2 = (0.765 + (s_l - 0.55) * 0.08).clamp(0.72, 0.80);
            let c2 = (s_c * 1.35).clamp(0.088, 0.148);
            theme::oklch_to_hex(l2, c2, h2)
        } else {
            theme::oklch_to_hex(0.765, (c1 * 1.45).clamp(0.09, 0.145), h1)
        };
        let ink = theme::oklch_to_hex(0.265, (c1 * 0.68).clamp(0.032, 0.068), h1);
        let light = readable_light_text(h1, (c1 * 1.55).clamp(0.075, 0.16));
        (hex.clone(), hex2, ink, light, hue_name(h1, false))
    } else {
        let hex = theme::oklch_to_hex(0.835, 0.03, primary_hue);
        let hex2 = theme::oklch_to_hex(0.755, 0.045, primary_hue);
        let ink = theme::oklch_to_hex(0.265, 0.03, primary_hue);
        let light = readable_light_text(primary_hue, 0.085);
        (hex.clone(), hex2, ink, light, hue_name(primary_hue, true))
    };

    Some(Palette {
        name: name.to_string(),
        hex: hex.clone(),
        hex2,
        ink,
        light_text,
        dark_text: hex,
    })
}

fn sample_palette(image: &HtmlImageElement) -> Option<Palette> {
    let width = image.natural_width() as f64;
    let height = image.natural_height() as f64;
    if width <= 0.0 || height <= 0.0 {
        return None;
    }
    let document = web_sys::window()?.document()?;
    let canvas: HtmlCanvasElement = document.create_element("canvas").ok()?.dyn_into().ok()?;
    canvas.set_width(SAMPLE_W);
    canvas.set_height(SAMPLE_H);
    let context: CanvasRenderingContext2d = canvas.get_context("2d").ok()??.dyn_into().ok()?;
    // Mirror the banner's `background-size: cover; background-position: center`.
    let target_ratio = SAMPLE_W as f64 / SAMPLE_H as f64;
    let source_ratio = width / height;
    let (sx, sy, sw, sh) = if source_ratio > target_ratio {
        let sw = height * target_ratio;
        ((width - sw) / 2.0, 0.0, sw, height)
    } else {
        let sh = width / target_ratio;
        (0.0, (height - sh) / 2.0, width, sh)
    };
    context
        .draw_image_with_html_image_element_and_sw_and_sh_and_dx_and_dy_and_dw_and_dh(
            image,
            sx,
            sy,
            sw,
            sh,
            0.0,
            0.0,
            SAMPLE_W as f64,
            SAMPLE_H as f64,
        )
        .ok()?;
    let pixels = context
        .get_image_data(0.0, 0.0, SAMPLE_W as f64, SAMPLE_H as f64)
        .ok()?;
    let data = pixels.data();
    derive_palette(&data)
}

fn encode_banner_photo(image: &HtmlImageElement) -> Option<String> {
    let width = image.natural_width();
    let height = image.natural_height();
    if width == 0 || height == 0 {
        return None;
    }
    let document = web_sys::window()?.document()?;
    let canvas: HtmlCanvasElement = document.create_element("canvas").ok()?.dyn_into().ok()?;
    let context: CanvasRenderingContext2d = canvas.get_context("2d").ok()??.dyn_into().ok()?;
    let longest = width.max(height) as f64;
    // Quality / size steps, tried in order until the data URL fits the budget.
    let attempts = [
        (STORED_MAX_DIM, 0.84),
        (1280, 0.74),
        (1080, 0.66),
        (900, 0.58),
        (720, 0.5),
        (560, 0.45),
    ];
    let mut smallest: Option<String> = None;
    for (max_dim, quality) in attempts {
        let scale = (max_dim as f64 / longest).min(1.0);
        let target_w = ((width as f64 * scale).round() as u32).max(1);
        let target_h = ((height as f64 * scale).round() as u32).max(1);
        canvas.set_width(target_w);
        canvas.set_height(target_h);
        // JPEG has no alpha channel: lay the photo over the app's dark card
        // tone so transparent PNGs do not turn into black boxes.
        context.set_fill_style_str("#12101c");
        context.fill_rect(0.0, 0.0, target_w as f64, target_h as f64);
        context
            .draw_image_with_html_image_element_and_dw_and_dh(
                image,
                0.0,
                0.0,
                target_w as f64,
                target_h as f64,
            )
            .ok()?;
        let options = js_sys::Object::new();
        let _ = js_sys::Reflect::set(
            &options,
            &wasm_bindgen::JsValue::from_str("quality"),
            &wasm_bindgen::JsValue::from_f64(quality),
        );
        let options: wasm_bindgen::JsValue = options.into();
        let webp = canvas
            .to_data_url_with_type_and_encoder_options("image/webp", &options)
            .ok()
            .filter(|value| value.starts_with("data:image/webp"));
        let data = match webp {
            Some(value) => value,
            None => canvas
                .to_data_url_with_type_and_encoder_options("image/jpeg", &options)
                .ok()?,
        };
        if data.len() <= MAX_DATA_URL_CHARS {
            return Some(data);
        }
        if smallest.as_ref().is_none_or(|prev| data.len() < prev.len()) {
            smallest = Some(data);
        }
    }
    smallest
}

/// Decodes `url` and re-encodes it as a compact WebP/JPEG data URL that fits
/// in the banner photo storage budget. Falls back to the original URL when
/// the image cannot be decoded.
pub fn compress_banner_photo<F>(url: &str, done: F)
where
    F: Fn(String) + 'static,
{
    let original = url.to_string();
    let Ok(image) = HtmlImageElement::new() else {
        done(original);
        return;
    };
    let done = Rc::new(done);
    let on_load = {
        let image = image.clone();
        let done = Rc::clone(&done);
        let original = original.clone();
        Closure::wrap(Box::new(move || {
            let encoded = encode_banner_photo(&image).unwrap_or_else(|| original.clone());
            done.as_ref()(encoded);
        }) as Box<dyn FnMut()>)
    };
    let on_error = {
        let done = Rc::clone(&done);
        let original = original.clone();
        Closure::wrap(Box::new(move || {
            done.as_ref()(original.clone());
        }) as Box<dyn FnMut()>)
    };
    image.set_onload(Some(on_load.as_ref().unchecked_ref()));
    image.set_onerror(Some(on_error.as_ref().unchecked_ref()));
    on_load.forget();
    on_error.forget();
    image.set_src(url);
}

/// Loads an image URL (data URL or http) and reports its derived palette.
/// Calls `done(None)` when the image cannot be decoded or sampled.
pub fn palette_from_image_url<F>(url: &str, done: F)
where
    F: Fn(Option<Palette>) + 'static,
{
    let Ok(image) = HtmlImageElement::new() else {
        done(None);
        return;
    };
    let done = Rc::new(done);
    let on_load = {
        let image = image.clone();
        let done = Rc::clone(&done);
        Closure::wrap(Box::new(move || {
            let palette = sample_palette(&image);
            done.as_ref()(palette);
        }) as Box<dyn FnMut()>)
    };
    let on_error = {
        let done = Rc::clone(&done);
        Closure::wrap(Box::new(move || {
            done.as_ref()(None);
        }) as Box<dyn FnMut()>)
    };
    image.set_onload(Some(on_load.as_ref().unchecked_ref()));
    image.set_onerror(Some(on_error.as_ref().unchecked_ref()));
    on_load.forget();
    on_error.forget();
    image.set_src(url);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(r: u8, g: u8, b: u8, count: usize) -> Vec<u8> {
        let mut pixels = Vec::with_capacity(count * 4);
        for _ in 0..count {
            pixels.extend_from_slice(&[r, g, b, 255]);
        }
        pixels
    }

    #[test]
    fn empty_or_transparent_input_returns_none() {
        assert!(derive_palette(&[]).is_none());
        let transparent = vec![200u8, 80, 40, 0].repeat(24);
        assert!(derive_palette(&transparent).is_none());
    }

    #[test]
    fn two_tone_photo_picks_distinct_accents() {
        let mut pixels = solid(18, 110, 220, 700);
        pixels.extend(solid(242, 120, 38, 300));
        let palette = derive_palette(&pixels).expect("palette");
        for color in [
            &palette.hex,
            &palette.hex2,
            &palette.ink,
            &palette.light_text,
            &palette.dark_text,
        ] {
            assert!(crate::data::is_hex_color(color), "bad colour {color}");
        }
        assert_ne!(palette.hex, palette.hex2);
        assert_eq!(palette.dark_text, palette.hex);
        assert!(theme::contrast_ratio(&palette.light_text, "#f5f3f9") >= 4.5);
        assert_ne!(palette.name, "Slate");
    }

    #[test]
    fn grayscale_photo_stays_neutral() {
        let mut pixels = Vec::new();
        for step in 0..48u8 {
            let value = 30 + step * 4;
            pixels.extend_from_slice(&[value, value, value, 255]);
        }
        let palette = derive_palette(&pixels).expect("palette");
        assert_eq!(palette.name, "Slate");
        let primary = theme::hex_to_oklch(&palette.hex);
        assert!(primary.c < 0.05, "neutral accent should stay grey, got {primary:?}");
    }

    #[test]
    fn stored_photo_urls_must_be_base64_images() {
        assert!(is_image_data_url("data:image/webp;base64,UklGRg=="));
        assert!(is_image_data_url("data:image/jpeg;base64,/9j/4AAQ"));
        assert!(is_image_data_url("data:image/png;base64,iVBORw0KGgo="));
        assert!(!is_image_data_url(""));
        assert!(!is_image_data_url("https://example.com/a.jpg"));
        assert!(!is_image_data_url("data:image/svg+xml,<svg/>"));
        assert!(!is_image_data_url("data:image/png;base64,"));
        assert!(!is_image_data_url("data:image/png;base64,abc\");background:red"));
        assert!(!is_image_data_url("data:text/html;base64,PGgxPg=="));
        let huge = format!("data:image/jpeg;base64,{}", "A".repeat(MAX_DATA_URL_CHARS + 1));
        assert!(!is_image_data_url(&huge));
    }

    #[test]
    fn palette_round_trips_through_preference_string() {
        let mut pixels = solid(30, 160, 120, 600);
        pixels.extend(solid(230, 190, 60, 200));
        let palette = derive_palette(&pixels).expect("palette");
        let encoded = palette.encode();
        assert_eq!(Palette::decode(&encoded), Some(palette));
        assert!(Palette::decode("").is_none());
        assert!(Palette::decode("bad|#fff|#000000|#000000|#000000|#000000").is_none());
        assert!(Palette::decode(&format!("{encoded}|extra")).is_none());
    }
}
