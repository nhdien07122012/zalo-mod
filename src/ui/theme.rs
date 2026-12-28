//! Hệ thống giao diện và bảng màu chủ đề cho Zalux (GPUI).
//!
//! Hỗ trợ đầy đủ 2 bảng màu **Obsidian Dark** và **Light**, chuyển đổi tức thì
//! cùng với đồng bộ `gpui_component::ThemeMode`.

use std::sync::atomic::{AtomicBool, AtomicU16, Ordering};

use gpui::{App, Hsla, Pixels, Window, px};
use gpui_component::{Theme, ThemeMode};

use crate::system::window_state::{
    FONT_SCALE_DEFAULT_PCT, FONT_SCALE_MAX_PCT, FONT_SCALE_MIN_PCT, parse_font_scale_pct,
};

static ACTIVE_FONT_SCALE_PCT: AtomicU16 = AtomicU16::new(FONT_SCALE_DEFAULT_PCT);
static ACTIVE_WALLPAPER: AtomicBool = AtomicBool::new(false);

/// Bật/tắt chế độ bán trong suốt cho các panel khi có ảnh nền ứng dụng.
#[inline]
pub fn set_wallpaper_active(active: bool) {
    ACTIVE_WALLPAPER.store(active, Ordering::Relaxed);
}

/// Kiểm tra ứng dụng đang hiển thị ảnh nền hay không.
#[inline]
pub fn is_wallpaper_active() -> bool {
    ACTIVE_WALLPAPER.load(Ordering::Relaxed)
}

/// Cỡ chữ tin nhắn chuẩn (px) ở mức scale 100%.
pub const BASE_MSG_FONT_PX: f32 = 14.0;

/// Cập nhật hệ số thu phóng toàn ứng dụng từ `shell_settings.font_size`.
#[inline]
pub fn set_ui_scale(font_size: &str) {
    let pct = parse_font_scale_pct(font_size).unwrap_or(FONT_SCALE_DEFAULT_PCT);
    ACTIVE_FONT_SCALE_PCT.store(pct, Ordering::Relaxed);
}

/// Cập nhật trực tiếp giá trị % scale toàn ứng dụng (`75..=250`).
#[inline]
pub fn set_ui_scale_pct(pct: u16) {
    ACTIVE_FONT_SCALE_PCT.store(
        pct.clamp(FONT_SCALE_MIN_PCT, FONT_SCALE_MAX_PCT),
        Ordering::Relaxed,
    );
}

/// Phần trăm thu phóng hiện tại của UI (`75..=250`, mặc định `100`).
#[inline]
pub fn ui_scale_pct() -> u16 {
    ACTIVE_FONT_SCALE_PCT.load(Ordering::Relaxed)
}

/// Hệ số thu phóng hiện tại (`1.0` ở `100%`).
#[inline]
pub fn ui_scale() -> f32 {
    ui_scale_pct() as f32 / 100.0
}

/// Nhân kích thước `f32` theo % scale hiện tại (làm tròn 0.1px).
#[inline]
pub fn scale_f32(base: f32) -> f32 {
    ((base * ui_scale()) * 10.0).round() / 10.0
}

/// Tạo `Pixels` đã nhân theo % scale cho cỡ chữ & chiều cao dòng.
#[inline]
pub fn fpx(base: f32) -> Pixels {
    px(scale_f32(base))
}

/// Tạo `Pixels` đã nhân theo % scale cho kích thước widget, nút, ô nhập liệu và chiều cao hàng.
#[inline]
pub fn spx(base: f32) -> Pixels {
    px((base * ui_scale()).round())
}

/// Chuyển mã màu RGB 24-bit (vd `0x070a10`) thành `gpui::Hsla` (alpha = 1.0).
#[inline]
pub fn hex(v: u32) -> Hsla {
    gpui::rgb(v).into()
}

/// Chuyển mã màu RGB 24-bit kèm độ mờ `a` (`0.0..=1.0`) thành `gpui::Hsla`.
#[inline]
pub fn hexa(v: u32, a: f32) -> Hsla {
    let mut c = gpui::rgb(v);
    c.a = a.clamp(0.0, 1.0);
    c.into()
}

