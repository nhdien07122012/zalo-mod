//! Hộp thoại Thiết lập Zalux trên GPUI (5 tab:
//! Chung · Riêng tư · Âm thanh · Phản hồi nhanh · Hệ thống) + modal Đồng bộ lịch sử.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use gpui::prelude::*;
use gpui::{
    AnyElement, App, AsyncApp, Context, ElementId, Entity, FontWeight, ImageSource, ObjectFit,
    Render, RenderImage, SharedString, Subscription, Window, div, img, px, relative,
};
use gpui_component::Sizable as _;
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::slider::{Slider, SliderEvent, SliderState};
use serde_json::json;

use crate::app::{AppStore, call_actions, media_cache, open_external, social_actions, updater_actions};
use crate::i18n::{Lang, t};
use crate::system::updater::{self, UpdatePhase, UpdateState};
use crate::system::{SystemManager, sound, window_state};
use crate::ui::common::{action_btn, modal_backdrop, modal_header, pill_badge};
use crate::ui::icons::{IconKind, icon};
use crate::ui::theme::{
    Palette, fpx, hex, hexa, msg_font_px_for_pct, palette, scale_f32, set_ui_scale, spx,
    sync_gpui_component_theme,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SettingsTab {
    General,
    Privacy,
    Sound,
    QuickReply,
    System,
}

impl SettingsTab {
    fn from_index(idx: usize) -> Self {
        match idx {
            1 => Self::Privacy,
            2 => Self::Sound,
            3 => Self::QuickReply,
            4 => Self::System,
            _ => Self::General,
        }
    }

    fn all() -> [Self; 5] {
        [
            Self::General,
            Self::Privacy,
            Self::Sound,
            Self::QuickReply,
            Self::System,
        ]
    }

    fn id(self) -> &'static str {
        match self {
            Self::General => "set-tab-general",
            Self::Privacy => "set-tab-privacy",
            Self::Sound => "set-tab-sound",
            Self::QuickReply => "set-tab-quickreply",
            Self::System => "set-tab-system",
        }
    }

    fn label(self, lang: Lang) -> &'static str {
        match self {
            Self::General => t(lang, "Chung", "General"),
            Self::Privacy => t(lang, "Riêng tư", "Privacy"),
            Self::Sound => t(lang, "Âm thanh", "Sound"),
            Self::QuickReply => t(lang, "Phản hồi", "Quick Reply"),
            Self::System => t(lang, "Hệ thống", "System"),
        }
    }
}

fn apply_shell_patch(
    store: &Entity<AppStore>,
    patch: serde_json::Value,
    window: Option<&mut Window>,
    cx: &mut App,
) {
    let next = SystemManager::update_shell_settings(patch);
    let theme_now = next.theme.clone();
    set_ui_scale(&next.font_size);
    store.update(cx, |s, cx| {
        s.shell_settings = next;
        cx.notify();
    });
    sync_gpui_component_theme(&theme_now, window, cx);
}

fn apply_font_scale(
    store: &Entity<AppStore>,
    pct: u16,
    window: Option<&mut Window>,
    cx: &mut App,
) {
    let formatted = window_state::format_font_scale_pct(pct);
    apply_shell_patch(store, json!({ "font_size": formatted }), window, cx);
}

fn format_last_sync_label(last_sync_ms: i64, lang: Lang) -> String {
    if last_sync_ms <= 0 {
        return t(
            lang,
            "Lần đồng bộ gần nhất: Chưa đồng bộ",
            "Last sync: Not synced yet",
        )
        .to_string();
    }
    let formatted = time::OffsetDateTime::from_unix_timestamp(last_sync_ms / 1000)
        .ok()
        .map(|dt| {
            let local = time::UtcOffset::current_local_offset()
                .map(|off| dt.to_offset(off))
                .unwrap_or(dt);
            format!(
                "{:02}:{:02} · {:02}/{:02}/{:04}",
                local.hour(),
                local.minute(),
                local.day(),
                local.month() as u8,
                local.year()
            )
        });
    match formatted {
        Some(ts) => {
            if lang.is_en() {
                format!("Last sync: {ts}")
            } else {
                format!("Lần đồng bộ gần nhất: {ts}")
            }
        }
        None => t(lang, "Lần đồng bộ gần nhất: Chưa rõ", "Last sync: Unknown").to_string(),
    }
}

#[allow(clippy::too_many_arguments)]
fn grouped_toggle_row(
    id: &'static str,
    kind: IconKind,
    title: impl Into<SharedString>,
    desc: impl Into<SharedString>,
    checked: bool,
    disabled: bool,
    with_top_divider: bool,
    pal: Palette,
    on_toggle: impl Fn(bool, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let switch_id = format!("{id}-sw");
    let cb = std::rc::Rc::new(on_toggle);
    let cb_sw = cb.clone();
    let mut row = div()
        .id(id)
        .w_full()
        .px(px(12.0))
        .py(px(10.0))
        .when(with_top_divider, |d| {
            d.border_t_1().border_color(pal.line_soft)
        })
        .flex()
        .items_center()
        .gap(px(11.0))
        .when(disabled, |d| d.opacity(0.55))
        .when(!disabled, |d| {
            d.cursor_pointer().hover(move |s| s.bg(pal.surface2))
        })
        .child(
            div()
                .size(px(30.0))
                .rounded(px(8.0))
                .bg(pal.accent_soft)
                .border_1()
                .border_color(hexa(0x3f9bff, 0.24))
                .flex()
                .items_center()
                .justify_center()
                .flex_shrink_0()
                .child(icon(kind, 15.0, pal.accent_fg)),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .text_size(fpx(13.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(pal.text)
                        .whitespace_normal()
                        .child(title.into()),
                )
                .child(
                    div()
                        .text_size(fpx(11.5))
                        .text_color(pal.muted)
                        .whitespace_normal()
                        .child(desc.into()),
                ),
        )
        .child(studio_switch(
            ElementId::Name(SharedString::from(switch_id)),
            checked,
            disabled,
            pal,
            move |next, window, cx| cb_sw(next, window, cx),
        ));
    if !disabled {
        row = row.on_click(move |_, window, cx| {
            cx.stop_propagation();
            cb(!checked, window, cx);
        });
    }
    row.into_any_element()
}

fn kbd_chip(keys: &'static str, label: &'static str, pal: Palette) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap(px(7.0))
        .child(
            div()
                .px(px(6.5))
                .py(px(2.5))
                .rounded(px(5.0))
                .bg(pal.surface3)
                .border_1()
                .border_color(pal.border_strong)
                .text_size(fpx(10.5))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(pal.text2)
                .whitespace_nowrap()
                .child(keys),
        )
        .child(
            div()
                .text_size(fpx(11.5))
                .text_color(pal.muted)
                .whitespace_nowrap()
                .child(label),
        )
        .into_any_element()
}

fn footer_link(
    id: &'static str,
    label: &'static str,
    url: &'static str,
    pal: Palette,
) -> AnyElement {
    div()
        .id(id)
        .px(px(4.0))
        .py(px(2.0))
        .rounded(px(5.0))
        .text_size(fpx(11.5))
        .font_weight(FontWeight::MEDIUM)
        .text_color(pal.muted)
        .cursor_pointer()
        .hover(move |s| s.text_color(pal.text))
        .active(move |s| s.opacity(0.75))
        .on_click(move |_, _, cx| {
            cx.stop_propagation();
            open_external(url);
        })
        .child(label)
        .into_any_element()
}

fn studio_switch(
    id: impl Into<ElementId>,
    checked: bool,
    disabled: bool,
    pal: Palette,
    on_toggle: impl Fn(bool, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let track_bg = if checked {
        pal.accent
    } else if pal.is_dark {
        hexa(0xffffff, 0.14)
    } else {
        pal.surface3
    };
    let track_border = if checked {
        hexa(0x7cb9ff, 0.40)
    } else {
        pal.border_strong
    };

    let mut track = div()
        .id(id)
        .w(px(42.0))
        .h(px(24.0))
        .p(px(2.0))
        .rounded_full()
        .bg(track_bg)
        .border_1()
        .border_color(track_border)
        .flex()
        .items_center()
        .flex_shrink_0()
        .when(checked, |d| d.justify_end())
        .when(!checked, |d| d.justify_start())
        .when(disabled, |d| d.opacity(0.42))
        .when(!disabled, |d| d.cursor_pointer())
        .child(
            div()
                .size(px(18.0))
                .rounded_full()
                .bg(hex(0xffffff))
                .shadow_sm(),
        );

    if !disabled {
        track = track.on_click(move |_, window, cx| {
            cx.stop_propagation();
            on_toggle(!checked, window, cx);
        });
    }

    track.into_any_element()
}

fn seg_btn(
    id: impl Into<ElementId>,
    opt_icon: Option<IconKind>,
    label: &'static str,
    active: bool,
    pal: Palette,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    let (bg, fg, border) = if active {
        (
            if pal.is_dark {
                pal.accent_soft
            } else {
                pal.surface
            },
            if pal.is_dark {
                hex(0xffffff)
            } else {
                pal.accent_fg
            },
            if pal.is_dark {
                hexa(0x3f9bff, 0.36)
            } else {
                pal.border_strong
            },
        )
    } else {
        (
            gpui::transparent_black(),
            pal.muted,
            gpui::transparent_black(),
        )
    };
    let mut btn = div()
        .id(id)
        .flex_1()
        .min_w_0()
        .h(spx(30.0))
        .px(spx(8.0))
        .rounded(px(7.0))
        .bg(bg)
        .border_1()
        .border_color(border)
        .flex()
        .items_center()
        .justify_center()
        .gap(px(5.0))
        .text_size(fpx(12.0))
        .font_weight(if active {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::MEDIUM
        })
        .text_color(fg)
        .whitespace_nowrap()
        .cursor_pointer()
        .hover(move |s| {
            if active {
                s
            } else {
                s.bg(pal.surface3).text_color(pal.text)
            }
        })
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            on_click(window, cx);
        });
    if let Some(ico) = opt_icon {
        btn = btn.child(icon(ico, 13.0, fg));
    }
    btn.child(label).into_any_element()
}

