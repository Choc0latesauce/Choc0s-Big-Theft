//! GTA VI-styled "Vice Director" overlay renderer.
//!
//! Renders a crisp, native-resolution RGBA Director Mode interaction menu
//! docked to the top-left of the screen (after FSR upscaling), featuring:
//! - Vibrant Miami sunset/neon gradient header banner (coral-pink -> violet -> warm orange)
//! - Solid black breadcrumb sub-header bar with right-aligned `index / count` counter
//! - Semi-transparent dark rows (`rgba(12, 12, 18, 0.84)`) with right-aligned values/toggles
//! - High-contrast bright white active selection bar with dark text and neon-pink/cyan left accent
//! - Thin neon gradient separator and footer description + live status box

use super::font;

/// One visible row in the Vice Director menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirectorRow {
    pub label: String,
    pub value: String,
    pub selected: bool,
    pub enabled: bool,
    pub is_submenu: bool,
}

/// Complete immutable snapshot of the Vice Director menu to paint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirectorView {
    pub title: String,
    pub subtitle: String,
    pub breadcrumb: String,
    pub counter: String,
    pub rows: Vec<DirectorRow>,
    pub description: String,
    pub status: String,
}

/// Paints `view` into a native-resolution RGBA buffer scaled cleanly for
/// 1080p (`1.0x`), 1440p (`1.25x`), and 4K (`1.75x`).
pub fn paint(view: &DirectorView, out_w: u32, out_h: u32) -> Option<(u32, u32, Vec<[u8; 4]>)> {
    if out_w < 640 || out_h < 480 {
        return None;
    }

    // Scale cleanly for 1080p / 1440p / 4K while keeping crisp integer-friendly geometry.
    let scale = if out_h >= 2000 {
        1.5f32
    } else if out_h >= 1350 {
        1.15f32
    } else {
        1.0f32
    };
    let px = |v: u32| -> u32 { ((v as f32) * scale).round().max(1.0) as u32 };

    let width = px(380).min(out_w.saturating_sub(32));
    let header_h = px(82);
    let sub_h = px(30);
    let row_h = px(34);
    let sep_gap = px(6);
    let accent_h = px(3);
    let footer_h = if view.status.is_empty() { px(52) } else { px(72) };

    let list_h = row_h.saturating_mul(view.rows.len() as u32);
    let height = (header_h + sub_h + list_h + sep_gap + accent_h + footer_h)
        .min(out_h.saturating_sub(32));

    let mut buf = vec![[0u8; 4]; (width * height) as usize];

    // 1. Header Banner: GTA VI Miami sunset/neon gradient (coral-pink -> violet -> warm sunset orange)
    for y in 0..header_h.min(height) {
        let ty = y as f32 / header_h.max(1) as f32;
        for x in 0..width {
            let tx = x as f32 / width.max(1) as f32;
            let t = (tx * 0.72 + ty * 0.28).clamp(0.0, 1.0);
            let (r, g, b) = if t < 0.52 {
                let u = t / 0.52;
                (
                    lerp_u8(255, 152, u), // coral-pink (#FF4D79) -> neon violet (#9834E6)
                    lerp_u8(77, 52, u),
                    lerp_u8(121, 230, u),
                )
            } else {
                let u = (t - 0.52) / 0.48;
                (
                    lerp_u8(152, 255, u), // neon violet -> warm sunset orange (#FF7E36)
                    lerp_u8(52, 126, u),
                    lerp_u8(230, 54, u),
                )
            };
            // Subtle bottom vignette for crisp title contrast
            let vig = 1.0 - ty * 0.20;
            put_px(
                &mut buf,
                width,
                x,
                y,
                [(r as f32 * vig) as u8, (g as f32 * vig) as u8, (b as f32 * vig) as u8, 248],
            );
        }
    }
    // Thin cyan-to-magenta neon trim at top of banner
    for y in 0..px(3).min(height) {
        for x in 0..width {
            let tx = x as f32 / width.max(1) as f32;
            put_px(
                &mut buf,
                width,
                x,
                y,
                [lerp_u8(0, 255, tx), lerp_u8(240, 72, tx), lerp_u8(255, 168, tx), 255],
            );
        }
    }

    // Stylized bold header title ("VICE DIRECTOR") + subtitle
    let title_scale = if scale >= 1.4 { 2.1f32 } else if scale >= 1.1 { 1.75f32 } else { 1.5f32 };
    let title_w = text_width(&view.title, title_scale);
    let title_x = width.saturating_sub(title_w) / 2;
    let title_y = px(18);
    // Drop shadow + bright white text
    draw_text(&mut buf, width, height, title_x + 2, title_y + 2, &view.title, title_scale, [20, 8, 28, 210]);
    draw_text(&mut buf, width, height, title_x, title_y, &view.title, title_scale, [255, 255, 255, 255]);

    let sub_scale = if scale >= 1.4 { 1.05f32 } else { 0.85f32 };
    let sub_w = text_width(&view.subtitle, sub_scale);
    let sub_x = width.saturating_sub(sub_w) / 2;
    let sub_y = px(56);
    draw_text(&mut buf, width, height, sub_x + 1, sub_y + 1, &view.subtitle, sub_scale, [20, 8, 28, 180]);
    draw_text(&mut buf, width, height, sub_x, sub_y, &view.subtitle, sub_scale, [255, 236, 245, 240]);

    // 2. Solid Black Breadcrumb Sub-Header Bar
    let sub_top = header_h;
    fill_rect(&mut buf, width, height, 0, sub_top, width, sub_h, [8, 8, 12, 242]);
    let text_scale = if scale >= 1.4 { 1.25f32 } else if scale >= 1.1 { 1.0f32 } else { 0.88f32 };
    let pad_x = px(14);
    let sub_ty = sub_top + sub_h.saturating_sub(glyph_h(text_scale)) / 2;
    draw_text(
        &mut buf,
        width,
        height,
        pad_x,
        sub_ty,
        &view.breadcrumb,
        text_scale,
        [255, 118, 168, 255], // Leonida coral-pink breadcrumb
    );
    let cnt_w = text_width(&view.counter, text_scale);
    draw_text(
        &mut buf,
        width,
        height,
        width.saturating_sub(pad_x + cnt_w),
        sub_ty,
        &view.counter,
        text_scale,
        [210, 214, 224, 245],
    );

    // 3. Menu List Rows
    let mut y = sub_top + sub_h;
    let edge_w = px(4);
    for (idx, row) in view.rows.iter().enumerate() {
        if y + row_h > height {
            break;
        }
        if row.selected {
            // High-contrast bright white/off-white highlight bar (Director Mode)
            fill_rect(&mut buf, width, height, 0, y, width, row_h, [244, 246, 250, 246]);
            // Thin neon-pink -> cyan vertical edge bar on the left
            for ey in 0..row_h {
                let u = ey as f32 / row_h.max(1) as f32;
                let c = [lerp_u8(255, 0, u), lerp_u8(62, 232, u), lerp_u8(144, 255, u), 255];
                for ex in 0..edge_w {
                    put_px(&mut buf, width, ex, y + ey, c);
                }
            }
        } else {
            // Semi-transparent dark-tinted row with subtle zebra contrast
            let bg = if idx % 2 == 0 { [12, 12, 18, 214] } else { [16, 16, 24, 218] };
            fill_rect(&mut buf, width, height, 0, y, width, row_h, bg);
        }

        // Subtle 1px divider at bottom of row
        fill_rect(&mut buf, width, height, 0, y + row_h - 1, width, 1, [34, 36, 48, 150]);

        let ty = y + row_h.saturating_sub(glyph_h(text_scale)) / 2;
        let label_col = if row.selected { [14, 14, 20, 255] } else { [238, 240, 246, 255] };
        draw_text(&mut buf, width, height, pad_x, ty, &row.label, text_scale, label_col);

        if !row.value.is_empty() {
            let val_w = text_width(&row.value, text_scale);
            let val_x = width.saturating_sub(pad_x + val_w);
            let val_col = if row.selected {
                if row.enabled {
                    [196, 24, 92, 255] // bold magenta-crimson on white bar
                } else {
                    [28, 30, 42, 255]
                }
            } else if row.enabled {
                [72, 242, 198, 255] // neon mint/cyan when active
            } else if row.is_submenu {
                [255, 132, 178, 240]
            } else {
                [172, 178, 194, 245]
            };
            draw_text(&mut buf, width, height, val_x, ty, &row.value, text_scale, val_col);
        }

        y += row_h;
    }

    // 4. Thin transparent gap + Neon Accent Line + Footer Description Box
    let accent_y = y + sep_gap;
    if accent_y + accent_h < height {
        for ay in 0..accent_h {
            for x in 0..width {
                let tx = x as f32 / width.max(1) as f32;
                put_px(
                    &mut buf,
                    width,
                    x,
                    accent_y + ay,
                    [lerp_u8(255, 0, tx), lerp_u8(68, 232, tx), lerp_u8(148, 255, tx), 248],
                );
            }
        }
        let footer_y = accent_y + accent_h;
        let fh = height.saturating_sub(footer_y);
        fill_rect(&mut buf, width, height, 0, footer_y, width, fh, [10, 10, 16, 224]);

        let desc_scale = if scale >= 1.4 { 1.05f32 } else { 0.84f32 };
        let max_chars = ((width.saturating_sub(pad_x * 2)) as f32 / (11.0 * desc_scale)).max(20.0) as usize;
        let (line1, line2) = wrap_two_lines(&view.description, max_chars);
        let d_y1 = footer_y + px(8);
        draw_text(&mut buf, width, height, pad_x, d_y1, &line1, desc_scale, [224, 228, 238, 250]);
        if !line2.is_empty() {
            draw_text(&mut buf, width, height, pad_x, d_y1 + px(18), &line2, desc_scale, [224, 228, 238, 250]);
        }
        if !view.status.is_empty() {
            let st_y = footer_y + fh.saturating_sub(px(22));
            draw_text(&mut buf, width, height, pad_x, st_y, &view.status, desc_scale, [82, 238, 206, 255]);
        }
    }

    Some((width, height, buf))
}