/// Bảng màu toàn cục Zalux (Obsidian Dark & Light).
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub is_dark: bool,
    pub bg: Hsla,
    pub bg2: Hsla,
    pub rail: Hsla,
    pub rail_fg: Hsla,
    pub rail_hover: Hsla,
    pub rail_active: Hsla,
    pub panel2: Hsla,
    pub chat_bg: Hsla,
    pub surface: Hsla,
    pub surface2: Hsla,
    pub surface3: Hsla,
    pub glass: Hsla,
    pub border: Hsla,
    pub line_soft: Hsla,
    pub border_strong: Hsla,
    pub pinned_bg: Hsla,
    pub composer_bg: Hsla,
    pub hover_subtle: Hsla,
    pub text: Hsla,
    pub text2: Hsla,
    pub muted: Hsla,
    pub faint: Hsla,
    pub accent: Hsla,
    pub accent2: Hsla,
    pub accent_fg: Hsla,
    pub accent_soft: Hsla,
    pub accent_ink: Hsla,
    pub badge: Hsla,
    pub green: Hsla,
    pub mine: Hsla,
    pub mine_border: Hsla,
    pub danger: Hsla,
    pub star: Hsla,
    pub amber: Hsla,
    pub overlay: Hsla,
}

/// Alias tương thích cho các module tham chiếu `ThemePalette`.
#[allow(dead_code)]
pub type ThemePalette = Palette;

/// Kiểm tra chuỗi cấu hình theme có đang là chế độ sáng (`"light"`) hay không.
#[inline]
pub fn is_light_theme(theme: &str) -> bool {
    theme.trim().eq_ignore_ascii_case("light")
}

/// Bảng màu Obsidian Dark (mặc định).
pub fn dark_palette() -> Palette {
    Palette {
        is_dark: true,
        bg: hex(0x070a10),
        bg2: hex(0x0b0f17),
        rail: hex(0x07090f),
        rail_fg: hex(0x8a97ad),
        rail_hover: hexa(0xffffff, 0.07),
        rail_active: hexa(0x0b7cff, 0.16),
        panel2: hex(0x121826),
        chat_bg: hex(0x080c13),
        surface: hex(0x111622),
        surface2: hex(0x161d2b),
        surface3: hex(0x1e283b),
        glass: hexa(0x0e131e, 0.96),
        border: hexa(0xffffff, 0.085),
        line_soft: hexa(0xffffff, 0.055),
        border_strong: hexa(0xffffff, 0.16),
        pinned_bg: hexa(0x101724, 0.82),
        composer_bg: hexa(0x121927, 0.86),
        hover_subtle: hexa(0xffffff, 0.065),
        text: hex(0xeef3fb),
        text2: hex(0xbcc7d9),
        muted: hex(0x8a97ad),
        faint: hex(0x6f7c93),
        accent: hex(0x0b7cff),
        accent2: hex(0x3f9bff),
        accent_fg: hex(0x7cb9ff),
        accent_soft: hexa(0x0b7cff, 0.16),
        accent_ink: hex(0xffffff),
        badge: hex(0xff3b3b),
        green: hex(0x22c55e),
        mine: hex(0x173e73),
        mine_border: hexa(0x60a8ff, 0.30),
        danger: hex(0xf05d67),
        star: hex(0xeab954),
        amber: hex(0xf59e0b),
        overlay: hexa(0x03060c, 0.68),
    }
}