fn inline_seg_card(
    kind: IconKind,
    title: &'static str,
    pal: Palette,
    options: Vec<AnyElement>,
) -> AnyElement {
    let pill_bg = if pal.is_dark {
        hexa(0x080c14, 0.55)
    } else {
        pal.surface2
    };
    let mut seg_wrap = div()
        .w(spx(282.0))
        .max_w_full()
        .flex_shrink_0()
        .flex()
        .items_center()
        .gap(px(3.0))
        .p(px(3.0))
        .rounded(px(9.0))
        .bg(pill_bg)
        .border_1()
        .border_color(pal.border);
    for opt in options {
        seg_wrap = seg_wrap.child(opt);
    }

    div()
        .w_full()
        .px(px(12.0))
        .py(px(8.0))
        .rounded(px(12.0))
        .bg(pal.surface)
        .border_1()
        .border_color(pal.border)
        .flex()
        .items_center()
        .justify_between()
        .gap(px(10.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .min_w_0()
                .child(
                    div()
                        .size(px(30.0))
                        .rounded(px(8.0))
                        .bg(pal.accent_soft)
                        .border_1()
                        .border_color(hexa(0x3f9bff, 0.24))
                        .flex()
                        .items_center()
                        .justify_center()
                        .flex_shrink_0()
                        .child(icon(kind, 15.0, pal.accent_fg)),
                )
                .child(
                    div()
                        .text_size(fpx(13.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(pal.text)
                        .child(title),
                ),
        )
        .child(seg_wrap)
        .into_any_element()
}

#[allow(clippy::too_many_arguments)]
fn toggle_row(
    id: &'static str,
    kind: IconKind,
    title: impl Into<SharedString>,
    desc: impl Into<SharedString>,
    checked: bool,
    disabled: bool,
    pal: Palette,
    on_toggle: impl Fn(bool, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let switch_id = format!("{id}-sw");
    let cb = std::rc::Rc::new(on_toggle);
    let cb_sw = cb.clone();
    let mut row = div()
        .id(id)
        .w_full()
        .px(px(12.0))
        .py(px(10.0))
        .rounded(px(12.0))
        .bg(pal.surface)
        .border_1()
        .border_color(pal.border)
        .flex()
        .items_center()
        .gap(px(11.0))
        .when(disabled, |d| d.opacity(0.55))
        .when(!disabled, |d| {
            d.cursor_pointer()
                .hover(move |s| s.border_color(pal.border_strong))
        })
        .child(
            div()
                .size(px(30.0))
                .rounded(px(8.0))
                .bg(pal.accent_soft)
                .border_1()
                .border_color(hexa(0x3f9bff, 0.24))
                .flex()
                .items_center()
                .justify_center()
                .flex_shrink_0()
                .child(icon(kind, 15.0, pal.accent_fg)),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .text_size(fpx(13.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(pal.text)
                        .whitespace_normal()
                        .child(title.into()),
                )
                .child(
                    div()
                        .text_size(fpx(11.5))
                        .text_color(pal.muted)
                        .whitespace_normal()
                        .child(desc.into()),
                ),
        )
        .child(studio_switch(
            ElementId::Name(SharedString::from(switch_id)),
            checked,
            disabled,
            pal,
            move |next, window, cx| cb_sw(next, window, cx),
        ));
    if !disabled {
        row = row.on_click(move |_, window, cx| {
            cx.stop_propagation();
            cb(!checked, window, cx);
        });
    }
    row.into_any_element()
}

fn section_title(label: impl Into<SharedString>, pal: Palette) -> AnyElement {
    div()
        .px(px(2.0))
        .text_size(fpx(11.5))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(pal.muted)
        .child(label.into())
        .into_any_element()
}

// ---------------------------------------------------------------------------
// SettingsModalView (GPUI Entity)
// ---------------------------------------------------------------------------

pub struct SettingsModalView {
    store: Entity<AppStore>,
    tab: SettingsTab,
    was_open: bool,
    sound_sub: usize, // 0 = Nhạc chuông, 1 = Thông báo
    playing_file: Option<String>,
    playing_seq: u64,
    pin_input: Entity<InputState>,
    qr_input: Entity<InputState>,
    qr_edit_input: Entity<InputState>,
    editing_qr_idx: Option<usize>,
    font_scale_slider: Entity<SliderState>,
    preview_scale_pct: Option<u16>,
    last_synced_scale_pct: u16,
    wp_opacity_slider: Entity<SliderState>,
    wp_blur_slider: Entity<SliderState>,
    wp_grain_slider: Entity<SliderState>,
    preview_wp_opacity: Option<u8>,
    preview_wp_blur: Option<u8>,
    preview_wp_grain: Option<u8>,
    last_synced_wp: (u8, u8, u8),
    wp_debounce_seq: u64,
    last_lang: Lang,
    _subs: Vec<Subscription>,
}

impl SettingsModalView {
    pub fn new(store: Entity<AppStore>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        sound::prepare(&sound::sounds_dir());

        let (lang, initial_scale_pct, init_wp_op, init_wp_blur, init_wp_grain) = {
            let s = store.read(cx);
            (
                s.lang(),
                s.shell_settings.font_scale_pct(),
                s.shell_settings.wallpaper_opacity,
                s.shell_settings.wallpaper_blur,
                s.shell_settings.wallpaper_grain,
            )
        };
        let font_scale_slider = cx.new(|_| {
            SliderState::new()
                .min(window_state::FONT_SCALE_MIN_PCT as f32)
                .max(window_state::FONT_SCALE_MAX_PCT as f32)
                .step(window_state::FONT_SCALE_STEP_PCT as f32)
                .default_value(initial_scale_pct as f32)
        });
        let wp_opacity_slider = cx.new(|_| {
            SliderState::new()
                .min(window_state::WALLPAPER_OPACITY_MIN as f32)
                .max(window_state::WALLPAPER_OPACITY_MAX as f32)
                .step(5.0)
                .default_value(init_wp_op as f32)
        });
        let wp_blur_slider = cx.new(|_| {
            SliderState::new()
                .min(window_state::WALLPAPER_BLUR_MIN as f32)
                .max(window_state::WALLPAPER_BLUR_MAX as f32)
                .step(1.0)
                .default_value(init_wp_blur as f32)
        });
        let wp_grain_slider = cx.new(|_| {
            SliderState::new()
                .min(window_state::WALLPAPER_GRAIN_MIN as f32)
                .max(window_state::WALLPAPER_GRAIN_MAX as f32)
                .step(2.0)
                .default_value(init_wp_grain as f32)
        });
        let pin_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(t(lang, "Nhập 4 chữ số (vd 1234)", "Enter 4 digits (e.g. 1234)"))
                .masked(true)
        });
        let qr_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(t(
                lang,
                "Thêm câu phản hồi nhanh mới (tối đa 5 câu)…",
                "Add a new quick reply (up to 5)…",
            ))
        });
        let qr_edit_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(t(
                lang,
                "Nhập nội dung phản hồi nhanh…",
                "Enter quick reply message…",
            ))
        });

        let mut subs = Vec::new();
        subs.push(cx.observe(&store, |this, store, cx| {
            if !store.read(cx).settings_open && this.playing_file.is_some() {
                sound::stop_preview();
                this.playing_file = None;
            }
            cx.notify();
        }));
        subs.push(cx.subscribe_in(
            &pin_input,
            window,
            |this, _, ev: &InputEvent, window, cx| {
                if matches!(ev, InputEvent::PressEnter { .. }) {
                    this.submit_hidden_pin(window, cx);
                }
            },
        ));
        subs.push(cx.subscribe_in(
            &qr_input,
            window,
            |this, _, ev: &InputEvent, window, cx| {
                if matches!(ev, InputEvent::PressEnter { .. }) {
                    this.add_quick_reply(window, cx);
                }
            },
        ));
        subs.push(cx.subscribe_in(
            &qr_edit_input,
            window,
            |this, _, ev: &InputEvent, window, cx| {
                if matches!(ev, InputEvent::PressEnter { .. }) {
                    this.commit_edit_quick_reply(window, cx);
                }
            },
        ));
        subs.push(cx.subscribe_in(
            &font_scale_slider,
            window,
            |this, _, ev: &SliderEvent, window, cx| match ev {
                SliderEvent::Change(val) => {
                    let pct = (val.end().round() as u16).clamp(
                        window_state::FONT_SCALE_MIN_PCT,
                        window_state::FONT_SCALE_MAX_PCT,
                    );
                    this.preview_scale_pct = Some(pct);
                    cx.notify();
                }
                SliderEvent::Release(val) => {
                    let pct = (val.end().round() as u16).clamp(
                        window_state::FONT_SCALE_MIN_PCT,
                        window_state::FONT_SCALE_MAX_PCT,
                    );
                    this.preview_scale_pct = None;
                    this.last_synced_scale_pct = pct;
                    apply_font_scale(&this.store, pct, Some(window), cx);
                    cx.notify();
                }
            },
        ));
        subs.push(cx.subscribe_in(
            &wp_opacity_slider,
            window,
            |this, _, ev: &SliderEvent, window, cx| match ev {
                SliderEvent::Change(val) => {
                    let op = (val.end().round() as u8).clamp(
                        window_state::WALLPAPER_OPACITY_MIN,
                        window_state::WALLPAPER_OPACITY_MAX,
                    );
                    this.preview_wp_opacity = Some(op);
                    this.store.update(cx, |s, cx| {
                        s.wallpaper_preview_opacity = Some(op);
                        cx.notify();
                    });
                    cx.notify();
                }
                SliderEvent::Release(val) => {
                    let op = (val.end().round() as u8).clamp(
                        window_state::WALLPAPER_OPACITY_MIN,
                        window_state::WALLPAPER_OPACITY_MAX,
                    );
                    this.preview_wp_opacity = None;
                    this.last_synced_wp.0 = op;
                    this.store.update(cx, |s, _| {
                        s.wallpaper_preview_opacity = None;
                    });
                    apply_shell_patch(
                        &this.store,
                        json!({ "wallpaper_opacity": op }),
                        Some(window),
                        cx,
                    );
                    cx.notify();
                }
            },
        ));
        subs.push(cx.subscribe_in(
            &wp_blur_slider,
            window,
            |this, _, ev: &SliderEvent, window, cx| match ev {
                SliderEvent::Change(val) => {
                    let blur = (val.end().round() as u8).clamp(
                        window_state::WALLPAPER_BLUR_MIN,
                        window_state::WALLPAPER_BLUR_MAX,
                    );
                    this.preview_wp_blur = Some(blur);
                    this.schedule_wallpaper_preview(cx);
                    cx.notify();
                }
                SliderEvent::Release(val) => {
                    let blur = (val.end().round() as u8).clamp(
                        window_state::WALLPAPER_BLUR_MIN,
                        window_state::WALLPAPER_BLUR_MAX,
                    );
                    this.preview_wp_blur = None;
                    this.last_synced_wp.1 = blur;
                    this.wp_debounce_seq = this.wp_debounce_seq.wrapping_add(1);
                    apply_shell_patch(
                        &this.store,
                        json!({ "wallpaper_blur": blur }),
                        Some(window),
                        cx,
                    );
                    crate::app::reload_wallpaper_now(this.store.clone(), cx);
                    cx.notify();
                }
            },
        ));
        subs.push(cx.subscribe_in(
            &wp_grain_slider,
            window,
            |this, _, ev: &SliderEvent, window, cx| match ev {
                SliderEvent::Change(val) => {
                    let grain = (val.end().round() as u8).clamp(
                        window_state::WALLPAPER_GRAIN_MIN,
                        window_state::WALLPAPER_GRAIN_MAX,
                    );
                    this.preview_wp_grain = Some(grain);
                    this.schedule_wallpaper_preview(cx);
                    cx.notify();
                }
                SliderEvent::Release(val) => {
                    let grain = (val.end().round() as u8).clamp(
                        window_state::WALLPAPER_GRAIN_MIN,
                        window_state::WALLPAPER_GRAIN_MAX,
                    );
                    this.preview_wp_grain = None;
                    this.last_synced_wp.2 = grain;
                    this.wp_debounce_seq = this.wp_debounce_seq.wrapping_add(1);
                    apply_shell_patch(
                        &this.store,
                        json!({ "wallpaper_grain": grain }),
                        Some(window),
                        cx,
                    );
                    crate::app::reload_wallpaper_now(this.store.clone(), cx);
                    cx.notify();
                }
            },
        ));

        Self {
            store,
            tab: SettingsTab::General,
            was_open: false,
            sound_sub: 0,
            playing_file: None,
            playing_seq: 0,
            pin_input,
            qr_input,
            qr_edit_input,
            editing_qr_idx: None,
            font_scale_slider,
            preview_scale_pct: None,
            last_synced_scale_pct: initial_scale_pct,
            wp_opacity_slider,
            wp_blur_slider,
            wp_grain_slider,
            preview_wp_opacity: None,
            preview_wp_blur: None,
            preview_wp_grain: None,
            last_synced_wp: (init_wp_op, init_wp_blur, init_wp_grain),
            wp_debounce_seq: 0,
            last_lang: lang,
            _subs: subs,
        }
    }

    fn schedule_wallpaper_preview(&mut self, cx: &mut Context<Self>) {
        self.wp_debounce_seq = self.wp_debounce_seq.wrapping_add(1);
        let seq = self.wp_debounce_seq;
        cx.spawn(async move |this, cx: &mut AsyncApp| {
            cx.background_executor().timer(Duration::from_millis(90)).await;
            let _ = this.update(cx, |view, cx| {
                if view.wp_debounce_seq != seq {
                    return;
                }
                let (path, blur_cfg, grain_cfg) = {
                    let s = view.store.read(cx);
                    (
                        s.shell_settings.wallpaper_path.clone(),
                        s.shell_settings.wallpaper_blur,
                        s.shell_settings.wallpaper_grain,
                    )
                };
                if path.is_empty() {
                    return;
                }
                let blur = view.preview_wp_blur.unwrap_or(blur_cfg);
                let grain = view.preview_wp_grain.unwrap_or(grain_cfg);
                crate::app::reload_wallpaper_with_params(view.store.clone(), path, blur, grain, cx);
            });
        })
        .detach();
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        sound::stop_preview();
        self.playing_file = None;
        self.editing_qr_idx = None;
        self.preview_wp_opacity = None;
        self.preview_wp_blur = None;
        self.preview_wp_grain = None;
        self.store.update(cx, |s, cx| {
            s.settings_open = false;
            s.settings_target_tab = None;
            s.wallpaper_preview_opacity = None;
            cx.notify();
        });
    }

    fn select_tab(&mut self, tab: SettingsTab, cx: &mut Context<Self>) {
        if tab != SettingsTab::Sound && self.playing_file.is_some() {
            sound::stop_preview();
            self.playing_file = None;
        }
        if tab != SettingsTab::QuickReply {
            self.editing_qr_idx = None;
        }
        self.tab = tab;
        cx.notify();
    }

    fn toggle_sound_preview(&mut self, key: String, path: PathBuf, cx: &mut Context<Self>) {
        if self.playing_file.as_deref() == Some(key.as_str()) {
            sound::stop_preview();
            self.playing_file = None;
            cx.notify();
            return;
        }
        self.playing_seq = self.playing_seq.wrapping_add(1);
        let seq = self.playing_seq;
        self.playing_file = Some(key);
        sound::play_preview(&path);
        cx.notify();

        cx.spawn(async move |this, cx: &mut AsyncApp| {
            cx.background_executor().timer(Duration::from_secs(4)).await;
            let _ = this.update(cx, |view, cx| {
                if view.playing_seq == seq {
                    view.playing_file = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn submit_hidden_pin(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let pin = self.pin_input.read(cx).value().trim().to_string();
        if pin.len() != 4 || !pin.chars().all(|c| c.is_ascii_digit()) {
            self.store.update(cx, |s, cx| {
                let lang = s.lang();
                s.show_toast(
                    t(
                        lang,
                        "Mã PIN phải gồm đúng 4 chữ số",
                        "PIN must be exactly 4 digits",
                    ),
                    true,
                    cx,
                );
            });
            return;
        }
        social_actions::reset_hidden_chat_pin_now(self.store.clone(), pin, cx);
        self.pin_input.update(cx, |inp, cx| {
            inp.set_value("", window, cx);
        });
    }

    #[allow(dead_code)]
    fn clear_hidden_pin(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        social_actions::reset_hidden_chat_pin_now(self.store.clone(), String::new(), cx);
        self.pin_input.update(cx, |inp, cx| {
            inp.set_value("", window, cx);
        });
    }

    fn add_quick_reply(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.qr_input.read(cx).value().trim().to_string();
        if text.is_empty() {
            return;
        }
        let mut next = self.store.read(cx).shell_settings.quick_replies.clone();
        if next.len() >= 5 {
            return;
        }
        next.push(text);
        apply_shell_patch(&self.store, json!({ "quick_replies": next }), Some(window), cx);
        self.qr_input.update(cx, |inp, cx| {
            inp.set_value("", window, cx);
        });
    }

    fn start_edit_quick_reply(
        &mut self,
        idx: usize,
        current: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.editing_qr_idx = Some(idx);
        self.qr_edit_input.update(cx, |inp, cx| {
            inp.set_value(current, window, cx);
        });
        cx.notify();
    }

    fn commit_edit_quick_reply(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(idx) = self.editing_qr_idx.take() else {
            return;
        };
        let cleaned = self.qr_edit_input.read(cx).value().trim().to_string();
        if cleaned.is_empty() {
            cx.notify();
            return;
        }
        let mut next = self.store.read(cx).shell_settings.quick_replies.clone();
        if idx < next.len() {
            next[idx] = cleaned;
            apply_shell_patch(&self.store, json!({ "quick_replies": next }), Some(window), cx);
        }
        cx.notify();
    }

    fn cancel_edit_quick_reply(&mut self, cx: &mut Context<Self>) {
        self.editing_qr_idx = None;
        cx.notify();
    }

    fn render_font_scale_card(
        &self,
        lang: Lang,
        display_pct: u16,
        saved_pct: u16,
        preview_msg_px: f32,
        pal: Palette,
    ) -> AnyElement {
        let presets: [u16; 7] = [90, 100, 125, 150, 175, 200, 250];
        let at_min = saved_pct <= window_state::FONT_SCALE_MIN_PCT;
        let at_max = saved_pct >= window_state::FONT_SCALE_MAX_PCT;
        let preview_px_label = if (preview_msg_px.fract() - 0.0).abs() < 0.05 {
            format!("{:.0}px", preview_msg_px)
        } else {
            format!("{:.1}px", preview_msg_px)
        };

        let st_dec = self.store.clone();
        let sl_dec = self.font_scale_slider.clone();
        let st_inc = self.store.clone();
        let sl_inc = self.font_scale_slider.clone();
        let st_rst = self.store.clone();
        let sl_rst = self.font_scale_slider.clone();

        let step_btn = |id: &'static str, label: &'static str, disabled: bool| {
            let mut el = div()
                .id(id)
                .w(spx(28.0))
                .h(spx(28.0))
                .rounded(px(8.0))
                .bg(pal.surface2)
                .border_1()
                .border_color(pal.border)
                .flex()
                .items_center()
                .justify_center()
                .text_size(fpx(14.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(if disabled { pal.muted } else { pal.text });
            if !disabled {
                el = el
                    .cursor_pointer()
                    .hover(move |s| s.bg(pal.surface3).border_color(pal.border_strong));
            }
            el.child(label)
        };

        let mut chips_row = div().flex().flex_wrap().items_center().gap(spx(5.0));
        for preset in presets {
            let active = display_pct == preset;
            let st_p = self.store.clone();
            let sl_p = self.font_scale_slider.clone();
            chips_row = chips_row.child(
                div()
                    .id(("set-font-preset", preset as u64))
                    .px(spx(8.0))
                    .py(spx(4.0))
                    .rounded(px(7.0))
                    .bg(if active { pal.accent_soft } else { pal.surface2 })
                    .border_1()
                    .border_color(if active { pal.accent } else { pal.border })
                    .text_size(fpx(11.5))
                    .font_weight(if active {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::MEDIUM
                    })
                    .text_color(if active { pal.accent_fg } else { pal.text2 })
                    .cursor_pointer()
                    .hover(move |s| {
                        if active {
                            s
                        } else {
                            s.bg(pal.surface3).text_color(pal.text)
                        }
                    })
                    .on_click(move |_, window, cx| {
                        apply_font_scale(&st_p, preset, Some(window), cx);
                        sl_p.update(cx, |st, cx| st.set_value(preset as f32, window, cx));
                    })
                    .child(format!("{preset}%")),
            );
        }

        let mut header_right = div()
            .flex()
            .items_center()
            .gap(spx(6.0))
            .flex_shrink_0()
            .child(
                div()
                    .px(spx(8.0))
                    .py(spx(3.0))
                    .rounded(px(7.0))
                    .bg(pal.accent_soft)
                    .border_1()
                    .border_color(pal.accent)
                    .text_size(fpx(12.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(pal.accent_fg)
                    .child(format!("{display_pct}% · {preview_px_label}")),
            );
        if display_pct != window_state::FONT_SCALE_DEFAULT_PCT {
            header_right = header_right.child(
                div()
                    .id("set-font-scale-reset")
                    .px(spx(8.0))
                    .py(spx(3.0))
                    .rounded(px(7.0))
                    .bg(pal.surface2)
                    .border_1()
                    .border_color(pal.border)
                    .text_size(fpx(11.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(pal.text2)
                    .cursor_pointer()
                    .hover(move |s| s.bg(pal.surface3).text_color(pal.text))
                    .on_click(move |_, window, cx| {
                        let def = window_state::FONT_SCALE_DEFAULT_PCT;
                        apply_font_scale(&st_rst, def, Some(window), cx);
                        sl_rst.update(cx, |st, cx| st.set_value(def as f32, window, cx));
                    })
                    .child(t(lang, "Mặc định", "Reset")),
            );
        }

        div()
            .p(spx(12.0))
            .rounded(px(12.0))
            .bg(pal.surface)
            .border_1()
            .border_color(pal.border)
            .flex()
            .flex_col()
            .gap(spx(10.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(spx(8.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(spx(8.0))
                            .min_w_0()
                            .child(icon(IconKind::Sliders, 15.0, pal.muted))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(1.0))
                                    .min_w_0()
                                    .child(
                                        div()
                                            .text_size(fpx(13.0))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(pal.text)
                                            .child(t(
                                                lang,
                                                "Tỉ lệ cỡ chữ ứng dụng & tin nhắn",
                                                "App & message font scale",
                                            )),
                                    )
                                    .child(
                                        div()
                                            .text_size(fpx(11.0))
                                            .text_color(pal.muted)
                                            .child("75% – 250% (Ctrl + / Ctrl - / Ctrl 0)"),
                                    ),
                            ),
                    )
                    .child(header_right),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(spx(8.0))
                    .child(
                        step_btn("set-font-scale-dec", "-", at_min).on_click(move |_, window, cx| {
                            let cur = st_dec.read(cx).shell_settings.font_scale_pct();
                            let next = window_state::step_font_scale_pct(cur, false);
                            if next != cur {
                                apply_font_scale(&st_dec, next, Some(window), cx);
                                sl_dec.update(cx, |st, cx| st.set_value(next as f32, window, cx));
                            }
                        }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .px(px(4.0))
                            .child(Slider::new(&self.font_scale_slider).horizontal()),
                    )
                    .child(
                        step_btn("set-font-scale-inc", "+", at_max).on_click(move |_, window, cx| {
                            let cur = st_inc.read(cx).shell_settings.font_scale_pct();
                            let next = window_state::step_font_scale_pct(cur, true);
                            if next != cur {
                                apply_font_scale(&st_inc, next, Some(window), cx);
                                sl_inc.update(cx, |st, cx| st.set_value(next as f32, window, cx));
                            }
                        }),
                    ),
            )
            .child(chips_row)
            .child(
                div()
                    .p(spx(10.0))
                    .rounded(px(9.0))
                    .bg(pal.chat_bg)
                    .border_1()
                    .border_color(pal.border)
                    .flex()
                    .flex_col()
                    .gap(spx(5.0))
                    .child(
                        div()
                            .text_size(fpx(11.0))
                            .text_color(pal.muted)
                            .child(t(lang, "Xem trước cỡ chữ tin nhắn:", "Message text preview:")),
                    )
                    .child(
                        div()
                            .self_start()
                            .max_w_full()
                            .px(spx(11.0))
                            .py(spx(7.0))
                            .rounded(px(12.0))
                            .bg(pal.mine)
                            .text_size(px(preview_msg_px))
                            .line_height(px((preview_msg_px * 1.4).round()))
                            .text_color(pal.text)
                            .child(t(
                                lang,
                                "Xin chào! Cỡ chữ tin nhắn & giao diện sẽ hiển thị như thế này.",
                                "Hello! Messages and app text will scale to this size.",
                            )),
                    ),
            )
            .into_any_element()
    }

    fn render_wallpaper_card(
        &self,
        lang: Lang,
        cfg: &window_state::ShellSettings,
        wallpaper_image: Option<Arc<RenderImage>>,
        wallpaper_loading: bool,
        pal: Palette,
    ) -> AnyElement {
        let has_wp = !cfg.wallpaper_path.is_empty();
        let display_op = self.preview_wp_opacity.unwrap_or(cfg.wallpaper_opacity);
        let display_blur = self.preview_wp_blur.unwrap_or(cfg.wallpaper_blur);
        let display_grain = self.preview_wp_grain.unwrap_or(cfg.wallpaper_grain);
        let is_default_fx = display_op == window_state::WALLPAPER_OPACITY_DEFAULT
            && display_blur == window_state::WALLPAPER_BLUR_DEFAULT
            && display_grain == window_state::WALLPAPER_GRAIN_DEFAULT;

        let st_pick = self.store.clone();
        let st_pick_box = self.store.clone();
        let st_clear = self.store.clone();
        let st_reset = self.store.clone();
        let sl_op_rst = self.wp_opacity_slider.clone();
        let sl_blur_rst = self.wp_blur_slider.clone();
        let sl_grain_rst = self.wp_grain_slider.clone();

        let mut header_actions = div().flex().items_center().gap(spx(6.0)).flex_shrink_0();
        if has_wp {
            header_actions = header_actions.child(
                div()
                    .id("set-wp-clear")
                    .px(spx(9.0))
                    .py(spx(5.0))
                    .rounded(px(8.0))
                    .bg(pal.surface2)
                    .border_1()
                    .border_color(pal.border)
                    .text_size(fpx(11.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(pal.danger)
                    .cursor_pointer()
                    .hover(move |s| s.bg(pal.surface3))
                    .on_click(move |_, _, cx| {
                        cx.stop_propagation();
                        crate::app::clear_wallpaper_now(st_clear.clone(), cx);
                    })
                    .child(t(lang, "Xoá nền", "Remove")),
            );
        }
        header_actions = header_actions.child(
            div()
                .id("set-wp-pick")
                .px(spx(10.0))
                .py(spx(5.0))
                .rounded(px(8.0))
                .bg(pal.accent_soft)
                .border_1()
                .border_color(pal.accent)
                .text_size(fpx(11.5))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(pal.accent_fg)
                .cursor_pointer()
                .hover(move |s| s.opacity(0.9))
                .on_click(move |_, _, cx| {
                    cx.stop_propagation();
                    crate::app::pick_wallpaper_now(st_pick.clone(), cx);
                })
                .child(t(lang, "Chọn ảnh…", "Choose image…")),
        );

        let preview_box = if let Some(wp_img) = wallpaper_image {
            let base = crate::ui::theme::base_bg(&cfg.theme);
            let alpha = display_op.clamp(
                window_state::WALLPAPER_OPACITY_MIN,
                window_state::WALLPAPER_OPACITY_MAX,
            ) as f32
                / 100.0;
            div()
                .relative()
                .w_full()
                .h(spx(110.0))
                .rounded(px(10.0))
                .overflow_hidden()
                .bg(base)
                .border_1()
                .border_color(pal.border_strong)
                .child(
                    img(ImageSource::Render(wp_img))
                        .size_full()
                        .object_fit(ObjectFit::Cover)
                        .opacity(alpha),
                )
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .right_0()
                        .bottom_0()
                        .flex()
                        .child(
                            div()
                                .w(spx(92.0))
                                .h_full()
                                .bg(pal.bg2)
                                .border_r_1()
                                .border_color(pal.border)
                                .p(spx(8.0))
                                .flex()
                                .flex_col()
                                .gap(spx(5.0))
                                .child(div().h(spx(7.0)).w(px(58.0)).rounded(px(4.0)).bg(pal.surface3))
                                .child(div().h(spx(7.0)).w(px(44.0)).rounded(px(4.0)).bg(pal.surface2)),
                        )
                        .child(
                            div()
                                .flex_1()
                                .h_full()
                                .bg(pal.chat_bg)
                                .p(spx(10.0))
                                .flex()
                                .flex_col()
                                .justify_between()
                                .child(
                                    div()
                                        .self_start()
                                        .px(spx(9.0))
                                        .py(spx(4.0))
                                        .rounded(px(9.0))
                                        .bg(pal.surface)
                                        .border_1()
                                        .border_color(pal.border)
                                        .text_size(fpx(11.0))
                                        .text_color(pal.text)
                                        .child(t(lang, "Tin nhắn mẫu", "Sample message")),
                                )
                                .child(
                                    div()
                                        .self_end()
                                        .px(spx(9.0))
                                        .py(spx(4.0))
                                        .rounded(px(9.0))
                                        .bg(pal.mine)
                                        .border_1()
                                        .border_color(pal.mine_border)
                                        .text_size(fpx(11.0))
                                        .text_color(pal.text)
                                        .child(if wallpaper_loading {
                                            t(lang, "Đang xử lý…", "Processing…")
                                        } else {
                                            t(lang, "Xem trước nền", "Wallpaper preview")
                                        }),
                                ),
                        ),
                )
                .into_any_element()
        } else {
            div()
                .id("set-wp-empty-pick")
                .w_full()
                .h(spx(74.0))
                .rounded(px(10.0))
                .bg(pal.surface2)
                .border_1()
                .border_color(pal.border)
                .flex()
                .items_center()
                .justify_center()
                .gap(spx(8.0))
                .cursor_pointer()
                .hover(move |s| s.bg(pal.surface3))
                .on_click(move |_, _, cx| {
                    cx.stop_propagation();
                    crate::app::pick_wallpaper_now(st_pick_box.clone(), cx);
                })
                .child(icon(IconKind::Image, 16.0, pal.muted))
                .child(
                    div()
                        .text_size(fpx(12.0))
                        .text_color(pal.muted)
                        .child(if wallpaper_loading {
                            t(lang, "Đang tải ảnh nền…", "Loading wallpaper…")
                        } else {
                            t(
                                lang,
                                "Chưa chọn ảnh nền · Đang dùng nền mặc định",
                                "No wallpaper · Using default theme background",
                            )
                        }),
                )
                .into_any_element()
        };

        let slider_row = |label: &'static str, badge: String, slider: &Entity<SliderState>| {
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(fpx(12.0))
                                .text_color(pal.text2)
                                .child(label),
                        )
                        .child(
                            div()
                                .px(spx(7.0))
                                .py(px(1.5))
                                .rounded(px(6.0))
                                .bg(pal.surface2)
                                .border_1()
                                .border_color(pal.border)
                                .text_size(fpx(11.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(pal.text)
                                .child(badge),
                        ),
                )
                .child(Slider::new(slider).horizontal())
        };

        let mut card = div()
            .p(spx(12.0))
            .rounded(px(12.0))
            .bg(pal.surface)
            .border_1()
            .border_color(pal.border)
            .flex()
            .flex_col()
            .gap(spx(10.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(spx(8.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(spx(8.0))
                            .min_w_0()
                            .child(icon(IconKind::Image, 15.0, pal.accent_fg))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(1.0))
                                    .min_w_0()
                                    .child(
                                        div()
                                            .text_size(fpx(13.0))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(pal.text)
                                            .child(t(lang, "Ảnh nền ứng dụng", "App wallpaper")),
                                    )
                                    .child(
                                        div()
                                            .text_size(fpx(11.0))
                                            .text_color(pal.muted)
                                            .child(t(
                                                lang,
                                                "Phủ toàn bộ giao diện (PNG, JPG, WebP)",
                                                "Full-app background (PNG, JPG, WebP)",
                                            )),
                                    ),
                            ),
                    )
                    .child(header_actions),
            )
            .child(preview_box);

        if has_wp {
            card = card
                .child(slider_row(
                    t(lang, "Độ mờ / Hiển thị ảnh nền", "Wallpaper opacity"),
                    format!("{display_op}%"),
                    &self.wp_opacity_slider,
                ))
                .child(slider_row(
                    t(lang, "Độ blur", "Blur radius"),
                    format!("{display_blur} px"),
                    &self.wp_blur_slider,
                ))
                .child(slider_row(
                    t(lang, "Nhiễu hạt (Film grain)", "Film grain"),
                    format!("{display_grain}%"),
                    &self.wp_grain_slider,
                ));
            if !is_default_fx {
                card = card.child(
                    div()
                        .flex()
                        .justify_end()
                        .child(
                            div()
                                .id("set-wp-reset-fx")
                                .px(spx(9.0))
                                .py(spx(4.0))
                                .rounded(px(7.0))
                                .bg(pal.surface2)
                                .border_1()
                                .border_color(pal.border)
                                .text_size(fpx(11.5))
                                .text_color(pal.text2)
                                .cursor_pointer()
                                .hover(move |s| s.bg(pal.surface3).text_color(pal.text))
                                .on_click(move |_, window, cx| {
                                    let op = window_state::WALLPAPER_OPACITY_DEFAULT;
                                    let bl = window_state::WALLPAPER_BLUR_DEFAULT;
                                    let gr = window_state::WALLPAPER_GRAIN_DEFAULT;
                                    apply_shell_patch(
                                        &st_reset,
                                        json!({
                                            "wallpaper_opacity": op,
                                            "wallpaper_blur": bl,
                                            "wallpaper_grain": gr,
                                        }),
                                        Some(window),
                                        cx,
                                    );
                                    sl_op_rst.update(cx, |st, cx| st.set_value(op as f32, window, cx));
                                    sl_blur_rst.update(cx, |st, cx| st.set_value(bl as f32, window, cx));
                                    sl_grain_rst.update(cx, |st, cx| st.set_value(gr as f32, window, cx));
                                    crate::app::reload_wallpaper_now(st_reset.clone(), cx);
                                })
                                .child(t(lang, "Mặc định hiệu ứng", "Reset effects")),
                        ),
                );
            }
        }

        card.into_any_element()
    }

    // -----------------------------------------------------------------------
    // Tab 1: Chung (General)
    // -----------------------------------------------------------------------

    fn render_general_tab(
        &self,
        lang: Lang,
        cfg: &window_state::ShellSettings,
        wallpaper_image: Option<Arc<RenderImage>>,
        wallpaper_loading: bool,
        pal: Palette,
    ) -> AnyElement {
        let cur_lang = lang.code();
        let cur_theme = cfg.theme.clone();
        let saved_scale_pct = cfg.font_scale_pct();
        let display_scale_pct = self.preview_scale_pct.unwrap_or(saved_scale_pct);
        let preview_msg_px = msg_font_px_for_pct(display_scale_pct);

        let st_th_dark = self.store.clone();
        let st_th_light = self.store.clone();
        let st_th_sys = self.store.clone();
        let st_lang_vi = self.store.clone();
        let st_lang_en = self.store.clone();
        let st_enter = self.store.clone();
        let st_noti = self.store.clone();
        let st_preview = self.store.clone();
        let st_focus = self.store.clone();

        div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(section_title(
                t(lang, "Giao diện & hiển thị", "Appearance & display"),
                pal,
            ))
            // 1. Ngôn ngữ giao diện (Tiếng Việt / English)
            .child(inline_seg_card(
                IconKind::Globe,
                t(lang, "Ngôn ngữ", "Language"),
                pal,
                vec![
                    seg_btn(
                        "set-lang-vi",
                        None,
                        "Tiếng Việt",
                        cur_lang == "vi",
                        pal,
                        move |window, cx| {
                            apply_shell_patch(
                                &st_lang_vi,
                                json!({ "lang": "vi" }),
                                Some(window),
                                cx,
                            );
                        },
                    ),
                    seg_btn(
                        "set-lang-en",
                        None,
                        "English",
                        cur_lang == "en",
                        pal,
                        move |window, cx| {
                            apply_shell_patch(
                                &st_lang_en,
                                json!({ "lang": "en" }),
                                Some(window),
                                cx,
                            );
                        },
                    ),
                ],
            ))
            // 2. Giao diện (Tối / Sáng / Hệ thống) kèm icon Moon / Sun / Monitor
            .child(inline_seg_card(
                if cur_theme == "light" {
                    IconKind::Sun
                } else if cur_theme == "system" {
                    IconKind::Monitor
                } else {
                    IconKind::Moon
                },
                t(lang, "Giao diện", "Theme"),
                pal,
                vec![
                    seg_btn(
                        "set-theme-dark",
                        Some(IconKind::Moon),
                        t(lang, "Tối", "Dark"),
                        cur_theme == "dark",
                        pal,
                        move |window, cx| {
                            apply_shell_patch(
                                &st_th_dark,
                                json!({ "theme": "dark" }),
                                Some(window),
                                cx,
                            );
                        },
                    ),
                    seg_btn(
                        "set-theme-light",
                        Some(IconKind::Sun),
                        t(lang, "Sáng", "Light"),
                        cur_theme == "light",
                        pal,
                        move |window, cx| {
                            apply_shell_patch(
                                &st_th_light,
                                json!({ "theme": "light" }),
                                Some(window),
                                cx,
                            );
                        },
                    ),
                    seg_btn(
                        "set-theme-system",
                        Some(IconKind::Monitor),
                        t(lang, "Hệ thống", "System"),
                        cur_theme == "system",
                        pal,
                        move |window, cx| {
                            apply_shell_patch(
                                &st_th_sys,
                                json!({ "theme": "system" }),
                                Some(window),
                                cx,
                            );
                        },
                    ),
                ],
            ))
            // 3. Tỉ lệ cỡ chữ ứng dụng & tin nhắn (% Scale cho màn hình độ phân giải cao)
            .child(self.render_font_scale_card(
                lang,
                display_scale_pct,
                saved_scale_pct,
                preview_msg_px,
                pal,
            ))
            // 4. Ảnh nền toàn bộ ứng dụng (Opacity + Blur + Film Grain)
            .child(self.render_wallpaper_card(
                lang,
                cfg,
                wallpaper_image,
                wallpaper_loading,
                pal,
            ))
            .child(
                div()
                    .mt(px(4.0))
                    .child(section_title(
                        t(lang, "Soạn thảo & thông báo", "Messaging & notifications"),
                        pal,
                    )),
            )
            .child(toggle_row(
                "set-send-enter",
                IconKind::Send,
                t(lang, "Nhấn Enter để gửi tin nhắn", "Press Enter to send"),
                if cfg.send_on_enter {
                    t(
                        lang,
                        "Enter gửi · Shift+Enter xuống dòng",
                        "Enter sends · Shift+Enter new line",
                    )
                } else {
                    t(
                        lang,
                        "Ctrl+Enter gửi · Enter xuống dòng",
                        "Ctrl+Enter sends · Enter new line",
                    )
                },
                cfg.send_on_enter,
                false,
                pal,
                move |v, window, cx| {
                    apply_shell_patch(&st_enter, json!({ "send_on_enter": v }), Some(window), cx);
                },
            ))
            .child(toggle_row(
                "set-notifications",
                IconKind::Bell,
                t(lang, "Thông báo desktop", "Desktop notifications"),
                t(
                    lang,
                    "Hiển thị thông báo hệ thống khi có tin nhắn mới",
                    "Show system notifications for incoming messages",
                ),
                cfg.notifications,
                false,
                pal,
                move |v, window, cx| {
                    apply_shell_patch(&st_noti, json!({ "notifications": v }), Some(window), cx);
                },
            ))
            .child(toggle_row(
                "set-notify-hide",
                IconKind::EyeOff,
                t(lang, "Ẩn nội dung trên thông báo", "Hide message preview"),
                t(
                    lang,
                    "Chỉ hiện tên người gửi để bảo mật màn hình",
                    "Show sender name only for screen privacy",
                ),
                cfg.notify_hide_preview,
                !cfg.notifications,
                pal,
                move |v, window, cx| {
                    apply_shell_patch(
                        &st_preview,
                        json!({ "notify_hide_preview": v }),
                        Some(window),
                        cx,
                    );
                },
            ))
            .child(toggle_row(
                "set-notify-focus",
                IconKind::Chat,
                t(
                    lang,
                    "Thông báo cả khi đang mở cửa sổ",
                    "Notify while window is focused",
                ),
                t(
                    lang,
                    "Vẫn bắn thông báo khi Zalo đang hiện phía trước",
                    "Send alerts even when Zalo is in foreground",
                ),
                cfg.notify_when_focused,
                !cfg.notifications,
                pal,
                move |v, window, cx| {
                    apply_shell_patch(
                        &st_focus,
                        json!({ "notify_when_focused": v }),
                        Some(window),
                        cx,
                    );
                },
            ))
            .child(section_title(
                t(lang, "Tải xuống & lưu trữ", "Downloads & storage"),
                pal,
            ))
            .child({
                let eff_dir = window_state::effective_download_dir();
                let eff_str = eff_dir.to_string_lossy().to_string();
                let is_custom = !cfg.download_dir.trim().is_empty();
                let st_pick = self.store.clone();
                let st_rst = self.store.clone();
                let st_stor = self.store.clone();
                let title_pick = t(
                    lang,
                    "Chọn thư mục tải xuống mặc định",
                    "Choose default download folder",
                )
                .to_string();
                div()
                    .w_full()
                    .px(px(12.0))
                    .py(px(10.0))
                    .rounded(px(11.0))
                    .bg(pal.surface2)
                    .border_1()
                    .border_color(pal.border)
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .child(icon(IconKind::Folder, 16.0, pal.accent_fg))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_size(fpx(12.5))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(pal.text)
                                    .child(t(
                                        lang,
                                        "Thư mục tải xuống mặc định",
                                        "Default download folder",
                                    )),
                            )
                            .child(
                                div()
                                    .text_size(fpx(11.0))
                                    .text_color(pal.muted)
                                    .truncate()
                                    .child(eff_str),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .flex_shrink_0()
                            .child(
                                div()
                                    .id("set-dl-pick")
                                    .px(px(9.0))
                                    .py(px(5.0))
                                    .rounded(px(7.0))
                                    .bg(hexa(0x0b7cff, if pal.is_dark { 0.14 } else { 0.08 }))
                                    .border_1()
                                    .border_color(hexa(0x0b7cff, 0.24))
                                    .flex()
                                    .items_center()
                                    .gap(px(5.0))
                                    .text_size(fpx(11.5))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(pal.accent_fg)
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(hexa(0x0b7cff, if pal.is_dark { 0.22 } else { 0.14 })))
                                    .on_click(move |_, _, cx| {
                                        cx.stop_propagation();
                                        let st = st_pick.clone();
                                        let title = title_pick.clone();
                                        let init = eff_dir.clone();
                                        cx.spawn(async move |cx: &mut AsyncApp| {
                                            let picked = crate::app::spawn_bg(async move {
                                                crate::app::pick_folder_native(&title, Some(&init))
                                                    .await
                                            })
                                            .await
                                            .ok()
                                            .flatten();
                                            if let Some(dir) = picked {
                                                let _ = cx.update(|cx| {
                                                    apply_shell_patch(
                                                        &st,
                                                        json!({ "download_dir": dir }),
                                                        None,
                                                        cx,
                                                    );
                                                });
                                            }
                                        })
                                        .detach();
                                    })
                                    .child(icon(IconKind::Folder, 12.5, pal.accent_fg))
                                    .child(t(lang, "Chọn thư mục", "Choose")),
                            )
                            .when(is_custom, |el| {
                                el.child(
                                    div()
                                        .id("set-dl-reset")
                                        .px(px(8.0))
                                        .py(px(5.0))
                                        .rounded(px(7.0))
                                        .bg(pal.surface)
                                        .border_1()
                                        .border_color(pal.border)
                                        .flex()
                                        .items_center()
                                        .gap(px(4.0))
                                        .text_size(fpx(11.5))
                                        .text_color(pal.muted)
                                        .cursor_pointer()
                                        .hover(move |s| s.bg(pal.surface3))
                                        .on_click(move |_, window, cx| {
                                            cx.stop_propagation();
                                            apply_shell_patch(
                                                &st_rst,
                                                json!({ "download_dir": "" }),
                                                Some(window),
                                                cx,
                                            );
                                        })
                                        .child(icon(IconKind::Refresh, 11.5, pal.muted))
                                        .child(t(lang, "Mặc định", "Reset")),
                                )
                            })
                            .child({
                                let pie_fg = if pal.is_dark { hex(0xa78bfa) } else { hex(0x6d28d9) };
                                div()
                                    .id("set-open-storage")
                                    .px(px(9.0))
                                    .py(px(5.0))
                                    .rounded(px(7.0))
                                    .bg(hexa(0x8b5cf6, if pal.is_dark { 0.16 } else { 0.09 }))
                                    .border_1()
                                    .border_color(hexa(0x8b5cf6, 0.26))
                                    .flex()
                                    .items_center()
                                    .gap(px(5.0))
                                    .text_size(fpx(11.5))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(pie_fg)
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(hexa(0x8b5cf6, if pal.is_dark { 0.24 } else { 0.16 })))
                                    .on_click(move |_, _, cx| {
                                        cx.stop_propagation();
                                        st_stor.update(cx, |s, cx| {
                                            s.settings_open = false;
                                            s.storage_modal_open = true;
                                            cx.notify();
                                        });
                                    })
                                    .child(icon(IconKind::PieChart, 12.5, pie_fg))
                                    .child(t(lang, "Dung lượng", "Storage"))
                            }),
                    )
            })
            .into_any_element()
    }

    // -----------------------------------------------------------------------
    // Tab 2: Riêng tư (Privacy)
    // -----------------------------------------------------------------------

    fn render_privacy_tab(
        &self,
        lang: Lang,
        cfg: &window_state::ShellSettings,
        _hidden_pin_count: usize,
        pal: Palette,
        _cx: &mut Context<Self>,
    ) -> AnyElement {
        let count = cfg.privacy_count();
        let status_text = if count > 0 {
            if lang.is_en() {
                format!("{count}/3 privacy shields active across all conversations")
            } else {
                format!("Đang bật {count}/3 lớp bảo vệ riêng tư trên toàn bộ cuộc trò chuyện")
            }
        } else {
            t(
                lang,
                "Chế độ mặc định — các trạng thái Đang nhập / Đã nhận / Đã xem được gửi bình thường",
                "Default mode — Typing / Delivered / Seen statuses are sent normally",
            )
            .to_string()
        };

        let st_typing = self.store.clone();
        let st_deliv = self.store.clone();
        let st_seen = self.store.clone();

        div()
            .flex()
            .flex_col()
            .gap(px(9.0))
            .child(section_title(
                t(
                    lang,
                    "Lớp bảo vệ trạng thái hoạt động",
                    "Activity privacy shields",
                ),
                pal,
            ))
            .child(toggle_row(
                "set-hide-typing",
                IconKind::Chat,
                t(lang, "Ẩn trạng thái đang soạn tin", "Hide typing indicator"),
                t(
                    lang,
                    "Người bên kia sẽ không thấy hiệu ứng \"Đang nhập…\" khi bạn gõ phím",
                    "Others won't see \"Typing…\" while you compose a message",
                ),
                cfg.hide_typing,
                false,
                pal,
                move |v, window, cx| {
                    apply_shell_patch(&st_typing, json!({ "hide_typing": v }), Some(window), cx);
                },
            ))
            .child(toggle_row(
                "set-hide-delivered",
                IconKind::Check,
                t(lang, "Ẩn trạng thái đã nhận tin", "Hide delivered receipts"),
                t(
                    lang,
                    "Chặn gửi tín hiệu \"Đã nhận\" tự động về máy của người gửi",
                    "Block automatic \"Delivered\" receipts from being sent",
                ),
                cfg.hide_delivered,
                false,
                pal,
                move |v, window, cx| {
                    apply_shell_patch(
                        &st_deliv,
                        json!({ "hide_delivered": v }),
                        Some(window),
                        cx,
                    );
                },
            ))
            .child(toggle_row(
                "set-hide-seen",
                IconKind::EyeOff,
                t(lang, "Ẩn trạng thái đã xem", "Hide read receipts"),
                t(
                    lang,
                    "Đọc tin nhắn thoải mái mà không hiển thị \"Đã xem\" cho đối phương",
                    "Read messages freely without sending \"Seen\" receipts",
                ),
                cfg.hide_seen,
                false,
                pal,
                move |v, window, cx| {
                    apply_shell_patch(&st_seen, json!({ "hide_seen": v }), Some(window), cx);
                },
            ))
            // Info note (matches .za-info-note)
            .child(
                div()
                    .w_full()
                    .overflow_hidden()
                    .px(px(12.0))
                    .py(px(9.0))
                    .rounded(px(10.0))
                    .bg(hexa(0x0b7cff, if pal.is_dark { 0.07 } else { 0.06 }))
                    .border_1()
                    .border_color(hexa(0x3f9bff, 0.20))
                    .flex()
                    .items_start()
                    .gap(px(8.0))
                    .child(
                        div()
                            .mt(px(1.0))
                            .flex_shrink_0()
                            .child(icon(IconKind::Info, 15.0, pal.accent_fg)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .whitespace_normal()
                            .text_size(fpx(11.5))
                            .text_color(pal.text2)
                            .child(t(
                                lang,
                                "Các tuỳ chọn này chỉ áp dụng cho Zalo trên máy tính, không đổi cài đặt Zalo điện thoại.",
                                "These shields apply locally inside Zalo on desktop without modifying your Zalo mobile settings.",
                            )),
                    ),
            )
            // Privacy status strip (matches .za-status-strip)
            .child(
                div()
                    .w_full()
                    .overflow_hidden()
                    .px(px(13.0))
                    .py(px(10.0))
                    .rounded(px(11.0))
                    .bg(if count > 0 {
                        hexa(0x22c55e, if pal.is_dark { 0.11 } else { 0.10 })
                    } else {
                        pal.surface
                    })
                    .border_1()
                    .border_color(if count > 0 {
                        hexa(0x22c55e, 0.30)
                    } else {
                        pal.border
                    })
                    .flex()
                    .items_center()
                    .gap(px(9.0))
                    .child(
                        div()
                            .size(px(8.0))
                            .rounded_full()
                            .bg(if count > 0 { pal.green } else { pal.faint })
                            .flex_shrink_0(),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .whitespace_normal()
                            .text_size(fpx(12.0))
                            .text_color(if count > 0 { pal.green } else { pal.muted })
                            .child(status_text),
                    ),
            )
            .into_any_element()
    }

    // -----------------------------------------------------------------------
    // Tab 3: Âm thanh (Sound)
    // -----------------------------------------------------------------------

    fn render_sound_tab(
        &self,
        lang: Lang,
        cfg: &window_state::ShellSettings,
        pal: Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let dir = sound::sounds_dir();
        let entries = sound::list_dir_names(&dir);
        let mut ringtones = sound::list_by_prefix(&entries, "ringtone-");
        ringtones.insert(
            0,
            sound::SoundItem {
                file: String::new(),
                name: t(lang, "Mặc định (Marimba)", "Default (Marimba)").into(),
            },
        );
        let mut notis: Vec<sound::SoundItem> = sound::list_by_prefix(&entries, "noti-")
            .into_iter()
            .filter(|i| i.file != sound::PLACEHOLDER_FILE)
            .collect();
        if notis.is_empty() {
            notis.push(sound::SoundItem {
                file: sound::PLACEHOLDER_FILE.to_string(),
                name: t(lang, "Mặc định (Ding)", "Default (Ding)").into(),
            });
        }
        let ring_count = ringtones.len();
        let noti_count = notis.len();
        let sub = self.sound_sub;
        let list = if sub == 0 { ringtones } else { notis };
        let current_file = if sub == 0 {
            cfg.ringtone.clone()
        } else {
            cfg.noti_sound.clone()
        };

        let on_sub0 = cx.listener(|this, _, _, cx| {
            sound::stop_preview();
            this.playing_file = None;
            this.sound_sub = 0;
            cx.notify();
        });
        let on_sub1 = cx.listener(|this, _, _, cx| {
            sound::stop_preview();
            this.playing_file = None;
            this.sound_sub = 1;
            cx.notify();
        });

        let mut list_col = div().w_full().flex().flex_col().gap(px(6.0));
        for (idx, item) in list.into_iter().enumerate() {
            let is_selected = current_file == item.file;
            let preview_file = if item.file.is_empty() {
                "ringtone-marimba.mp3".to_string()
            } else {
                item.file.clone()
            };
            let preview_key = format!("{sub}:{preview_file}");
            let is_playing = self.playing_file.as_deref() == Some(preview_key.as_str());
            let path = dir.join(&preview_file);
            let file_val = item.file.clone();
            let key_name = if sub == 0 { "ringtone" } else { "noti_sound" };
            let st_pick = self.store.clone();

            let on_play = cx.listener(move |this, _, _, cx| {
                this.toggle_sound_preview(preview_key.clone(), path.clone(), cx);
            });

            let (row_bg, row_border) = if is_playing {
                (pal.accent_soft, hexa(0x3f9bff, 0.45))
            } else if is_selected {
                (
                    hexa(0x22c55e, if pal.is_dark { 0.08 } else { 0.06 }),
                    hexa(0x22c55e, 0.34),
                )
            } else {
                (pal.surface, pal.border)
            };

            let right_el: AnyElement = if is_selected {
                div()
                    .px(px(10.0))
                    .py(px(4.0))
                    .rounded_full()
                    .bg(hexa(0x22c55e, if pal.is_dark { 0.16 } else { 0.12 }))
                    .border_1()
                    .border_color(hexa(0x22c55e, 0.34))
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .text_size(fpx(11.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(pal.green)
                    .child(icon(IconKind::Check, 11.5, pal.green))
                    .child(t(lang, "Đang dùng", "In use"))
                    .into_any_element()
            } else {
                div()
                    .id(ElementId::Name(SharedString::from(format!(
                        "set-snd-pick-{sub}-{idx}"
                    ))))
                    .px(px(12.0))
                    .py(px(4.0))
                    .rounded_full()
                    .bg(pal.surface2)
                    .border_1()
                    .border_color(pal.border)
                    .text_size(fpx(11.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(pal.text2)
                    .cursor_pointer()
                    .hover(move |s| s.bg(pal.accent_soft).text_color(pal.accent_fg))
                    .on_click(move |_, window, cx| {
                        cx.stop_propagation();
                        apply_shell_patch(
                            &st_pick,
                            json!({ key_name: &file_val }),
                            Some(window),
                            cx,
                        );
                    })
                    .child(t(lang, "Chọn", "Select"))
                    .into_any_element()
            };

            let mut row = div()
                .w_full()
                .px(px(11.0))
                .py(px(8.0))
                .rounded(px(11.0))
                .bg(row_bg)
                .border_1()
                .border_color(row_border)
                .flex()
                .items_center()
                .gap(px(10.0))
                .child(
                    div()
                        .id(ElementId::Name(SharedString::from(format!(
                            "set-snd-play-{sub}-{idx}"
                        ))))
                        .size(px(28.0))
                        .rounded_full()
                        .bg(if is_playing { pal.accent } else { pal.surface2 })
                        .border_1()
                        .border_color(if is_playing { pal.accent2 } else { pal.border })
                        .flex()
                        .items_center()
                        .justify_center()
                        .flex_shrink_0()
                        .cursor_pointer()
                        .hover(move |s| {
                            s.bg(if is_playing {
                                pal.accent2
                            } else {
                                pal.accent_soft
                            })
                        })
                        .on_click(on_play)
                        .child(icon(
                            if is_playing {
                                IconKind::Pause
                            } else {
                                IconKind::Play
                            },
                            12.0,
                            if is_playing {
                                pal.accent_ink
                            } else {
                                pal.text2
                            },
                        )),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .text_size(fpx(13.0))
                        .font_weight(if is_selected {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::MEDIUM
                        })
                        .text_color(pal.text)
                        .truncate()
                        .child(item.name),
                );

            if is_playing {
                row = row.child(
                    div()
                        .flex()
                        .items_end()
                        .gap(px(2.0))
                        .h(px(14.0))
                        .px(px(3.0))
                        .child(div().w(px(3.0)).h(px(7.0)).rounded(px(2.0)).bg(pal.accent2))
                        .child(div().w(px(3.0)).h(px(14.0)).rounded(px(2.0)).bg(pal.accent2))
                        .child(div().w(px(3.0)).h(px(10.0)).rounded(px(2.0)).bg(pal.accent2))
                        .child(div().w(px(3.0)).h(px(12.0)).rounded(px(2.0)).bg(pal.accent2)),
                );
            }

            list_col = list_col.child(row.child(right_el));
        }

        let st_sound_master = self.store.clone();
        div()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(toggle_row(
                "set-sound-master",
                IconKind::Volume,
                t(
                    lang,
                    "Bật âm báo tin nhắn & nhạc chuông cuộc gọi",
                    "Enable message alerts & call ringtones",
                ),
                t(
                    lang,
                    "Phát âm thanh khi có tin nhắn mới hoặc cuộc gọi đến",
                    "Play audio for incoming messages and calls",
                ),
                cfg.sound,
                false,
                pal,
                move |v, window, cx| {
                    apply_shell_patch(&st_sound_master, json!({ "sound": v }), Some(window), cx);
                },
            ))
            // 2 sub-tabs: Nhạc chuông / Thông báo
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .id("set-snd-sub-ring")
                            .flex_1()
                            .px(px(10.0))
                            .py(px(8.0))
                            .rounded(px(10.0))
                            .bg(if sub == 0 { pal.accent_soft } else { pal.surface })
                            .border_1()
                            .border_color(if sub == 0 {
                                hexa(0x3f9bff, 0.45)
                            } else {
                                pal.border
                            })
                            .flex()
                            .items_center()
                            .justify_center()
                            .gap(px(6.0))
                            .cursor_pointer()
                            .hover(move |s| {
                                if sub == 0 {
                                    s
                                } else {
                                    s.bg(pal.surface2)
                                }
                            })
                            .on_click(on_sub0)
                            .child(icon(
                                IconKind::Phone,
                                14.0,
                                if sub == 0 { pal.accent_fg } else { pal.muted },
                            ))
                            .child(
                                div()
                                    .text_size(fpx(12.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(if sub == 0 { pal.accent_fg } else { pal.text2 })
                                    .child(t(lang, "Nhạc chuông", "Ringtones")),
                            )
                            .child(pill_badge(
                                ring_count.to_string(),
                                if sub == 0 {
                                    hexa(0x0b7cff, 0.22)
                                } else {
                                    pal.surface3
                                },
                                if sub == 0 { pal.accent_fg } else { pal.muted },
                            )),
                    )
                    .child(
                        div()
                            .id("set-snd-sub-noti")
                            .flex_1()
                            .px(px(10.0))
                            .py(px(8.0))
                            .rounded(px(10.0))
                            .bg(if sub == 1 { pal.accent_soft } else { pal.surface })
                            .border_1()
                            .border_color(if sub == 1 {
                                hexa(0x3f9bff, 0.45)
                            } else {
                                pal.border
                            })
                            .flex()
                            .items_center()
                            .justify_center()
                            .gap(px(6.0))
                            .cursor_pointer()
                            .hover(move |s| {
                                if sub == 1 {
                                    s
                                } else {
                                    s.bg(pal.surface2)
                                }
                            })
                            .on_click(on_sub1)
                            .child(icon(
                                IconKind::Bell,
                                14.0,
                                if sub == 1 { pal.accent_fg } else { pal.muted },
                            ))
                            .child(
                                div()
                                    .text_size(fpx(12.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(if sub == 1 { pal.accent_fg } else { pal.text2 })
                                    .child(t(lang, "Thông báo", "Notifications")),
                            )
                            .child(pill_badge(
                                noti_count.to_string(),
                                if sub == 1 {
                                    hexa(0x0b7cff, 0.22)
                                } else {
                                    pal.surface3
                                },
                                if sub == 1 { pal.accent_fg } else { pal.muted },
                            )),
                    ),
            )
            .child(list_col)
            .into_any_element()
    }

    // -----------------------------------------------------------------------
    // Tab 4: Phản hồi nhanh (Quick reply)
    // -----------------------------------------------------------------------

    fn render_quick_reply_tab(
        &self,
        lang: Lang,
        cfg: &window_state::ShellSettings,
        pal: Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let replies = cfg.quick_replies.clone();
        let count = replies.len();
        let head_label = if lang.is_en() {
            format!("Quick reply templates ({count}/5) — click to edit")
        } else {
            format!("Câu trả lời mẫu ({count}/5) — nhấn để sửa")
        };

        let st_toggle = self.store.clone();
        let st_reset = self.store.clone();
        let on_add = cx.listener(|this, _, window, cx| {
            this.add_quick_reply(window, cx);
        });

        let mut list_col = div().w_full().flex().flex_col().gap(px(7.0));
        if replies.is_empty() {
            list_col = list_col.child(
                div()
                    .w_full()
                    .p(px(12.0))
                    .rounded(px(11.0))
                    .bg(pal.surface)
                    .border_1()
                    .border_color(pal.border)
                    .text_size(fpx(12.0))
                    .text_color(pal.muted)
                    .child(t(
                        lang,
                        "Chưa có câu trả lời mẫu — thêm bên dưới hoặc bấm Khôi phục mẫu.",
                        "No quick replies yet — add one below or click Reset defaults.",
                    )),
            );
        } else {
            for (idx, item) in replies.iter().enumerate() {
                let is_editing = self.editing_qr_idx == Some(idx);
                let st_del = self.store.clone();

                let num_badge = div()
                    .size(px(22.0))
                    .rounded(px(7.0))
                    .bg(pal.surface3)
                    .flex()
                    .items_center()
                    .justify_center()
                    .flex_shrink_0()
                    .text_size(fpx(11.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(pal.muted)
                    .child(format!("{}", idx + 1));

                if is_editing {
                    let on_save = cx.listener(|this, _, window, cx| {
                        this.commit_edit_quick_reply(window, cx);
                    });
                    let on_cancel = cx.listener(|this, _, _, cx| {
                        this.cancel_edit_quick_reply(cx);
                    });
                    list_col = list_col.child(
                        div()
                            .w_full()
                            .px(px(10.0))
                            .py(px(6.0))
                            .rounded(px(11.0))
                            .bg(pal.accent_soft)
                            .border_1()
                            .border_color(hexa(0x3f9bff, 0.55))
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(num_badge)
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(Input::new(&self.qr_edit_input).small().w_full()),
                            )
                            .child(
                                div()
                                    .id(ElementId::Name(SharedString::from(format!(
                                        "set-qr-save-{idx}"
                                    ))))
                                    .size(px(28.0))
                                    .rounded(px(7.0))
                                    .bg(pal.accent)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(pal.accent2))
                                    .on_click(on_save)
                                    .child(icon(IconKind::Check, 14.0, pal.accent_ink)),
                            )
                            .child(
                                div()
                                    .id(ElementId::Name(SharedString::from(format!(
                                        "set-qr-cancel-{idx}"
                                    ))))
                                    .size(px(28.0))
                                    .rounded(px(7.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(pal.surface3))
                                    .on_click(on_cancel)
                                    .child(icon(IconKind::Close, 14.0, pal.muted)),
                            ),
                    );
                } else {
                    let cur_for_edit = item.clone();
                    let cur_for_btn = item.clone();
                    let on_start_edit_text = cx.listener(move |this, _, window, cx| {
                        this.start_edit_quick_reply(idx, cur_for_edit.clone(), window, cx);
                    });
                    let on_start_edit_btn = cx.listener(move |this, _, window, cx| {
                        this.start_edit_quick_reply(idx, cur_for_btn.clone(), window, cx);
                    });
                    let on_del = cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        if this.editing_qr_idx == Some(idx) {
                            this.editing_qr_idx = None;
                        }
                        let mut next = st_del.read(cx).shell_settings.quick_replies.clone();
                        if idx < next.len() {
                            next.remove(idx);
                            apply_shell_patch(
                                &st_del,
                                json!({ "quick_replies": next }),
                                Some(window),
                                cx,
                            );
                        }
                    });

                    list_col = list_col.child(
                        div()
                            .w_full()
                            .px(px(10.0))
                            .py(px(7.0))
                            .rounded(px(11.0))
                            .bg(pal.surface)
                            .border_1()
                            .border_color(pal.border)
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(num_badge)
                            .child(
                                div()
                                    .id(ElementId::Name(SharedString::from(format!(
                                        "set-qr-text-{idx}"
                                    ))))
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .px(px(6.0))
                                    .py(px(4.0))
                                    .rounded(px(7.0))
                                    .text_size(fpx(12.5))
                                    .text_color(pal.text)
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(pal.surface2))
                                    .on_click(on_start_edit_text)
                                    .child(item.clone()),
                            )
                            .child(
                                div()
                                    .id(ElementId::Name(SharedString::from(format!(
                                        "set-qr-edit-{idx}"
                                    ))))
                                    .size(px(28.0))
                                    .rounded(px(7.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(pal.accent_soft))
                                    .on_click(on_start_edit_btn)
                                    .child(icon(IconKind::Edit, 13.5, pal.accent_fg)),
                            )
                            .child(
                                div()
                                    .id(ElementId::Name(SharedString::from(format!(
                                        "set-qr-del-{idx}"
                                    ))))
                                    .size(px(28.0))
                                    .rounded(px(7.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(hexa(0xf05d67, 0.18)))
                                    .on_click(on_del)
                                    .child(icon(IconKind::Trash, 14.0, pal.danger)),
                            ),
                    );
                }
            }
        }

        div()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(toggle_row(
                "set-qr-enabled",
                IconKind::Sparkles,
                t(
                    lang,
                    "Phản hồi nhanh khi từ chối cuộc gọi",
                    "Quick reply when declining calls",
                ),
                t(
                    lang,
                    "Rê chuột vào nút Từ chối cuộc gọi đến (1-1) để chọn và gửi ngay",
                    "Hover over the Decline button on incoming 1-on-1 calls to send a quick reply",
                ),
                cfg.quick_reply_enabled,
                false,
                pal,
                move |v, window, cx| {
                    apply_shell_patch(
                        &st_toggle,
                        json!({ "quick_reply_enabled": v }),
                        Some(window),
                        cx,
                    );
                },
            ))
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        div()
                            .text_size(fpx(12.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(pal.text2)
                            .child(head_label),
                    )
                    .child(
                        div()
                            .id("set-qr-reset")
                            .px(px(8.0))
                            .py(px(4.0))
                            .rounded(px(7.0))
                            .flex()
                            .items_center()
                            .gap(px(5.0))
                            .text_size(fpx(12.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(pal.accent_fg)
                            .cursor_pointer()
                            .hover(move |s| s.bg(pal.accent_soft))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.editing_qr_idx = None;
                                apply_shell_patch(
                                    &st_reset,
                                    json!({ "quick_replies": window_state::default_quick_replies() }),
                                    Some(window),
                                    cx,
                                );
                            }))
                            .child(icon(IconKind::RotateCw, 12.5, pal.accent_fg))
                            .child(t(lang, "Khôi phục mẫu", "Reset defaults")),
                    ),
            )
            .child(list_col)
            .child(
                div()
                    .w_full()
                    .pt(px(8.0))
                    .border_t_1()
                    .border_color(pal.border)
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div().flex_1().child(
                            Input::new(&self.qr_input)
                                .small()
                                .disabled(count >= 5)
                                .w_full(),
                        ),
                    )
                    .child(
                        div()
                            .id("set-qr-add")
                            .px(px(13.0))
                            .py(px(6.0))
                            .rounded(px(8.0))
                            .bg(pal.accent)
                            .text_color(pal.accent_ink)
                            .text_size(fpx(12.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .when(count >= 5, |d| d.opacity(0.45))
                            .when(count < 5, |d| {
                                d.cursor_pointer()
                                    .hover(move |s| s.bg(pal.accent2))
                                    .on_click(on_add)
                            })
                            .child(t(lang, "Thêm", "Add")),
                    ),
            )
            .into_any_element()
    }

    // -----------------------------------------------------------------------
    // Tab 5: Hệ thống (System)
    // -----------------------------------------------------------------------

    fn render_system_tab(
        &self,
        lang: Lang,
        cfg: &window_state::ShellSettings,
        upd: &UpdateState,
        pal: Palette,
    ) -> AnyElement {
        let logo_el: AnyElement = if let Some(logo) = media_cache::zalux_logo() {
            div()
                .size(px(40.0))
                .rounded(px(10.0))
                .overflow_hidden()
                .flex_shrink_0()
                .child(
                    img(ImageSource::Render(logo))
                        .size(px(40.0))
                        .rounded(px(10.0))
                        .object_fit(ObjectFit::Cover),
                )
                .into_any_element()
        } else {
            div()
                .size(px(40.0))
                .rounded(px(10.0))
                .bg(pal.accent)
                .flex()
                .items_center()
                .justify_center()
                .flex_shrink_0()
                .child(icon(IconKind::Chat, 20.0, pal.accent_ink))
                .into_any_element()
        };

        let cur_ver = format!("v{}", updater::CURRENT_VERSION);
        let has_notice = upd.has_update_notice();
        let can_self_replace = upd.install_kind.can_self_replace();

        let (status_text, status_color, progress_ratio, notes_line, release_url_opt): (
            String,
            gpui::Hsla,
            Option<f32>,
            Option<String>,
            Option<String>,
        ) = match &upd.phase {
            UpdatePhase::Idle => (
                t(
                    lang,
                    "Sẵn sàng kiểm tra phiên bản mới",
                    "Ready to check for updates",
                )
                .to_string(),
                pal.muted,
                None,
                None,
                None,
            ),
            UpdatePhase::Checking => (
                t(
                    lang,
                    "Đang kiểm tra phiên bản mới…",
                    "Checking for updates…",
                )
                .to_string(),
                pal.muted,
                None,
                None,
                None,
            ),
            UpdatePhase::UpToDate => {
                let text = match upd.last_checked_hm.as_deref().filter(|s| !s.is_empty()) {
                    Some(hm) => {
                        if lang.is_en() {
                            format!("You're up to date · Checked at {hm}")
                        } else {
                            format!("Bạn đang dùng phiên bản mới nhất · {hm}")
                        }
                    }
                    None => t(
                        lang,
                        "Bạn đang dùng phiên bản mới nhất",
                        "You're on the latest version",
                    )
                    .to_string(),
                };
                (text, pal.green, None, None, None)
            }
            UpdatePhase::Available(rel) => {
                let text = if !can_self_replace || rel.asset_url.is_none() {
                    if lang.is_en() {
                        format!("v{} available · Install via package manager or release page", rel.version)
                    } else {
                        format!("Có bản mới v{} · Tải từ trang phát hành hoặc trình quản lý gói", rel.version)
                    }
                } else if lang.is_en() {
                    format!("Version v{} is available", rel.version)
                } else {
                    format!("Có phiên bản mới v{}", rel.version)
                };
                let notes = if rel.notes.trim().is_empty() {
                    None
                } else {
                    Some(rel.notes.clone())
                };
                (
                    text,
                    pal.accent_fg,
                    None,
                    notes,
                    Some(rel.release_url.clone()),
                )
            }
            UpdatePhase::Downloading {
                release,
                downloaded,
                total,
            } => {
                let (pct, ratio, meta) = if *total > 0 {
                    let r = (*downloaded as f64 / *total as f64).clamp(0.0, 1.0);
                    let p = (r * 100.0).round() as u32;
                    (
                        p,
                        r as f32,
                        format!(
                            "{} / {}",
                            updater::format_mb(*downloaded),
                            updater::format_mb(*total)
                        ),
                    )
                } else {
                    (0, 0.15, updater::format_mb(*downloaded))
                };
                let text = if *total > 0 {
                    if lang.is_en() {
                        format!("Downloading v{}… {pct}% ({meta})", release.version)
                    } else {
                        format!("Đang tải v{}… {pct}% ({meta})", release.version)
                    }
                } else if lang.is_en() {
                    format!("Downloading v{}… {meta}", release.version)
                } else {
                    format!("Đang tải v{}… {meta}", release.version)
                };
                (text, pal.accent_fg, Some(ratio), None, None)
            }
            UpdatePhase::ReadyToRestart { release, .. } => {
                let text = if lang.is_en() {
                    format!("v{} downloaded — restart to apply", release.version)
                } else {
                    format!("Đã tải xong v{} — khởi động lại để áp dụng", release.version)
                };
                (text, pal.green, Some(1.0), None, None)
            }
            UpdatePhase::Applying(release) => {
                let text = if lang.is_en() {
                    format!("Applying v{}…", release.version)
                } else {
                    format!("Đang áp dụng v{}…", release.version)
                };
                (text, pal.accent_fg, Some(1.0), None, None)
            }
            UpdatePhase::Error(err) => (err.clone(), pal.danger, None, None, None),
        };

        let st_check = self.store.clone();
        let st_dl = self.store.clone();
        let st_apply = self.store.clone();

        let action_el: AnyElement = match &upd.phase {
            UpdatePhase::Checking => div()
                .px(px(11.0))
                .py(px(7.0))
                .rounded(px(9.0))
                .bg(pal.surface2)
                .border_1()
                .border_color(pal.border)
                .text_size(fpx(12.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(pal.muted)
                .whitespace_nowrap()
                .flex_shrink_0()
                .child(t(lang, "Đang kiểm tra…", "Checking…"))
                .into_any_element(),
            UpdatePhase::Downloading { .. } => div()
                .px(px(11.0))
                .py(px(7.0))
                .rounded(px(9.0))
                .bg(pal.accent_soft)
                .border_1()
                .border_color(hexa(0x3f9bff, 0.30))
                .text_size(fpx(12.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(pal.accent_fg)
                .whitespace_nowrap()
                .flex_shrink_0()
                .child(t(lang, "Đang tải…", "Downloading…"))
                .into_any_element(),
            UpdatePhase::Applying(_) => div()
                .px(px(11.0))
                .py(px(7.0))
                .rounded(px(9.0))
                .bg(pal.accent_soft)
                .text_size(fpx(12.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(pal.accent_fg)
                .whitespace_nowrap()
                .flex_shrink_0()
                .child(t(lang, "Đang cài…", "Applying…"))
                .into_any_element(),
            UpdatePhase::Available(rel) => {
                let direct = can_self_replace && rel.asset_url.is_some();
                let btn_label = if direct {
                    t(lang, "Cập nhật", "Update")
                } else {
                    t(lang, "Tải về", "Download")
                };
                let btn_icon = if direct {
                    IconKind::Download
                } else {
                    IconKind::ExternalLink
                };
                div()
                    .id("set-sys-update-go")
                    .px(px(12.0))
                    .py(px(7.0))
                    .rounded(px(9.0))
                    .bg(pal.accent)
                    .text_color(pal.accent_ink)
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .text_size(fpx(12.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .whitespace_nowrap()
                    .flex_shrink_0()
                    .cursor_pointer()
                    .hover(move |s| s.bg(pal.accent2))
                    .active(move |s| s.opacity(0.86))
                    .on_click(move |_, _, cx| {
                        cx.stop_propagation();
                        updater_actions::start_download_update(st_dl.clone(), cx);
                    })
                    .child(icon(btn_icon, 13.5, pal.accent_ink))
                    .child(btn_label)
                    .into_any_element()
            }
            UpdatePhase::ReadyToRestart { .. } => div()
                .id("set-sys-update-restart")
                .px(px(12.0))
                .py(px(7.0))
                .rounded(px(9.0))
                .bg(pal.green)
                .text_color(hex(0xffffff))
                .flex()
                .items_center()
                .gap(px(6.0))
                .text_size(fpx(12.0))
                .font_weight(FontWeight::SEMIBOLD)
                .whitespace_nowrap()
                .flex_shrink_0()
                .cursor_pointer()
                .hover(move |s| s.opacity(0.92))
                .active(move |s| s.opacity(0.84))
                .on_click(move |_, _, cx| {
                    cx.stop_propagation();
                    updater_actions::apply_staged_update_and_restart(st_apply.clone(), cx);
                })
                .child(icon(IconKind::RotateCw, 13.5, hex(0xffffff)))
                .child(t(lang, "Khởi động lại", "Restart"))
                .into_any_element(),
            UpdatePhase::Idle | UpdatePhase::UpToDate | UpdatePhase::Error(_) => {
                let label = if matches!(upd.phase, UpdatePhase::Error(_)) {
                    t(lang, "Thử lại", "Retry")
                } else {
                    t(lang, "Kiểm tra", "Check")
                };
                div()
                    .id("set-sys-update-check")
                    .px(px(11.0))
                    .py(px(7.0))
                    .rounded(px(9.0))
                    .bg(pal.surface2)
                    .border_1()
                    .border_color(pal.border_strong)
                    .text_color(pal.text)
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .text_size(fpx(12.0))
                    .font_weight(FontWeight::MEDIUM)
                    .whitespace_nowrap()
                    .flex_shrink_0()
                    .cursor_pointer()
                    .hover(move |s| s.bg(pal.surface3))
                    .active(move |s| s.opacity(0.84))
                    .on_click(move |_, _, cx| {
                        cx.stop_propagation();
                        updater_actions::check_for_updates_now(st_check.clone(), true, cx);
                    })
                    .child(icon(IconKind::RotateCw, 13.0, pal.text2))
                    .child(label)
                    .into_any_element()
            }
        };

        // Tầng 1: Hero Card Phiên bản & Cập nhật
        let mut version_card = div()
            .w_full()
            .p(px(14.0))
            .rounded(px(12.0))
            .bg(pal.surface)
            .border_1()
            .border_color(if has_notice {
                hexa(0x3f9bff, if pal.is_dark { 0.42 } else { 0.36 })
            } else {
                pal.border
            })
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .child(logo_el)
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .flex()
                            .flex_col()
                            .gap(px(3.0))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(7.0))
                                    .child(
                                        div()
                                            .text_size(fpx(14.5))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(pal.text)
                                            .child("Zalo"),
                                    )
                                    .child(pill_badge(
                                        cur_ver,
                                        if has_notice {
                                            pal.accent_soft
                                        } else {
                                            pal.surface3
                                        },
                                        if has_notice {
                                            pal.accent_fg
                                        } else {
                                            pal.text2
                                        },
                                    )),
                            )
                            .child(
                                div()
                                    .text_size(fpx(12.0))
                                    .text_color(status_color)
                                    .whitespace_normal()
                                    .child(status_text),
                            ),
                    )
                    .child(action_el),
            );

        if let Some(ratio) = progress_ratio {
            let fill_color = if matches!(upd.phase, UpdatePhase::ReadyToRestart { .. }) {
                pal.green
            } else {
                pal.accent
            };
            version_card = version_card.child(
                div()
                    .w_full()
                    .h(px(4.0))
                    .rounded_full()
                    .bg(pal.surface3)
                    .overflow_hidden()
                    .child(
                        div()
                            .h_full()
                            .w(relative(ratio.clamp(0.0, 1.0)))
                            .rounded_full()
                            .bg(fill_color),
                    ),
            );
        }

        if let Some(notes) = notes_line {
            let mut notes_row = div()
                .w_full()
                .pt(px(8.0))
                .border_t_1()
                .border_color(pal.line_soft)
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .text_size(fpx(11.5))
                        .text_color(pal.muted)
                        .whitespace_normal()
                        .child(notes),
                );
            if let Some(rel_url) = release_url_opt {
                notes_row = notes_row.child(
                    div()
                        .id("set-sys-release-notes")
                        .text_size(fpx(11.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(pal.accent_fg)
                        .whitespace_nowrap()
                        .flex_shrink_0()
                        .cursor_pointer()
                        .hover(move |s| s.underline())
                        .on_click(move |_, _, cx| {
                            cx.stop_propagation();
                            open_external(&rel_url);
                        })
                        .child(t(lang, "Chi tiết", "Details")),
                );
            }
            version_card = version_card.child(notes_row);
        }

        let st_auto = self.store.clone();
        let st_min = self.store.clone();
        let st_upd = self.store.clone();
        let st_autodl = self.store.clone();
        let st_sync = self.store.clone();
        let st_sync_now = self.store.clone();
        let update_interval_panel = if cfg.auto_check_updates {
            let cur_m = cfg.update_check_interval_mins;
            let mut row = div()
                .w_full()
                .px(px(14.0))
                .py(px(9.0))
                .border_t_1()
                .border_color(pal.line_soft)
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(6.0))
                .child(
                    div()
                        .text_size(fpx(11.5))
                        .text_color(pal.muted)
                        .mr(px(2.0))
                        .child(t(lang, "Chu kỳ kiểm tra:", "Check every:")),
                );
            for (m, lbl_vi, lbl_en, cid) in [
                (15u32, "15 phút", "15m", "set-sys-upd-int-15"),
                (30u32, "30 phút", "30m", "set-sys-upd-int-30"),
                (60u32, "1 giờ", "1h", "set-sys-upd-int-60"),
                (240u32, "4 giờ", "4h", "set-sys-upd-int-240"),
                (480u32, "8 giờ", "8h", "set-sys-upd-int-480"),
            ] {
                let active = cur_m == m;
                let st_m = self.store.clone();
                row = row.child(
                    div()
                        .id(cid)
                        .px(px(9.0))
                        .py(px(4.0))
                        .rounded(px(7.0))
                        .bg(if active { pal.accent_soft } else { pal.surface2 })
                        .border_1()
                        .border_color(if active {
                            hexa(0x3f9bff, 0.36)
                        } else {
                            pal.border
                        })
                        .text_size(fpx(11.0))
                        .font_weight(if active {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::MEDIUM
                        })
                        .text_color(if active { pal.accent_fg } else { pal.text2 })
                        .cursor_pointer()
                        .hover(move |s| if active { s } else { s.bg(pal.surface3) })
                        .on_click(move |_, window, cx| {
                            cx.stop_propagation();
                            apply_shell_patch(
                                &st_m,
                                json!({ "update_check_interval_mins": m }),
                                Some(window),
                                cx,
                            );
                        })
                        .child(t(lang, lbl_vi, lbl_en)),
                );
            }
            Some(row)
        } else {
            None
        };
        let last_sync_label = format_last_sync_label(cfg.last_sync_ms, lang);
        let interval_chips = if cfg.auto_sync_on_startup {
            let cur_h = cfg.auto_sync_min_interval_hours;
            let mut row = div()
                .w_full()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(6.0))
                .child(
                    div()
                        .text_size(fpx(11.5))
                        .text_color(pal.muted)
                        .mr(px(2.0))
                        .child(t(lang, "Chỉ đồng bộ nếu cách lần trước:", "Only sync if elapsed:")),
                );
            for (h, lbl_vi, lbl_en, cid) in [
                (0u32, "Mỗi lần mở", "Every launch", "set-sys-sync-int-0"),
                (1u32, "> 1 giờ", "> 1h", "set-sys-sync-int-1"),
                (4u32, "> 4 giờ", "> 4h", "set-sys-sync-int-4"),
                (12u32, "> 12 giờ", "> 12h", "set-sys-sync-int-12"),
                (24u32, "> 24 giờ", "> 24h", "set-sys-sync-int-24"),
            ] {
                let active = cur_h == h;
                let st_h = self.store.clone();
                row = row.child(
                    div()
                        .id(cid)
                        .px(px(9.0))
                        .py(px(4.0))
                        .rounded(px(7.0))
                        .bg(if active { pal.accent_soft } else { pal.surface2 })
                        .border_1()
                        .border_color(if active {
                            hexa(0x3f9bff, 0.36)
                        } else {
                            pal.border
                        })
                        .text_size(fpx(11.0))
                        .font_weight(if active {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::MEDIUM
                        })
                        .text_color(if active { pal.accent_fg } else { pal.text2 })
                        .cursor_pointer()
                        .hover(move |s| {
                            if active {
                                s
                            } else {
                                s.bg(pal.surface3)
                            }
                        })
                        .on_click(move |_, window, cx| {
                            cx.stop_propagation();
                            apply_shell_patch(
                                &st_h,
                                json!({ "auto_sync_min_interval_hours": h }),
                                Some(window),
                                cx,
                            );
                        })
                        .child(t(lang, lbl_vi, lbl_en)),
                );
            }
            Some(row)
        } else {
            None
        };
        let sync_subpanel = div()
            .w_full()
            .px(px(14.0))
            .py(px(10.0))
            .border_t_1()
            .border_color(pal.line_soft)
            .flex()
            .flex_col()
            .gap(px(8.0))
            .when_some(interval_chips, |el, row| el.child(row))
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .text_size(fpx(11.5))
                            .text_color(pal.muted)
                            .truncate()
                            .child(last_sync_label),
                    )
                    .child(
                        div()
                            .id("set-sys-sync-now")
                            .px(px(10.0))
                            .py(px(5.0))
                            .rounded(px(8.0))
                            .bg(pal.surface2)
                            .border_1()
                            .border_color(pal.border_strong)
                            .flex()
                            .items_center()
                            .gap(px(5.0))
                            .text_size(fpx(11.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(pal.text)
                            .whitespace_nowrap()
                            .flex_shrink_0()
                            .cursor_pointer()
                            .hover(move |s| s.bg(pal.surface3))
                            .on_click(move |_, _, cx| {
                                cx.stop_propagation();
                                let should_start = st_sync_now.update(cx, |s, cx| {
                                    s.settings_open = false;
                                    s.sync_open = true;
                                    cx.notify();
                                    !s.sync_progress.running
                                });
                                if should_start {
                                    call_actions::sync_start_now(st_sync_now.clone(), cx);
                                }
                            })
                            .child(icon(IconKind::Sync, 12.0, pal.accent_fg))
                            .child(t(lang, "Đồng bộ ngay", "Sync now")),
                    ),
            );

        // Tầng 2: Khối gộp công tắc Hệ thống (1 khung, kẻ mảnh line_soft)
        let system_group = div()
            .w_full()
            .rounded(px(12.0))
            .bg(pal.surface)
            .border_1()
            .border_color(pal.border)
            .overflow_hidden()
            .flex()
            .flex_col()
            .child(grouped_toggle_row(
                "set-sys-autostart",
                IconKind::Sparkles,
                t(
                    lang,
                    "Tự khởi động cùng hệ thống",
                    "Start automatically on login",
                ),
                t(
                    lang,
                    "Tự mở Zalo khi bạn đăng nhập máy tính",
                    "Launch Zalo automatically when you sign in",
                ),
                cfg.autostart,
                false,
                false,
                pal,
                move |v, window, cx| {
                    apply_shell_patch(&st_auto, json!({ "autostart": v }), Some(window), cx);
                },
            ))
            .child(grouped_toggle_row(
                "set-sys-start-minimized",
                IconKind::Minimize,
                t(
                    lang,
                    "Khởi động thu nhỏ xuống khay hệ thống",
                    "Start minimized to tray",
                ),
                t(
                    lang,
                    "Mở ứng dụng chạy ngầm ở khay hệ thống khi đã đăng nhập sẵn",
                    "Launch hidden in the system tray when already signed in",
                ),
                cfg.start_minimized,
                false,
                true,
                pal,
                move |v, window, cx| {
                    apply_shell_patch(&st_min, json!({ "start_minimized": v }), Some(window), cx);
                },
            ))
            .child(grouped_toggle_row(
                "set-sys-autocheck",
                IconKind::RotateCw,
                t(
                    lang,
                    "Tự động kiểm tra cập nhật",
                    "Check for updates automatically",
                ),
                t(
                    lang,
                    "Kiểm tra phiên bản mới ở nền từ GitHub Releases",
                    "Silently check for new releases in the background",
                ),
                cfg.auto_check_updates,
                false,
                true,
                pal,
                move |v, window, cx| {
                    apply_shell_patch(
                        &st_upd,
                        json!({ "auto_check_updates": v }),
                        Some(window),
                        cx,
                    );
                },
            ))
            .child(grouped_toggle_row(
                "set-sys-autodownload",
                IconKind::Download,
                t(
                    lang,
                    "Tự động tải bản cập nhật ở nền",
                    "Auto-download updates in background",
                ),
                t(
                    lang,
                    "Tự tải & xác thực chữ ký bản mới, sẵn sàng áp dụng khi khởi động lại hoặc thoát app",
                    "Download & verify new releases automatically, ready to apply on restart or quit",
                ),
                cfg.auto_download_updates,
                !cfg.auto_check_updates,
                true,
                pal,
                move |v, window, cx| {
                    apply_shell_patch(
                        &st_autodl,
                        json!({ "auto_download_updates": v }),
                        Some(window),
                        cx,
                    );
                },
            ))
            .when_some(update_interval_panel, |el, row| el.child(row))
            .child(grouped_toggle_row(
                "set-sys-autosync",
                IconKind::Sync,
                t(
                    lang,
                    "Tự động đồng bộ tin nhắn khi mở app",
                    "Auto-sync messages on startup",
                ),
                t(
                    lang,
                    "Tự gửi yêu cầu đồng bộ lịch sử từ điện thoại khi khởi động để lấy tin nhắn bị thiếu",
                    "Automatically request message history sync from your phone on launch",
                ),
                cfg.auto_sync_on_startup,
                false,
                true,
                pal,
                move |v, window, cx| {
                    apply_shell_patch(
                        &st_sync,
                        json!({ "auto_sync_on_startup": v }),
                        Some(window),
                        cx,
                    );
                },
            ))
            .child(sync_subpanel);

        // Tầng 2b: Phím tắt gọn dạng kbd chips
        let shortcuts_card = div()
            .w_full()
            .px(px(12.0))
            .py(px(10.0))
            .rounded(px(12.0))
            .bg(pal.surface)
            .border_1()
            .border_color(pal.border)
            .flex()
            .flex_wrap()
            .items_center()
            .gap_x(px(16.0))
            .gap_y(px(8.0))
            .child(kbd_chip(
                "Ctrl+Shift+P",
                t(lang, "Thiết lập", "Settings"),
                pal,
            ))
            .child(kbd_chip("Ctrl+K", t(lang, "Tìm hội thoại", "Search chats"), pal))
            .child(kbd_chip(
                "Ctrl+V",
                t(lang, "Dán ảnh / tệp", "Paste media"),
                pal,
            ))
            .child(kbd_chip(
                "Ctrl +/-/0",
                t(lang, "Phóng to / thu nhỏ chữ", "Zoom text"),
                pal,
            ));

        // Tầng 3: Footer gọn — hàng link (3) nằm trên dòng disclaimer (4)
        let footer = div()
            .w_full()
            .pt(px(12.0))
            .border_t_1()
            .border_color(pal.line_soft)
            .flex()
            .flex_col()
            .items_center()
            .gap(px(5.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(6.0))
                    .child(footer_link("set-sys-link-gh", "GitHub", updater::GITHUB_URL, pal))
                    .child(div().text_size(fpx(11.0)).text_color(pal.faint).child("·"))
                    .child(footer_link(
                        "set-sys-link-rel",
                        t(lang, "Ghi chú phát hành", "Release notes"),
                        updater::RELEASES_URL,
                        pal,
                    ))
                    .child(div().text_size(fpx(11.0)).text_color(pal.faint).child("·"))
                    .child(footer_link(
                        "set-sys-link-issues",
                        t(lang, "Báo lỗi", "Report issue"),
                        updater::ISSUES_URL,
                        pal,
                    )),
            )
            .child(
                div()
                    .text_size(fpx(11.0))
                    .text_color(pal.faint)
                    .text_center()
                    .child(t(
                        lang,
                        "Bản Zalo Desktop mã nguồn mở độc lập (GPL-3.0), không liên kết với VNG.",
                        "Independent open-source Zalo Desktop client (GPL-3.0), not affiliated with VNG.",
                    )),
            );

        div()
            .w_full()
            .min_h(px(456.0))
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(version_card)
            .child(
                div()
                    .mt(px(2.0))
                    .child(section_title(t(lang, "Hệ thống", "System"), pal)),
            )
            .child(system_group)
            .child(
                div()
                    .mt(px(2.0))
                    .child(section_title(t(lang, "Phím tắt", "Shortcuts"), pal)),
            )
            .child(shortcuts_card)
            .child(div().flex_1().min_h(px(16.0)))
            .child(footer)
            .into_any_element()
    }
}

impl Render for SettingsModalView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (is_open, target_tab, lang, cfg, hidden_pin_count, update_state, wallpaper_image, wallpaper_loading) = {
            let s = self.store.read(cx);
            (
                s.settings_open,
                s.settings_target_tab,
                s.lang(),
                s.shell_settings.clone(),
                s.hidden_pin_count(),
                s.update_state.clone(),
                s.wallpaper_image.clone(),
                s.wallpaper_loading,
            )
        };
        if !is_open {
            self.was_open = false;
            self.preview_scale_pct = None;
            self.preview_wp_opacity = None;
            self.preview_wp_blur = None;
            self.preview_wp_grain = None;
            return div().into_any_element();
        }
        let cfg_scale_pct = cfg.font_scale_pct();
        if !self.was_open {
            self.was_open = true;
            if let Some(idx) = target_tab {
                self.tab = SettingsTab::from_index(idx);
            }
        }
        if self.last_synced_scale_pct != cfg_scale_pct && self.preview_scale_pct.is_none() {
            self.last_synced_scale_pct = cfg_scale_pct;
            self.font_scale_slider.update(cx, |st, cx| {
                st.set_value(cfg_scale_pct as f32, window, cx);
            });
        }
        let cfg_wp = (
            cfg.wallpaper_opacity,
            cfg.wallpaper_blur,
            cfg.wallpaper_grain,
        );
        if self.last_synced_wp != cfg_wp
            && self.preview_wp_opacity.is_none()
            && self.preview_wp_blur.is_none()
            && self.preview_wp_grain.is_none()
        {
            self.last_synced_wp = cfg_wp;
            self.wp_opacity_slider.update(cx, |st, cx| {
                st.set_value(cfg_wp.0 as f32, window, cx);
            });
            self.wp_blur_slider.update(cx, |st, cx| {
                st.set_value(cfg_wp.1 as f32, window, cx);
            });
            self.wp_grain_slider.update(cx, |st, cx| {
                st.set_value(cfg_wp.2 as f32, window, cx);
            });
        }
        if self.last_lang != lang {
            self.last_lang = lang;
            self.pin_input.update(cx, |inp, cx| {
                inp.set_placeholder(
                    t(lang, "Nhập 4 chữ số (vd 1234)", "Enter 4 digits (e.g. 1234)"),
                    window,
                    cx,
                );
            });
            self.qr_input.update(cx, |inp, cx| {
                inp.set_placeholder(
                    t(
                        lang,
                        "Thêm câu phản hồi nhanh mới (tối đa 5 câu)…",
                        "Add a new quick reply (up to 5)…",
                    ),
                    window,
                    cx,
                );
            });
            self.qr_edit_input.update(cx, |inp, cx| {
                inp.set_placeholder(
                    t(
                        lang,
                        "Nhập nội dung phản hồi nhanh…",
                        "Enter quick reply message…",
                    ),
                    window,
                    cx,
                );
            });
        }

        let pal = palette(&cfg.theme);
        let has_update_notice = update_state.has_update_notice();
        let update_ready = matches!(update_state.phase, UpdatePhase::ReadyToRestart { .. });

        let view_close = cx.entity();
        let on_close_header = cx.listener(|this, _, _, cx| {
            this.close(cx);
        });

        let header_logo: AnyElement = if let Some(logo) = media_cache::zalux_logo() {
            img(ImageSource::Render(logo))
                .size(px(28.0))
                .rounded(px(7.0))
                .object_fit(ObjectFit::Cover)
                .flex_shrink_0()
                .into_any_element()
        } else {
            div()
                .size(px(28.0))
                .rounded(px(7.0))
                .bg(pal.accent_soft)
                .flex()
                .items_center()
                .justify_center()
                .flex_shrink_0()
                .child(icon(IconKind::Settings, 15.0, pal.accent_fg))
                .into_any_element()
        };

        // Top header matching `.settings-head` in main
        let header = div()
            .w_full()
            .flex_shrink_0()
            .pl(px(16.0))
            .pr(px(12.0))
            .py(px(12.0))
            .border_b_1()
            .border_color(pal.border)
            .flex()
            .items_center()
            .justify_between()
            .gap(px(10.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(9.0))
                    .min_w_0()
                    .child(header_logo)
                    .child(
                        div()
                            .text_size(fpx(15.5))
                            .font_weight(FontWeight::BOLD)
                            .text_color(pal.text)
                            .child(t(lang, "Thiết lập Zalo", "Zalo Settings")),
                    ),
            )
            .child(
                div()
                    .id("settings-close-btn")
                    .size(px(28.0))
                    .rounded(px(8.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(move |s| s.bg(pal.surface3))
                    .on_click(on_close_header)
                    .child(icon(IconKind::Close, 16.0, pal.muted)),
            );

        // Sleek 5-segment horizontal pill tab bar (`.za-tabs`)
        let tabs_track_bg = if pal.is_dark {
            hexa(0x080c14, 0.72)
        } else {
            pal.surface2
        };
        let mut tab_bar = div()
            .mx(px(16.0))
            .mt(px(10.0))
            .mb(px(6.0))
            .p(px(3.0))
            .rounded(px(11.0))
            .bg(tabs_track_bg)
            .border_1()
            .border_color(pal.border)
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap(px(3.0));

        for tab_item in SettingsTab::all() {
            let is_active = self.tab == tab_item;
            let on_tab = cx.listener(move |this, _, _, cx| {
                this.select_tab(tab_item, cx);
            });
            let (pill_bg, pill_border, pill_fg) = if is_active {
                (
                    if pal.is_dark {
                        pal.surface3
                    } else {
                        pal.surface
                    },
                    if pal.is_dark {
                        hexa(0x7cb9ff, 0.24)
                    } else {
                        pal.border_strong
                    },
                    if pal.is_dark {
                        hex(0xffffff)
                    } else {
                        pal.text
                    },
                )
            } else {
                (
                    gpui::transparent_black(),
                    gpui::transparent_black(),
                    pal.muted,
                )
            };
            let mut tab_el = div()
                .id(tab_item.id())
                .flex_1()
                .min_w_0()
                .py(px(6.5))
                .px(px(4.0))
                .rounded(px(8.5))
                .bg(pill_bg)
                .border_1()
                .border_color(pill_border)
                .flex()
                .items_center()
                .justify_center()
                .gap(px(5.0))
                .text_size(fpx(12.0))
                .font_weight(if is_active {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::MEDIUM
                })
                .text_color(pill_fg)
                .whitespace_nowrap()
                .truncate()
                .cursor_pointer()
                .hover(move |s| {
                    if is_active {
                        s
                    } else {
                        s.text_color(pal.text)
                    }
                })
                .on_click(on_tab)
                .child(tab_item.label(lang));
            if tab_item == SettingsTab::System && has_update_notice {
                tab_el = tab_el.child(
                    div()
                        .size(px(6.0))
                        .rounded_full()
                        .flex_shrink_0()
                        .bg(if update_ready { pal.green } else { pal.accent }),
                );
            }
            tab_bar = tab_bar.child(tab_el);
        }

        let body: AnyElement = match self.tab {
            SettingsTab::General => {
                self.render_general_tab(lang, &cfg, wallpaper_image, wallpaper_loading, pal)
            }
            SettingsTab::Privacy => {
                self.render_privacy_tab(lang, &cfg, hidden_pin_count, pal, cx)
            }
            SettingsTab::Sound => self.render_sound_tab(lang, &cfg, pal, cx),
            SettingsTab::QuickReply => self.render_quick_reply_tab(lang, &cfg, pal, cx),
            SettingsTab::System => self.render_system_tab(lang, &cfg, &update_state, pal),
        };

        let vp = window.viewport_size();
        let vw = f32::from(vp.width);
        let vh = f32::from(vp.height);
        let modal_w = scale_f32(560.0).min((vw - 32.0).max(320.0));
        let modal_h = scale_f32(610.0).min((vh - 32.0).max(320.0));
        let card = div()
            .w(px(modal_w))
            .h(px(modal_h))
            .max_h(px((vh - 24.0).max(320.0)))
            .rounded(px(16.0))
            .bg(pal.glass)
            .border_1()
            .border_color(pal.border_strong)
            .shadow_lg()
            .overflow_hidden()
            .flex()
            .flex_col()
            .child(header)
            .child(tab_bar)
            .child(
                div()
                    .id("settings-body-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px(px(16.0))
                    .pt(px(8.0))
                    .pb(px(14.0))
                    .child(body),
            );

        modal_backdrop(
            "settings-modal-backdrop",
            pal,
            move |_, cx| {
                view_close.update(cx, |this, cx| this.close(cx));
            },
            card,
        )
    }
}

/// Hàm tiện ích nhúng `SettingsModalView` vào cửa sổ chính (`src/ui/mod.rs`).
pub fn render_settings_modal(view: &Entity<SettingsModalView>) -> AnyElement {
    view.clone().into_any_element()
}

// ---------------------------------------------------------------------------
// Modal Đồng bộ lịch sử tin nhắn từ điện thoại (`transfer-sync-v2`)
// ---------------------------------------------------------------------------

fn sync_step_chip(label: &'static str, done: bool, active: bool, pal: Palette) -> AnyElement {
    let (bg, fg, border) = if done {
        (
            hexa(0x22c55e, if pal.is_dark { 0.16 } else { 0.12 }),
            pal.green,
            hexa(0x22c55e, 0.35),
        )
    } else if active {
        (pal.accent_soft, pal.accent_fg, hexa(0x0b7cff, 0.35))
    } else {
        (pal.surface2, pal.muted, pal.border)
    };
    div()
        .flex_1()
        .px(px(8.0))
        .py(px(6.0))
        .rounded(px(8.0))
        .bg(bg)
        .border_1()
        .border_color(border)
        .flex()
        .items_center()
        .justify_center()
        .text_size(fpx(11.5))
        .font_weight(if done || active {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::MEDIUM
        })
        .text_color(fg)
        .whitespace_nowrap()
        .child(label)
        .into_any_element()
}

/// Dựng hộp thoại Đồng bộ lịch sử tin nhắn (`transfer-sync-v2`).
pub fn render_sync_modal(
    store: &Entity<AppStore>,
    _window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let (is_open, lang, pal, sync_msg, prog) = {
        let s = store.read(cx);
        (
            s.sync_open,
            s.lang(),
            palette(&s.shell_settings.theme),
            s.sync_msg.clone(),
            s.sync_progress.clone(),
        )
    };
    if !is_open {
        return div().into_any_element();
    }

    let step_idx = if prog.done && prog.error.is_none() {
        3
    } else if prog.phase == "message" || prog.status_code == 5 || prog.messages > 0 {
        2
    } else if prog.status_code == 4 || (prog.running && prog.phase == "conversation") {
        1
    } else {
        0
    };

    let show_bar = prog.running || (prog.done && prog.error.is_none() && prog.percent > 0);

    let progress_meta = if prog.messages > 0 {
        if lang.is_en() {
            format!("{} messages · {} chats", prog.messages, prog.conversations)
        } else {
            format!("{} tin nhắn · {} hội thoại", prog.messages, prog.conversations)
        }
    } else if prog.conversations > 0 {
        if lang.is_en() {
            format!("{} chats", prog.conversations)
        } else {
            format!("{} hội thoại", prog.conversations)
        }
    } else if prog.running {
        t(
            lang,
            "Đang chờ điện thoại gửi dữ liệu…",
            "Waiting for phone to send data…",
        )
        .to_string()
    } else {
        t(lang, "Hoàn tất", "Completed").to_string()
    };

    let status_display = if !sync_msg.trim().is_empty() {
        sync_msg
    } else if !prog.status.trim().is_empty() {
        prog.status.clone()
    } else {
        t(lang, "Sẵn sàng đồng bộ", "Ready to sync").to_string()
    };

    let st_close_bd = store.clone();
    let st_close_hd = store.clone();
    let st_close_btn = store.clone();
    let st_start = store.clone();
    let st_full = store.clone();
    let st_cancel = store.clone();

    let pct_f = (prog.percent.min(100) as f32) / 100.0;

    let mut body = div()
        .w_full()
        .p(px(18.0))
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(
            div()
                .text_size(fpx(12.5))
                .line_height(fpx(18.0))
                .text_color(pal.muted)
                .child(t(
                    lang,
                    "Mở Zalo trên điện thoại và bấm Đồng ý khi được hỏi. Toàn bộ dữ liệu sẽ đồng bộ liên tục trong một phiên duy nhất.",
                    "Open Zalo on your phone and tap Confirm when prompted. All data will sync continuously in a single session.",
                )),
        );

    if show_bar {
        body = body.child(
            div()
                .w_full()
                .p(px(12.0))
                .rounded(px(12.0))
                .bg(pal.surface)
                .border_1()
                .border_color(pal.border)
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(sync_step_chip(
                            t(lang, "1. Xác nhận", "1. Confirm"),
                            step_idx >= 1,
                            step_idx == 0,
                            pal,
                        ))
                        .child(sync_step_chip(
                            t(lang, "2. Chuẩn bị", "2. Prepare"),
                            step_idx >= 2,
                            step_idx == 1,
                            pal,
                        ))
                        .child(sync_step_chip(
                            t(lang, "3. Đang tải tin", "3. Downloading"),
                            step_idx >= 3,
                            step_idx == 2,
                            pal,
                        )),
                )
                .child(
                    div()
                        .w_full()
                        .h(px(7.0))
                        .rounded_full()
                        .bg(pal.surface3)
                        .overflow_hidden()
                        .child(
                            div()
                                .h_full()
                                .w(relative(pct_f))
                                .rounded_full()
                                .bg(if prog.running { pal.accent } else { pal.green }),
                        ),
                )
                .child(
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.0))
                        .child(
                            div()
                                .text_size(fpx(12.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(pal.text)
                                .child(format!("{}%", prog.percent)),
                        )
                        .child(
                            div()
                                .text_size(fpx(11.5))
                                .text_color(pal.muted)
                                .child(progress_meta),
                        ),
                ),
        );
    }

    body = body.child(
        div()
            .w_full()
            .px(px(10.0))
            .py(px(8.0))
            .rounded(px(8.0))
            .bg(pal.surface3)
            .text_size(fpx(11.5))
            .text_color(pal.text)
            .child(status_display),
    );

    if let Some(err) = prog.error.clone() {
        body = body.child(
            div()
                .w_full()
                .px(px(10.0))
                .py(px(8.0))
                .rounded(px(8.0))
                .bg(hexa(0xf05d67, if pal.is_dark { 0.14 } else { 0.10 }))
                .border_1()
                .border_color(hexa(0xf05d67, 0.35))
                .text_size(fpx(11.5))
                .text_color(pal.danger)
                .child(err),
        );
    }

    let primary_btn: AnyElement = if prog.running {
        div()
            .px(px(13.0))
            .py(px(7.0))
            .rounded(px(9.0))
            .bg(pal.accent)
            .text_color(pal.accent_ink)
            .text_size(fpx(12.5))
            .font_weight(FontWeight::MEDIUM)
            .opacity(0.65)
            .child(t(lang, "Đang đồng bộ…", "Syncing…"))
            .into_any_element()
    } else {
        action_btn(
            "sync-start-inc",
            t(lang, "Bắt đầu đồng bộ", "Start sync"),
            true,
            false,
            pal,
            move |_, cx| {
                call_actions::sync_start_now(st_start.clone(), cx);
            },
        )
    };

    let secondary_btn: AnyElement = if prog.running {
        action_btn(
            "sync-cancel",
            t(lang, "Huỷ đồng bộ", "Cancel sync"),
            false,
            true,
            pal,
            move |_, cx| {
                call_actions::sync_cancel_now(st_cancel.clone(), cx);
            },
        )
    } else {
        action_btn(
            "sync-start-full",
            t(lang, "Đồng bộ lại toàn bộ", "Full resync"),
            false,
            false,
            pal,
            move |_, cx| {
                call_actions::sync_start_full_now(st_full.clone(), cx);
            },
        )
    };

    let close_btn = action_btn(
        "sync-close-btn",
        if prog.running {
            t(lang, "Chạy nền", "Run in background")
        } else {
            t(lang, "Đóng", "Close")
        },
        false,
        false,
        pal,
        move |_, cx| {
            st_close_btn.update(cx, |s, cx| {
                s.sync_open = false;
                cx.notify();
            });
        },
    );

    let card = div()
        .w(spx(460.0))
        .max_w_full()
        .rounded(px(14.0))
        .bg(pal.glass)
        .border_1()
        .border_color(pal.border_strong)
        .shadow_lg()
        .overflow_hidden()
        .flex()
        .flex_col()
        .child(modal_header(
            t(lang, "Đồng bộ tin nhắn", "Sync messages"),
            pal,
            move |_, cx| {
                st_close_hd.update(cx, |s, cx| {
                    s.sync_open = false;
                    cx.notify();
                });
            },
        ))
        .child(body)
        .child(
            div()
                .w_full()
                .px(px(16.0))
                .py(px(12.0))
                .border_t_1()
                .border_color(pal.border)
                .flex()
                .items_center()
                .justify_end()
                .gap(px(8.0))
                .child(primary_btn)
                .child(secondary_btn)
                .child(close_btn),
        );

    modal_backdrop(
        "sync-modal-backdrop",
        pal,
        move |_, cx| {
            st_close_bd.update(cx, |s, cx| {
                s.sync_open = false;
                cx.notify();
            });
        },
        card,
    )
}
