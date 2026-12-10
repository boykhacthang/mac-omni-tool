//! Screen Color Picker (Eyedropper) helpers for sampling RGBA8 pixels into HEX, RGB, and HSL.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SampledColor {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub hex: String,
    pub rgb: String,
    pub hsl: String,
}

/// Format an `(r, g, b)` color into HEX (`#RRGGBB`), `rgb(R, G, B)`, and `hsl(H, S%, L%)`.
pub fn format_sampled_color(r: u8, g: u8, b: u8) -> SampledColor {
    let rf = r as f32 / 255.0;
    let gf = g as f32 / 255.0;
    let bf = b as f32 / 255.0;
    let max = rf.max(gf).max(bf);
    let min = rf.min(gf).min(bf);
    let l = (max + min) * 0.5;
    let d = max - min;

    let (h, s) = if d.abs() < 1e-6 {
        (0.0, 0.0)
    } else {
        let s_val = if l > 0.5 {
            d / (2.0 - max - min)
        } else {
            d / (max + min)
        };
        let mut h_val = if (max - rf).abs() < 1e-6 {
            (gf - bf) / d + if gf < bf { 6.0 } else { 0.0 }
        } else if (max - gf).abs() < 1e-6 {
            (bf - rf) / d + 2.0
        } else {
            (rf - gf) / d + 4.0
        };
        h_val /= 6.0;
        (h_val * 360.0, s_val * 100.0)
    };

    SampledColor {
        r,
        g,
        b,
        hex: format!("#{:02X}{:02X}{:02X}", r, g, b),
        rgb: format!("rgb({}, {}, {})", r, g, b),
        hsl: format!(
            "hsl({}, {}%, {}%)",
            h.round() as u16,
            s.round() as u8,
            (l * 100.0).round() as u8
        ),
    }
}

/// Sample a pixel `(px, py)` from an `RGBA8` buffer of size `pixel_w × pixel_h`.
pub fn sample_rgba_pixel(
    rgba: &[u8],
    pixel_w: usize,
    pixel_h: usize,
    px: usize,
    py: usize,
) -> Option<SampledColor> {
    if pixel_w == 0 || pixel_h == 0 || px >= pixel_w || py >= pixel_h {
        return None;
    }
    let idx = (py * pixel_w + px) * 4;
    if idx + 2 >= rgba.len() {
        return None;
    }
    Some(format_sampled_color(rgba[idx], rgba[idx + 1], rgba[idx + 2]))
}