fn lerp_u8(a: u8, b: u8, t: f32) -> u8 {
    (a as f32 + (b as f32 - a as f32) * t).clamp(0.0, 255.0) as u8
}

fn put_px(buf: &mut [[u8; 4]], width: u32, x: u32, y: u32, color: [u8; 4]) {
    let idx = (y * width + x) as usize;
    if idx < buf.len() {
        buf[idx] = color;
    }
}

fn blend_px(buf: &mut [[u8; 4]], width: u32, x: u32, y: u32, fg: [u8; 4]) {
    let idx = (y * width + x) as usize;
    if idx >= buf.len() {
        return;
    }
    let a = fg[3] as u32;
    if a == 255 {
        buf[idx] = fg;
        return;
    }
    let bg = buf[idx];
    let inv = 255 - a;
    buf[idx] = [
        ((fg[0] as u32 * a + bg[0] as u32 * inv) / 255) as u8,
        ((fg[1] as u32 * a + bg[1] as u32 * inv) / 255) as u8,
        ((fg[2] as u32 * a + bg[2] as u32 * inv) / 255) as u8,
        bg[3].max(fg[3]),
    ];
}

fn fill_rect(buf: &mut [[u8; 4]], bw: u32, bh: u32, x: u32, y: u32, w: u32, h: u32, color: [u8; 4]) {
    let x1 = x.saturating_add(w).min(bw);
    let y1 = y.saturating_add(h).min(bh);
    for py in y..y1 {
        let row = (py * bw) as usize;
        for px in x..x1 {
            buf[row + px as usize] = color;
        }
    }
}

