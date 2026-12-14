//! Design system for the native window: palette, type scale, spacing rhythm.
//!
//! Every value here is a token, not an ad-hoc number in a widget. The palette is
//! deliberately not a stock dark theme: warm brass carries decision and focus,
//! five jewel hues identify the agents, and surfaces are translucent layers over
//! a painted backdrop so depth comes from light rather than borders.

use std::sync::Arc;

use egui::{
    epaint::text::VariationCoords, style::ScrollStyle, Color32, CornerRadius, FontData,
    FontDefinitions, FontFamily, FontId, Stroke, TextStyle, Visuals,
};

pub const DISPLAY: &str = "archivo";
pub const DISPLAY_BOLD: &str = "archivo-bold";
pub const BODY: &str = "inter";
pub const BODY_MED: &str = "inter-med";
pub const BODY_BOLD: &str = "inter-bold";
pub const MONO: &str = "mono";
pub const MONO_BOLD: &str = "mono-bold";

// ── palette ─────────────────────────────────────────────────────────────────

pub const BG_DEEP: Color32 = Color32::from_rgb(0x07, 0x09, 0x0C);
pub const BG: Color32 = Color32::from_rgb(0x0A, 0x0D, 0x11);
pub const INK: Color32 = Color32::from_rgb(0xEF, 0xF3, 0xF7);
pub const INK_SOFT: Color32 = Color32::from_rgb(0xD3, 0xDB, 0xE4);
pub const MUTED: Color32 = Color32::from_rgb(0x9B, 0xA6, 0xB4);
pub const FAINT: Color32 = Color32::from_rgb(0x7C, 0x87, 0x96);

pub const BRASS: Color32 = Color32::from_rgb(0xE6, 0xB4, 0x5C);
pub const BRASS_DIM: Color32 = Color32::from_rgb(0x8C, 0x6C, 0x33);
pub const JADE: Color32 = Color32::from_rgb(0x64, 0xD6, 0xA4);
pub const VERMILION: Color32 = Color32::from_rgb(0xE8, 0x6B, 0x5F);
pub const COBALT: Color32 = Color32::from_rgb(0x6E, 0xA8, 0xFE);
pub const VIOLET: Color32 = Color32::from_rgb(0xBC, 0x8D, 0xEA);

pub const LINE: Color32 = Color32::from_rgba_premultiplied(0x1A, 0x1E, 0x24, 0xFF);
pub const LINE_SOFT: Color32 = Color32::from_rgba_premultiplied(0x14, 0x17, 0x1C, 0xFF);
pub const HAIRLINE: Color32 = Color32::from_rgba_premultiplied(34, 34, 34, 34);
pub const HAIRLINE_STRONG: Color32 = Color32::from_rgba_premultiplied(62, 62, 62, 62);

/// Agent hue by id, falling back to brass for the arbiter and anything unknown.
pub fn agent_color(id: &str) -> Color32 {
    match id {
        "researcher" => COBALT,
        "skeptic" => VERMILION,
        "visionary" => VIOLET,
        "synthesizer" => JADE,
        "arbiter" => BRASS,
        _ => BRASS,
    }
}

pub fn verdict_color(kind: &str) -> Color32 {
    match kind {
        "converged" => JADE,
        "forced" => VERMILION,
        _ => BRASS,
    }
}

pub fn stance_color(stance: &str) -> Color32 {
    match stance {
        "support" => JADE,
        "oppose" => VERMILION,
        "refine" => BRASS,
        _ => MUTED,
    }
}

pub fn alpha(color: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), a)
}

/// Blend `a` toward `b` by `t`, in linear-ish sRGB steps (good enough for UI).
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let lerp = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(
        lerp(a.r(), b.r()),
        lerp(a.g(), b.g()),
        lerp(a.b(), b.b()),
        lerp(a.a(), b.a()),
    )
}

// ── surfaces ────────────────────────────────────────────────────────────────

