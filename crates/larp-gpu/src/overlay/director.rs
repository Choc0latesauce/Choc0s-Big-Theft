//! GTA VI-styled "Vice Director" overlay renderer.
//!
//! Renders a crisp, native-resolution RGBA Director Mode interaction menu
//! docked to the top-left of the screen (after FSR upscaling), featuring:
//! - Vibrant Miami sunset/neon gradient header banner (coral-pink -> violet -> warm orange)
//! - Solid black breadcrumb sub-header bar with right-aligned `index / count` counter
//! - Semi-transparent dark rows (`rgba(12, 12, 18, 0.84)`) with right-aligned values/toggles
//! - High-contrast bright white active selection bar with dark text and neon-pink/cyan left accent
//! - Thin neon gradient separator and footer description + live status box

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::font;

/// Total visible lifecycle of a BuckMe transfer toast notification.
pub const TOAST_DURATION: Duration = Duration::from_millis(4500);
const TOAST_FADE_IN: Duration = Duration::from_millis(250);
const TOAST_FADE_OUT: Duration = Duration::from_millis(700);

/// State of an active GTA VI BuckMe Bank transfer toast notification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuckMeToast {
    pub sender: String,
    pub amount: i64,
    pub started_at: Instant,
    pub duration: Duration,
}

impl BuckMeToast {
    pub fn new(sender: impl Into<String>, amount: i64, now: Instant) -> Self {
        Self {
            sender: sender.into(),
            amount,
            started_at: now,
            duration: TOAST_DURATION,
        }
    }

    /// Returns `true` once the toast has outlived its lifecycle.
    pub fn is_expired(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.started_at) >= self.duration
    }

    /// Smooth fade-in / hold / fade-out opacity in `[0.0, 1.0]`, or `0.0` once expired.
    pub fn opacity(&self, now: Instant) -> f32 {
        let elapsed = now.saturating_duration_since(self.started_at);
        if elapsed >= self.duration {
            return 0.0;
        }
        let fade_in_s = TOAST_FADE_IN.as_secs_f32();
        let fade_out_s = TOAST_FADE_OUT.as_secs_f32();
        let total_s = self.duration.as_secs_f32();
        let e = elapsed.as_secs_f32();

        let raw = if e < fade_in_s && fade_in_s > 0.0 {
            (e / fade_in_s).clamp(0.0, 1.0)
        } else if e > total_s - fade_out_s && fade_out_s > 0.0 {
            ((total_s - e) / fade_out_s).clamp(0.0, 1.0)
        } else {
            1.0
        };
        raw * raw * (3.0 - 2.0 * raw)
    }
}

struct ToastSlot {
    generation: u64,
    active: Option<BuckMeToast>,
}

static TOAST_ACTIVE: AtomicBool = AtomicBool::new(false);
static TOAST: Mutex<ToastSlot> = Mutex::new(ToastSlot {
    generation: 0,
    active: None,
});

/// Formats a signed currency delta with commas (e.g. `100_000` -> `"+$100,000"`).
pub fn format_currency_delta(amount: i64) -> String {
    let sign = if amount < 0 { '-' } else { '+' };
    let digits = amount.unsigned_abs().to_string();
    let len = digits.len();
    let mut formatted = String::with_capacity(len + len / 3 + 2);
    formatted.push(sign);
    formatted.push('$');
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (len - i) % 3 == 0 {
            formatted.push(',');
        }
        formatted.push(ch);
    }
    formatted
}

/// Shows a sleek GTA VI BuckMe transfer toast notification in the top-right
/// corner (e.g. `show_buckme_toast("choc0", 100_000)`). Renders independently
/// of whether Director Mode is open or closed, and auto-expires after ~4.5s.
pub fn show_buckme_toast(sender: &str, amount: i64) {
    let mut guard = TOAST.lock().unwrap_or_else(|e| e.into_inner());
    guard.generation = guard.generation.wrapping_add(1).max(1);
    guard.active = Some(BuckMeToast::new(sender, amount, Instant::now()));
    TOAST_ACTIVE.store(true, Ordering::Release);
    drop(guard);
    super::show_toast();
}

/// Fast atomic check: `true` while a BuckMe toast is active.
pub fn toast_active() -> bool {
    TOAST_ACTIVE.load(Ordering::Acquire)
}