fn glyph_h(scale: f32) -> u32 {
    (18.0 * scale).round().max(1.0) as u32
}

fn text_width(text: &str, scale: f32) -> u32 {
    let step = (11.0 * scale).round().max(1.0) as u32;
    (text.chars().count() as u32).saturating_mul(step)
}

fn draw_text(
    buf: &mut [[u8; 4]],
    bw: u32,
    bh: u32,
    x: u32,
    y: u32,
    text: &str,
    scale: f32,
    color: [u8; 4],
) {
    let step = (11.0 * scale).round().max(1.0) as u32;
    let gw = (10.0 * scale).round().max(1.0) as u32;
    let gh = glyph_h(scale);
    let mut cx = x;
    for ch in text.chars() {
        if cx >= bw {
            break;
        }
        let g = font::glyph(ch);
        for dy in 0..gh {
            let py = y + dy;
            if py >= bh {
                break;
            }
            let sy = ((dy as f32 / scale) as usize).min(17);
            for dx in 0..gw {
                let px = cx + dx;
                if px >= bw {
                    break;
                }
                let sx = ((dx as f32 / scale) as usize).min(9);
                if g[sy][sx] {
                    blend_px(buf, bw, px, py, color);
                }
            }
        }
        cx = cx.saturating_add(step);
    }
}

fn wrap_two_lines(text: &str, max_chars: usize) -> (String, String) {
    if text.chars().count() <= max_chars {
        return (text.to_owned(), String::new());
    }
    let mut split = max_chars;
    for (idx, (byte_idx, ch)) in text.char_indices().enumerate() {
        if idx > max_chars {
            break;
        }
        if ch == ' ' {
            split = byte_idx;
        }
    }
    if split == max_chars {
        let cut = text.char_indices().nth(max_chars).map_or(text.len(), |(b, _)| b);
        return (text[..cut].trim().to_owned(), text[cut..].trim().to_owned());
    }
    (text[..split].trim().to_owned(), text[split..].trim().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paints_non_empty_vice_director_menu_at_1080p_and_1440p() {
        let view = DirectorView {
            title: "VICE DIRECTOR".into(),
            subtitle: "LEONIDA MODE".into(),
            breadcrumb: "MAIN MENU".into(),
            counter: "1 / 7".into(),
            rows: vec![
                DirectorRow {
                    label: "Player".into(),
                    value: ">".into(),
                    selected: true,
                    enabled: false,
                    is_submenu: true,
                },
                DirectorRow {
                    label: "God Mode".into(),
                    value: "[ON]".into(),
                    selected: false,
                    enabled: true,
                    is_submenu: false,
                },
            ],
            description: "Adjust player invincibility, health, armor, and movement modifiers.".into(),
            status: "F4 / LB+RB to close".into(),
        };
        let (w1080, h1080, px1080) = paint(&view, 1920, 1080).expect("1080p paint");
        let (w1440, h1440, px1440) = paint(&view, 2560, 1440).expect("1440p paint");
        assert_eq!(px1080.len(), (w1080 * h1080) as usize);
        assert_eq!(px1440.len(), (w1440 * h1440) as usize);
        assert!(w1440 > w1080);
        assert!(h1440 > h1080);
    }
}