/// Bảng màu giao diện Sáng (Light Theme).
pub fn light_palette() -> Palette {
    Palette {
        is_dark: false,
        bg: hex(0xf4f4f2),
        bg2: hex(0xffffff),
        rail: hex(0x0068ff),
        rail_fg: hexa(0xffffff, 0.85),
        rail_hover: hexa(0xffffff, 0.16),
        rail_active: hexa(0xffffff, 0.24),
        panel2: hex(0xf7f7f5),
        chat_bg: hex(0xecebe7),
        surface: hex(0xffffff),
        surface2: hex(0xf4f4f2),
        surface3: hex(0xe8e8e5),
        glass: hexa(0xffffff, 0.96),
        border: hexa(0x0f172a, 0.10),
        line_soft: hexa(0x0f172a, 0.06),
        border_strong: hexa(0x0f172a, 0.18),
        pinned_bg: hex(0xf1f5f9),
        composer_bg: hex(0xffffff),
        hover_subtle: hexa(0x0f172a, 0.06),
        text: hex(0x111827),
        text2: hex(0x374151),
        muted: hex(0x6b7280),
        faint: hex(0x8c95a3),
        accent: hex(0x0068ff),
        accent2: hex(0x1877ff),
        accent_fg: hex(0x005ae0),
        accent_soft: hexa(0x0068ff, 0.10),
        accent_ink: hex(0xffffff),
        badge: hex(0xff3b3b),
        green: hex(0x16a34a),
        mine: hex(0xe5f1ff),
        mine_border: hexa(0x0068ff, 0.18),
        danger: hex(0xd92d20),
        star: hex(0xd97706),
        amber: hex(0xd97706),
        overlay: hexa(0x0f172a, 0.42),
    }
}

/// Màu nền đặc gốc phía dưới lớp ảnh nền ứng dụng.
#[inline]
pub fn base_bg(theme: &str) -> Hsla {
    if is_light_theme(theme) {
        hex(0xf4f4f2)
    } else {
        hex(0x070a10)
    }
}

/// Làm bán trong suốt các lớp nền chính để ảnh nền ứng dụng hiện xuyên suốt mà vẫn giữ rõ chữ.
fn apply_wallpaper_translucency(mut p: Palette) -> Palette {
    if p.is_dark {
        p.bg = hexa(0x070a10, 0.30);
        p.bg2 = hexa(0x0b0f17, 0.68);
        p.rail = hexa(0x07090f, 0.76);
        p.chat_bg = hexa(0x080c13, 0.34);
        p.pinned_bg = hexa(0x101724, 0.76);
        p.composer_bg = hexa(0x121927, 0.78);
        p.surface = hexa(0x111622, 0.90);
        p.surface2 = hexa(0x161d2b, 0.90);
        p.surface3 = hexa(0x1e283b, 0.92);
        p.mine = hexa(0x173e73, 0.90);
    } else {
        p.bg = hexa(0xf4f4f2, 0.28);
        p.bg2 = hexa(0xffffff, 0.72);
        p.rail = hexa(0x0068ff, 0.80);
        p.chat_bg = hexa(0xecebe7, 0.34);
        p.pinned_bg = hexa(0xf1f5f9, 0.78);
        p.composer_bg = hexa(0xffffff, 0.80);
        p.surface = hexa(0xffffff, 0.92);
        p.surface2 = hexa(0xf4f4f2, 0.90);
        p.surface3 = hexa(0xe8e8e5, 0.92);
        p.mine = hexa(0xe5f1ff, 0.92);
    }
    p
}

/// Trả về bảng màu ứng với `shell_settings.theme` (`"light"` | `"dark"` | `"system"`).
pub fn palette(theme: &str) -> Palette {
    let base = if is_light_theme(theme) {
        light_palette()
    } else {
        dark_palette()
    };
    if is_wallpaper_active() {
        apply_wallpaper_translucency(base)
    } else {
        base
    }
}

/// Tính cỡ chữ tin nhắn (px) theo phần trăm scale (`75..=250`).
#[inline]
pub fn msg_font_px_for_pct(pct: u16) -> f32 {
    let clamped = pct.clamp(FONT_SCALE_MIN_PCT, FONT_SCALE_MAX_PCT);
    ((BASE_MSG_FONT_PX * (clamped as f32 / 100.0)) * 10.0).round() / 10.0
}

/// Cỡ chữ tin nhắn (px) theo `shell_settings.font_size` (`"75%"`..`"250%"` hoặc giá trị cũ `"sm"` | `"md"` | `"lg"`).
#[inline]
pub fn msg_font_px(size: &str) -> f32 {
    let pct = parse_font_scale_pct(size).unwrap_or(FONT_SCALE_DEFAULT_PCT);
    msg_font_px_for_pct(pct)
}