/// Samples the active BuckMe toast at `now`. Returns `Some((version, toast, opacity))`
/// while active, or `None` (clearing the active flag) once expired.
pub(crate) fn sample_toast(now: Instant) -> Option<(u64, BuckMeToast, f32)> {
    if !TOAST_ACTIVE.load(Ordering::Acquire) {
        return None;
    }
    let mut guard = TOAST.lock().unwrap_or_else(|e| e.into_inner());
    let toast = guard.active.as_ref()?;
    if toast.is_expired(now) {
        guard.active = None;
        TOAST_ACTIVE.store(false, Ordering::Release);
        return None;
    }
    let opacity = toast.opacity(now);
    let step = (opacity * 32.0).round().clamp(0.0, 32.0) as u64;
    let version = (guard.generation << 8) | step;
    Some((version, toast.clone(), step as f32 / 32.0))
}

/// Formats a positive currency amount as `$100,000` (matching GTA VI's BuckMe notification).
pub fn format_currency_plain(amount: i64) -> String {
    let abs = amount.unsigned_abs();
    let digits = abs.to_string();
    let mut grouped = String::with_capacity(digits.len() + digits.len() / 3);
    for (idx, ch) in digits.chars().enumerate() {
        if idx > 0 && (digits.len() - idx) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(ch);
    }
    if amount < 0 {
        format!("-${grouped}")
    } else {
        format!("${grouped}")
    }
}