/// Translucent glass panel fill. Layered over the painted backdrop.
pub fn glass(level: f32) -> Color32 {
    let base = Color32::from_rgb(0x14, 0x18, 0x1F);
    let lift = Color32::from_rgb(0x20, 0x26, 0x30);
    let fill = mix(base, lift, level);
    alpha(fill, 238)
}

pub fn card_radius() -> CornerRadius {
    CornerRadius::same(14)
}

pub fn pill_radius() -> CornerRadius {
    CornerRadius::same(255)
}

// ── spacing rhythm ──────────────────────────────────────────────────────────

pub mod space {
    pub const HAIR: f32 = 2.0;
    pub const XS: f32 = 4.0;
    pub const S: f32 = 8.0;
    pub const M: f32 = 12.0;
    pub const L: f32 = 16.0;
    pub const XL: f32 = 24.0;
    pub const XXL: f32 = 32.0;
    pub const XXXL: f32 = 48.0;
    pub const HUGE: f32 = 64.0;
}

// ── type scale ──────────────────────────────────────────────────────────────

fn family(name: &str) -> FontFamily {
    FontFamily::Name(Arc::from(name))
}

pub fn display(size: f32) -> FontId {
    FontId::new(size, family(DISPLAY))
}

pub fn display_bold(size: f32) -> FontId {
    FontId::new(size, family(DISPLAY_BOLD))
}

pub fn body(size: f32) -> FontId {
    FontId::new(size, family(BODY))
}

pub fn body_med(size: f32) -> FontId {
    FontId::new(size, family(BODY_MED))
}

pub fn body_bold(size: f32) -> FontId {
    FontId::new(size, family(BODY_BOLD))
}

pub fn mono(size: f32) -> FontId {
    FontId::new(size, family(MONO))
}

pub fn mono_bold(size: f32) -> FontId {
    FontId::new(size, family(MONO_BOLD))
}

/// Register the three bundled variable faces at the weights the UI uses.
///
/// Loading one file per weight would triple the binary; epaint can pin a
/// variable font's `wght` axis per registration, which keeps the families
/// distinct without the extra bytes.
pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let inter = FontData::from_static(include_bytes!("../../../ui/deck/fonts/Inter-Variable.ttf"));
    let archivo = FontData::from_static(include_bytes!(
        "../../../ui/deck/fonts/Archivo-Variable.ttf"
    ));
    let mono = FontData::from_static(include_bytes!(
        "../../../ui/deck/fonts/GeistMono-Variable.ttf"
    ));

    let mut add = |name: &str, mut data: FontData, weight: f32| {
        data.tweak.coords = VariationCoords::new([(b"wght", weight)]);
        fonts.font_data.insert(name.to_owned(), Arc::new(data));
        fonts
            .families
            .entry(family(name))
            .or_default()
            .push(name.to_owned());
    };

    add(DISPLAY, archivo.clone(), 620.0);
    add(DISPLAY_BOLD, archivo, 760.0);
    add(BODY, inter.clone(), 400.0);
    add(BODY_MED, inter.clone(), 540.0);
    add(BODY_BOLD, inter, 650.0);
    add(MONO, mono.clone(), 480.0);
    add(MONO_BOLD, mono, 620.0);

    if let Some(list) = fonts.families.get_mut(&FontFamily::Proportional) {
        list.insert(0, BODY.to_owned());
    }
    if let Some(list) = fonts.families.get_mut(&FontFamily::Monospace) {
        list.insert(0, MONO.to_owned());
    }
    ctx.set_fonts(fonts);
}