/// Đồng bộ chế độ sáng/tối của `gpui_component::Theme` khớp với `shell_settings.theme`.
///
/// An toàn để gọi nhiều lần: chỉ gọi `Theme::change` khi `mode` thực sự thay đổi
/// nhằm tránh làm mới cửa sổ thừa mỗi frame.
pub fn sync_gpui_component_theme(theme: &str, window: Option<&mut Window>, cx: &mut App) {
    let target = if is_light_theme(theme) {
        ThemeMode::Light
    } else {
        ThemeMode::Dark
    };
    let needs_change = cx
        .try_global::<Theme>()
        .map(|t| t.mode != target)
        .unwrap_or(true);
    if let Some(window) = window {
        let mut w_opt = Some(window);
        if needs_change {
            Theme::change(target, w_opt.as_deref_mut(), cx);
        }
        let scale = ui_scale();
        let rem_px = ((16.0 * scale) * 10.0).round() / 10.0;
        let mono_px = ((13.0 * scale) * 10.0).round() / 10.0;
        if cx.has_global::<Theme>() {
            let th = gpui_component::Theme::global_mut(cx);
            th.font_size = px(rem_px);
            th.mono_font_size = px(mono_px);
            #[cfg(target_os = "linux")]
            if th.font_family.as_ref() != "Inter" {
                th.font_family = "Inter".into();
            }
        }
        if let Some(w) = w_opt {
            w.set_rem_size(px(rem_px));
        }
    } else {
        if needs_change {
            Theme::change(target, None, cx);
        }
        let scale = ui_scale();
        let rem_px = ((16.0 * scale) * 10.0).round() / 10.0;
        let mono_px = ((13.0 * scale) * 10.0).round() / 10.0;
        if cx.has_global::<Theme>() {
            let th = gpui_component::Theme::global_mut(cx);
            th.font_size = px(rem_px);
            th.mono_font_size = px(mono_px);
            #[cfg(target_os = "linux")]
            if th.font_family.as_ref() != "Inter" {
                th.font_family = "Inter".into();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette_switches_dark_and_light() {
        let d = palette("dark");
        let l = palette("light");
        assert!(d.is_dark);
        assert!(!l.is_dark);
        assert_ne!(d.bg, l.bg);
        assert_ne!(d.chat_bg, l.chat_bg);
        assert_ne!(d.mine, l.mine);
    }

    #[test]
    fn msg_font_px_maps_sizes() {
        assert_eq!(msg_font_px("small"), 13.0);
        assert_eq!(msg_font_px("medium"), 14.0);
        assert_eq!(msg_font_px("large"), 16.0);
        assert_eq!(msg_font_px("100%"), 14.0);
        assert_eq!(msg_font_px("150%"), 21.0);
        assert_eq!(msg_font_px("200%"), 28.0);
        assert_eq!(msg_font_px("250%"), 35.0);
        assert_eq!(msg_font_px("75%"), 10.5);
        assert_eq!(msg_font_px(""), 14.0);
    }

    #[test]
    fn hex_and_hexa_preserve_alpha() {
        let opaque = hex(0x0b7cff);
        assert!((opaque.a - 1.0).abs() < 1e-4);
        let soft = hexa(0x0b7cff, 0.16);
        assert!((soft.a - 0.16).abs() < 1e-4);
    }

    #[test]
    fn apply_wallpaper_translucency_lowers_panel_alpha() {
        let d = apply_wallpaper_translucency(dark_palette());
        assert!(d.bg.a < 0.5 && d.chat_bg.a < 0.5 && d.bg2.a < 0.8 && d.rail.a < 0.9);
        let l = apply_wallpaper_translucency(light_palette());
        assert!(l.bg.a < 0.5 && l.chat_bg.a < 0.5 && l.bg2.a < 0.8 && l.rail.a < 0.9);
    }
}