/// Blends an RGBA color `src` over `dst` in-place.
#[inline]
fn blend_over(buf: &mut [[u8; 4]], width: u32, height: u32, x: u32, y: u32, src: [u8; 4]) {
    if x >= width || y >= height || src[3] == 0 {
        return;
    }
    let idx = (y * width + x) as usize;
    let dst = buf[idx];
    let sa = src[3] as f32 / 255.0;
    let da = dst[3] as f32 / 255.0;
    let out_a = sa + da * (1.0 - sa);
    if out_a <= 0.0 {
        buf[idx] = [0, 0, 0, 0];
        return;
    }
    let mix = |s: u8, d: u8| -> u8 {
        (((s as f32 * sa) + (d as f32 * da * (1.0 - sa))) / out_a)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    buf[idx] = [
        mix(src[0], dst[0]),
        mix(src[1], dst[1]),
        mix(src[2], dst[2]),
        (out_a * 255.0).round().clamp(0.0, 255.0) as u8,
    ];
}

/// Paints a GTA VI in-game BuckMe payment notification pill (rounded dark
/// charcoal card, circular sender avatar with overlapping purple `b` badge,
/// bold sender name, and `$X,XXX` amount — no "Pending" suffix), modulated by
/// `opacity` in `[0.0, 1.0]`.
pub fn paint_toast(
    toast: &BuckMeToast,
    out_w: u32,
    out_h: u32,
    opacity: f32,
) -> Option<(u32, u32, Vec<[u8; 4]>)> {
    if out_w < 640 || out_h < 480 {
        return None;
    }
    let opacity = opacity.clamp(0.0, 1.0);
    if opacity <= 0.0 {
        return None;
    }

    let scale = if out_h >= 2000 {
        1.5f32
    } else if out_h >= 1350 {
        1.15f32
    } else {
        1.0f32
    };
    let px = |v: u32| -> u32 { ((v as f32) * scale).round().max(1.0) as u32 };

    let sender_line = toast.sender.as_str();
    let amount_line = format_currency_plain(toast.amount);

    let sender_scale = if scale >= 1.4 { 1.48f32 } else if scale >= 1.1 { 1.16f32 } else { 1.00f32 };
    let amount_scale = if scale >= 1.4 { 1.32f32 } else if scale >= 1.1 { 1.04f32 } else { 0.90f32 };
    let avatar_char_scale = if scale >= 1.4 { 1.50f32 } else if scale >= 1.1 { 1.18f32 } else { 1.02f32 };
    let badge_b_scale = if scale >= 1.4 { 0.96f32 } else if scale >= 1.1 { 0.78f32 } else { 0.68f32 };

    let pad_l = px(10);
    let pad_r = px(20);
    let avatar_d = px(44);
    let gap_x = px(14);
    let radius = px(12) as f32;

    let max_text_w = (text_width(sender_line, sender_scale) + 1)
        .max(text_width(&amount_line, amount_scale));

    let min_w = px(228);
    let content_w = pad_l + avatar_d + gap_x + max_text_w + pad_r;
    let width = content_w.max(min_w).min(out_w.saturating_sub(32));
    let height = px(62).min(out_h.saturating_sub(32));

    let mut buf = vec![[0u8; 4]; (width * height) as usize];

    // 1. Rounded warm charcoal-dark translucent pill (matches GTA VI BuckMe HUD)
    let w_f = width as f32;
    let h_f = height as f32;
    for y in 0..height {
        for x in 0..width {
            let fx = x as f32 + 0.5;
            let fy = y as f32 + 0.5;
            let dx = (radius - fx).max(0.0).max(fx - (w_f - radius));
            let dy = (radius - fy).max(0.0).max(fy - (h_f - radius));
            let dist = (dx * dx + dy * dy).sqrt() - radius;
            if dist < 0.75 {
                let cov = (0.75 - dist).clamp(0.0, 1.0);
                let a = (224.0 * cov).round() as u8;
                buf[(y * width + x) as usize] = [36, 33, 32, a];
            }
        }
    }

    // 2. Circular contact avatar on the left
    let av_r = avatar_d as f32 * 0.5;
    let av_cx = pad_l as f32 + av_r;
    let av_cy = h_f * 0.5;
    let av_x0 = (av_cx - av_r - 1.0).max(0.0) as u32;
    let av_x1 = ((av_cx + av_r + 1.0).ceil() as u32).min(width);
    let av_y0 = (av_cy - av_r - 1.0).max(0.0) as u32;
    let av_y1 = ((av_cy + av_r + 1.0).ceil() as u32).min(height);
    for y in av_y0..av_y1 {
        for x in av_x0..av_x1 {
            let dx = (x as f32 + 0.5) - av_cx;
            let dy = (y as f32 + 0.5) - av_cy;
            let dist = (dx * dx + dy * dy).sqrt();
            if dist < av_r + 0.75 {
                let cov = (av_r + 0.75 - dist).clamp(0.0, 1.0);
                // Warm Leonida portrait gradient inside circular avatar
                let u = ((dx / av_r) * 0.5 + 0.5).clamp(0.0, 1.0);
                let v = ((dy / av_r) * 0.5 + 0.5).clamp(0.0, 1.0);
                let t = (u * 0.45 + v * 0.55).clamp(0.0, 1.0);
                let r = lerp_u8(216, 86, t);
                let g = lerp_u8(64, 34, t);
                let b = lerp_u8(98, 128, t);
                let a = (255.0 * cov).round() as u8;
                blend_over(&mut buf, width, height, x, y, [r, g, b, a]);
            }
        }
    }
    // Stylized monogram inside avatar ("c0" or first char)
    let mono = if sender_line.eq_ignore_ascii_case("choc0") {
        "c0"
    } else {
        &sender_line[..sender_line.len().min(1)]
    };
    let mw = text_width(mono, avatar_char_scale);
    let mh = glyph_h(avatar_char_scale);
    let mx = (av_cx - mw as f32 * 0.5).round().max(0.0) as u32;
    let my = (av_cy - mh as f32 * 0.5).round().max(0.0) as u32;
    draw_text(&mut buf, width, height, mx + 1, my + 1, mono, avatar_char_scale, [20, 8, 28, 190]);
    draw_text(&mut buf, width, height, mx, my, mono, avatar_char_scale, [255, 250, 252, 255]);

    // 3. Overlapping vibrant BuckMe purple circular badge with bold white 'b'
    let b_r = px(10) as f32;
    let b_cx = av_cx + av_r * 0.66;
    let b_cy = av_cy + av_r * 0.62;
    let bx0 = (b_cx - b_r - 1.0).max(0.0) as u32;
    let bx1 = ((b_cx + b_r + 1.0).ceil() as u32).min(width);
    let by0 = (b_cy - b_r - 1.0).max(0.0) as u32;
    let by1 = ((b_cy + b_r + 1.0).ceil() as u32).min(height);
    for y in by0..by1 {
        for x in bx0..bx1 {
            let dx = (x as f32 + 0.5) - b_cx;
            let dy = (y as f32 + 0.5) - b_cy;
            let dist = (dx * dx + dy * dy).sqrt();
            if dist < b_r + 0.75 {
                let cov = (b_r + 0.75 - dist).clamp(0.0, 1.0);
                let a = (255.0 * cov).round() as u8;
                // Vibrant BuckMe purple (#8E2AF6)
                blend_over(&mut buf, width, height, x, y, [142, 42, 246, a]);
            }
        }
    }
    let bw = text_width("b", badge_b_scale);
    let bh = glyph_h(badge_b_scale);
    let b_tx = (b_cx - bw as f32 * 0.5).round().max(0.0) as u32;
    let b_ty = (b_cy - bh as f32 * 0.5).round().max(0.0) as u32;
    // Double-stamp 1px horizontally for crisp bold lowercase 'b'
    draw_text(&mut buf, width, height, b_tx, b_ty, "b", badge_b_scale, [255, 255, 255, 255]);
    draw_text(&mut buf, width, height, b_tx + 1, b_ty, "b", badge_b_scale, [255, 255, 255, 255]);

    // 4. Right-hand 2-line stack: bold white sender name + soft off-white "$X,XXX"
    let text_x = pad_l + avatar_d + gap_x;
    let sh = glyph_h(sender_scale);
    let ah = glyph_h(amount_scale);
    let line_gap = px(6);
    let stack_h = sh + line_gap + ah;
    let y_sender = height.saturating_sub(stack_h) / 2;
    let y_amount = y_sender + sh + line_gap;

    // Bold sender ("choc0")
    draw_text(&mut buf, width, height, text_x + 1, y_sender + 1, sender_line, sender_scale, [12, 10, 12, 160]);
    draw_text(&mut buf, width, height, text_x, y_sender, sender_line, sender_scale, [255, 255, 255, 255]);
    draw_text(&mut buf, width, height, text_x + 1, y_sender, sender_line, sender_scale, [255, 255, 255, 255]);

    // Clean amount ("$100,000" — no "Pending")
    draw_text(&mut buf, width, height, text_x + 1, y_amount + 1, &amount_line, amount_scale, [12, 10, 12, 150]);
    draw_text(&mut buf, width, height, text_x, y_amount, &amount_line, amount_scale, [216, 214, 218, 245]);

    // Apply lifecycle fade opacity across all pixels.
    if opacity < 1.0 {
        for px_rgba in &mut buf {
            px_rgba[3] = ((px_rgba[3] as f32) * opacity).round().clamp(0.0, 255.0) as u8;
        }
    }

    Some((width, height, buf))
}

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

    #[test]
    fn formats_currency_delta_with_commas() {
        assert_eq!(format_currency_delta(0), "+$0");
        assert_eq!(format_currency_delta(500), "+$500");
        assert_eq!(format_currency_delta(1_000), "+$1,000");
        assert_eq!(format_currency_delta(10_000), "+$10,000");
        assert_eq!(format_currency_delta(100_000), "+$100,000");
        assert_eq!(format_currency_delta(1_000_000), "+$1,000,000");
        assert_eq!(format_currency_delta(999_999_999), "+$999,999,999");
        assert_eq!(format_currency_delta(-12_345), "-$12,345");
    }

    #[test]
    fn buckme_toast_lifecycle_fades_and_expires() {
        let start = Instant::now();
        let toast = BuckMeToast::new("choc0", 100_000, start);

        assert!(!toast.is_expired(start));
        assert!(toast.opacity(start) <= 0.01);

        let mid_fade_in = start + Duration::from_millis(125);
        let a_in = toast.opacity(mid_fade_in);
        assert!(a_in > 0.2 && a_in < 0.8, "expected mid fade-in opacity, got {a_in}");

        let hold = start + Duration::from_millis(2000);
        assert!(!toast.is_expired(hold));
        assert!((toast.opacity(hold) - 1.0).abs() < f32::EPSILON);

        let mid_fade_out = start + Duration::from_millis(4150);
        let a_out = toast.opacity(mid_fade_out);
        assert!(a_out > 0.2 && a_out < 0.8, "expected mid fade-out opacity, got {a_out}");

        let expired = start + TOAST_DURATION;
        assert!(toast.is_expired(expired));
        assert_eq!(toast.opacity(expired), 0.0);

        // Paint check at 1080p and 1440p + opacity scaling.
        let (w1080, h1080, px1080) = paint_toast(&toast, 1920, 1080, 1.0).expect("1080p toast");
        let (w1440, h1440, px1440) = paint_toast(&toast, 2560, 1440, 0.5).expect("1440p toast");
        assert_eq!(px1080.len(), (w1080 * h1080) as usize);
        assert_eq!(px1440.len(), (w1440 * h1440) as usize);
        assert!(w1440 > w1080);
        assert!(h1440 > h1080);
        assert!(px1440.iter().all(|p| p[3] <= 128));
        assert!(paint_toast(&toast, 1920, 1080, 0.0).is_none());
    }

    #[test]
    fn show_buckme_toast_sets_and_expires_global_slot() {
        show_buckme_toast("choc0", 100_000);
        assert!(toast_active());
        assert!(crate::overlay::shown());

        let now = Instant::now();
        let (ver1, toast, op1) = sample_toast(now + Duration::from_millis(1000)).expect("active");
        assert_eq!(toast.sender, "choc0");
        assert_eq!(toast.amount, 100_000);
        assert!((op1 - 1.0).abs() < f32::EPSILON);

        // Same hold phase produces the same version (zero repaint/reupload).
        let (ver2, _, _) = sample_toast(now + Duration::from_millis(2000)).expect("still active");
        assert_eq!(ver1, ver2);

        // Past expiration clears the active flag.
        assert!(sample_toast(now + TOAST_DURATION + Duration::from_secs(1)).is_none());
        assert!(!toast_active());
        crate::overlay::hide_toast_if_inactive();
    }
}
