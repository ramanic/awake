//! Draws the menu bar icon in code: a coffee cup, outlined when off, filled with steam when on.
//! It is a template image, so macOS tints it for light and dark menu bars.

use tray_icon::Icon;

const SIZE: u32 = 36; // 18pt at 2x
const SAMPLES: u32 = 4;

pub fn make(active: bool) -> Icon {
    let mut rgba = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for py in 0..SIZE {
        for px in 0..SIZE {
            let mut hits = 0;
            for sy in 0..SAMPLES {
                for sx in 0..SAMPLES {
                    let x = px as f32 + (sx as f32 + 0.5) / SAMPLES as f32;
                    let y = py as f32 + (sy as f32 + 0.5) / SAMPLES as f32;
                    hits += u32::from(covered(x, y, active));
                }
            }
            let alpha = (hits * 255 / (SAMPLES * SAMPLES)) as u8;
            rgba.extend_from_slice(&[0, 0, 0, alpha]);
        }
    }
    Icon::from_rgba_with_scale(rgba, SIZE, SIZE, 2.0).expect("icon buffer has the right size")
}

fn covered(x: f32, y: f32, active: bool) -> bool {
    const STROKE: f32 = 2.6;
    let (cx, cy, hw, hh, r) = (15.0, 23.0, 9.0, 8.0, 3.5);

    let in_body = rounded_box(x, y, cx, cy, hw, hh, r);
    let body = if active {
        in_body
    } else {
        in_body && !rounded_box(x, y, cx, cy, hw - STROKE, hh - STROKE, r - STROKE)
    };

    let d = ((x - 24.0).powi(2) + (y - 22.0).powi(2)).sqrt();
    let handle = x > 24.0 && (5.5 - STROKE..=5.5).contains(&d);

    let steam = active
        && (4.0..=12.0).contains(&y)
        && [11.0, 19.0].iter().any(|&sx| {
            let wave = sx + 1.6 * ((y - 4.0) / 8.0 * std::f32::consts::TAU).sin();
            (x - wave).abs() <= 1.1
        });

    body || handle || steam
}

fn rounded_box(x: f32, y: f32, cx: f32, cy: f32, hw: f32, hh: f32, r: f32) -> bool {
    let r = r.max(0.0);
    let qx = (x - cx).abs() - (hw - r);
    let qy = (y - cy).abs() - (hh - r);
    let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    outside + qx.max(qy).min(0.0) <= r
}