/// Style defaults so stock widgets (scroll bars, tooltips, selections) inherit
/// the same design language instead of egui's blue-grey default.
pub fn install_style(ctx: &egui::Context) {
    ctx.set_theme(egui::ThemePreference::Dark);
    ctx.all_styles_mut(|style| {
        let mut visuals = Visuals::dark();

        visuals.panel_fill = Color32::TRANSPARENT;
        visuals.window_fill = Color32::from_rgb(0x12, 0x16, 0x1C);
        visuals.extreme_bg_color = Color32::from_rgb(0x08, 0x0A, 0x0E);
        visuals.faint_bg_color = Color32::from_rgb(0x10, 0x14, 0x1A);
        visuals.selection.bg_fill = alpha(BRASS, 64);
        visuals.selection.stroke = Stroke::new(1.0, BRASS);
        visuals.hyperlink_color = BRASS;
        visuals.warn_fg_color = BRASS;
        visuals.error_fg_color = VERMILION;
        visuals.window_stroke = Stroke::new(1.0, HAIRLINE);
        visuals.window_corner_radius = card_radius();
        visuals.menu_corner_radius = card_radius();
        visuals.window_shadow = egui::epaint::Shadow {
            offset: [0, 18],
            blur: 48,
            spread: 0,
            color: Color32::from_black_alpha(160),
        };
        visuals.popup_shadow = visuals.window_shadow;

        style.text_styles = [
            (TextStyle::Small, body(11.5)),
            (TextStyle::Body, body(14.0)),
            (TextStyle::Button, body_med(13.5)),
            (TextStyle::Heading, display(22.0)),
            (TextStyle::Monospace, mono(12.0)),
        ]
        .into();

        let w = &mut visuals.widgets;
        w.noninteractive.bg_fill = glass(0.2);
        w.noninteractive.weak_bg_fill = glass(0.0);
        w.noninteractive.bg_stroke = Stroke::new(1.0, HAIRLINE);
        w.noninteractive.fg_stroke = Stroke::new(1.0, MUTED);
        w.noninteractive.corner_radius = card_radius();

        w.inactive.bg_fill = glass(0.35);
        w.inactive.weak_bg_fill = glass(0.15);
        w.inactive.bg_stroke = Stroke::new(1.0, HAIRLINE);
        w.inactive.fg_stroke = Stroke::new(1.0, INK_SOFT);
        w.inactive.corner_radius = CornerRadius::same(9);

        w.hovered.bg_fill = glass(0.75);
        w.hovered.weak_bg_fill = glass(0.55);
        w.hovered.bg_stroke = Stroke::new(1.0, HAIRLINE_STRONG);
        w.hovered.fg_stroke = Stroke::new(1.0, INK);
        w.hovered.corner_radius = CornerRadius::same(9);
        w.hovered.expansion = 0.0;

        w.active.bg_fill = alpha(BRASS, 38);
        w.active.weak_bg_fill = alpha(BRASS, 26);
        w.active.bg_stroke = Stroke::new(1.0, BRASS_DIM);
        w.active.fg_stroke = Stroke::new(1.0, INK);
        w.active.corner_radius = CornerRadius::same(9);
        w.active.expansion = 0.0;

        w.open.bg_fill = glass(0.5);
        w.open.bg_stroke = Stroke::new(1.0, HAIRLINE_STRONG);
        w.open.fg_stroke = Stroke::new(1.0, INK);
        w.open.corner_radius = CornerRadius::same(9);

        style.spacing.item_spacing = egui::vec2(space::S, space::S);
        style.spacing.button_padding = egui::vec2(12.0, 7.0);
        style.spacing.menu_margin = egui::Margin::same(8);
        style.spacing.indent = 18.0;
        style.spacing.scroll = ScrollStyle::floating();
        style.spacing.scroll.bar_width = 7.0;
        style.spacing.scroll.floating_width = 4.0;
        style.spacing.scroll.floating_allocated_width = 2.0;
        style.spacing.interact_size.y = 30.0;
        style.animation_time = 0.16;
        style.interaction.selectable_labels = false;
        style.interaction.multi_widget_text_select = false;

        style.visuals = visuals;
    });
}
