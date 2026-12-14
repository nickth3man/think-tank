//! Custom drawing: everything the window shows that egui's stock widgets cannot.
//!
//! Each helper takes absolute rectangles in points, so the same code is correct
//! at 1x and 2x pixel density; nothing here reads a physical pixel size.

use egui::{
    epaint::{CornerRadius, Shadow, Vertex, WHITE_UV},
    text::LayoutJob,
    Align2, Color32, FontId, Mesh, Painter, Pos2, Rect, Shape, Stroke, TextFormat, TextureHandle,
    TextureOptions, Vec2,
};

use crate::native::motion::lerp;
use crate::native::theme as t;
use crate::native::theme::alpha;

// ── gradients and surfaces ──────────────────────────────────────────────────

fn quad(painter: &Painter, rect: Rect, colors: [Color32; 4]) {
    let mut mesh = Mesh::default();
    for (pos, color) in [
        (rect.left_top(), colors[0]),
        (rect.right_top(), colors[1]),
        (rect.right_bottom(), colors[2]),
        (rect.left_bottom(), colors[3]),
    ] {
        mesh.vertices.push(Vertex {
            pos,
            uv: WHITE_UV,
            color,
        });
    }
    mesh.indices.extend([0, 1, 2, 0, 2, 3]);
    painter.add(Shape::mesh(mesh));
}

/// The window backdrop: a lit room rather than a flat fill.
pub fn backdrop(
    painter: &Painter,
    rect: Rect,
    grain: Option<&TextureHandle>,
    drift: f32,
    parallax: Vec2,
) {
    quad(
        painter,
        rect,
        [
            Color32::from_rgb(0x0C, 0x10, 0x15),
            Color32::from_rgb(0x0A, 0x0D, 0x12),
            t::BG_DEEP,
            Color32::from_rgb(0x0B, 0x0E, 0x13),
        ],
    );

    // Three coloured blooms. Positions drift a few points with the idle phase so
    // a still window still feels alive, without anything visibly moving.
    let blooms = [
        (
            Pos2::new(
                rect.left() + rect.width() * 0.14 + parallax.x * 10.0,
                rect.top() + 40.0 + drift * 6.0 + parallax.y * 8.0,
            ),
            (0x2E, 0x4C, 0x86),
            0.62,
        ),
        (
            Pos2::new(
                rect.right() - rect.width() * 0.04 + parallax.x * 14.0,
                rect.top() + rect.height() * 0.06 + parallax.y * 10.0,
            ),
            (0x8A, 0x60, 0x28),
            0.44,
        ),
        (
            Pos2::new(rect.left() + rect.width() * 0.72, rect.bottom() + 120.0),
            (0x3C, 0x2A, 0x5E),
            0.40,
        ),
    ];
    for (center, rgb, scale) in blooms {
        let radius = rect.width().max(rect.height()) * scale;
        let steps = 26;
        for i in (0..steps).rev() {
            let k = i as f32 / (steps - 1) as f32;
            let r = radius * (0.22 + 0.78 * k);
            let a = (9.0 * (1.0 - k).powf(2.6)).round() as u8;
            if a == 0 {
                continue;
            }
            painter.circle_filled(
                center,
                r,
                Color32::from_rgba_unmultiplied(rgb.0, rgb.1, rgb.2, a),
            );
        }
    }

    if let Some(texture) = grain {
        let tile = 128.0;
        let mut mesh = Mesh::default();
        let uv = Vec2::new(rect.width() / tile, rect.height() / tile);
        for (pos, u) in [
            (rect.left_top(), Pos2::ZERO),
            (rect.right_top(), Pos2::new(uv.x, 0.0)),
            (rect.right_bottom(), Pos2::new(uv.x, uv.y)),
            (rect.left_bottom(), Pos2::new(0.0, uv.y)),
        ] {
            mesh.vertices.push(Vertex {
                pos,
                uv: u,
                color: Color32::WHITE,
            });
        }
        mesh.indices.extend([0, 1, 2, 0, 2, 3]);
        mesh.texture_id = texture.id();
        painter.add(Shape::mesh(mesh));
    }
}

/// A deterministic film-grain tile, built once and repeated across the window.
pub fn grain_image() -> egui::ColorImage {
    let size = 128usize;
    let mut bytes = Vec::with_capacity(size * size * 4);
    let mut state = 0x9E37_79B9u32;
    for y in 0..size {
        for x in 0..size {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            let n = (state & 0xFF) as i32 - 128;
            // Slight blue cast keeps the grain from looking like dust.
            let (r, g, b) = if n > 0 { (255, 255, 255) } else { (12, 16, 24) };
            let a = ((n.abs() as f32 / 128.0) * 12.0) as u8;
            bytes.extend_from_slice(&[r, g, b, a]);
            let _ = (x, y);
        }
    }
    egui::ColorImage::from_rgba_unmultiplied([size, size], &bytes)
}

pub fn grain_texture(ctx: &egui::Context) -> TextureHandle {
    ctx.load_texture(
        "tt-grain",
        grain_image(),
        TextureOptions {
            magnification: egui::TextureFilter::Linear,
            minification: egui::TextureFilter::Linear,
            wrap_mode: egui::TextureWrapMode::Repeat,
            ..Default::default()
        },
    )
}

#[derive(Clone, Copy)]
pub struct CardStyle {
    pub fill: Color32,
    pub border: Color32,
    pub radius: CornerRadius,
    pub shadow: u8,
    pub sheen: u8,
}

impl CardStyle {
    pub fn panel() -> Self {
        Self {
            fill: t::glass(0.32),
            border: t::HAIRLINE,
            radius: t::card_radius(),
            shadow: 120,
            sheen: 30,
        }
    }

    pub fn raised() -> Self {
        Self {
            fill: t::glass(0.55),
            border: t::HAIRLINE_STRONG,
            radius: t::card_radius(),
            shadow: 150,
            sheen: 42,
        }
    }

    pub fn quiet() -> Self {
        Self {
            fill: t::glass(0.16),
            border: t::LINE,
            radius: t::card_radius(),
            shadow: 0,
            sheen: 18,
        }
    }
}

/// Draw a surface with a soft shadow, a 1px border, and a top sheen.
pub fn card(painter: &Painter, rect: Rect, style: CardStyle) {
    if style.shadow > 0 {
        painter.add(
            Shadow {
                offset: [0, 16],
                blur: 40,
                spread: 0,
                color: Color32::from_black_alpha(style.shadow),
            }
            .as_shape(rect, style.radius),
        );
    }
    painter.rect(
        rect,
        style.radius,
        style.fill,
        Stroke::new(1.0, style.border),
        egui::StrokeKind::Inside,
    );
    if style.sheen > 0 {
        let y = rect.top() + 0.5;
        let inset = style.radius.nw as f32 * 0.7;
        painter.line_segment(
            [
                Pos2::new(rect.left() + inset, y),
                Pos2::new(rect.right() - inset, y),
            ],
            Stroke::new(
                1.0,
                Color32::from_rgba_unmultiplied(255, 255, 255, style.sheen),
            ),
        );
    }
}

/// A hairline rule that fades at both ends: structure without boxing everything.
pub fn rule(painter: &Painter, x0: f32, x1: f32, y: f32, alpha: u8) {
    let steps = 24;
    for i in 0..steps {
        let a = i as f32 / (steps - 1) as f32;
        let fade = (1.0 - (2.0 * a - 1.0).abs()).powf(1.4);
        let x = lerp(x0, x1, a);
        let w = (x1 - x0) / steps as f32 + 0.6;
        painter.line_segment(
            [Pos2::new(x, y), Pos2::new(x + w, y)],
            Stroke::new(
                1.0,
                Color32::from_rgba_unmultiplied(255, 255, 255, (alpha as f32 * fade) as u8),
            ),
        );
    }
}

/// A focus ring: two points of brass outside the control, with a soft halo.
pub fn focus_ring(painter: &Painter, rect: Rect, radius: CornerRadius) {
    let outer = rect.expand(2.0);
    let r = CornerRadius::same(radius.nw.saturating_add(2));
    painter.rect_stroke(
        outer.expand(2.0),
        CornerRadius::same(r.nw.saturating_add(2)),
        Stroke::new(5.0, alpha(t::BRASS, 26)),
        egui::StrokeKind::Outside,
    );
    painter.rect_stroke(
        outer,
        r,
        Stroke::new(2.0, t::BRASS),
        egui::StrokeKind::Outside,
    );
}

/// A bottom fade that says "there is more below" without a scrollbar.
pub fn fade_bottom(painter: &Painter, rect: Rect, toward: Color32) {
    let steps = 14;
    for i in 0..steps {
        let k = i as f32 / (steps - 1) as f32;
        let strip = Rect::from_min_size(
            Pos2::new(rect.left(), rect.top() + rect.height() * k),
            Vec2::new(rect.width(), rect.height() / steps as f32 + 1.0),
        );
        painter.rect_filled(
            strip,
            CornerRadius::ZERO,
            alpha(toward, (235.0 * k * k) as u8),
        );
    }
}

// ── data graphics ───────────────────────────────────────────────────────────

/// A radial gauge. `fraction` is the swept share, drawn from 12 o'clock.
pub fn ring(
    painter: &Painter,
    center: Pos2,
    radius: f32,
    thickness: f32,
    fraction: f32,
    color: Color32,
) {
    let start = -std::f32::consts::FRAC_PI_2;
    let sweep = std::f32::consts::TAU * fraction.clamp(0.0, 1.0);
    let steps = 120;

    let arc = |from: f32, to: f32| {
        let mut points = Vec::with_capacity(steps + 1);
        let n = ((to - from).abs() / std::f32::consts::TAU * steps as f32).ceil() as usize;
        for i in 0..=n.max(1) {
            let a = from + (to - from) * (i as f32 / n.max(1) as f32);
            points.push(center + Vec2::angled(a) * radius);
        }
        points
    };

    // track
    painter.circle_stroke(
        center,
        radius,
        Stroke::new(
            thickness,
            Color32::from_rgba_unmultiplied(255, 255, 255, 18),
        ),
    );

    if fraction > 0.001 {
        // glow, then the stroke
        painter.add(Shape::line(
            arc(start, start + sweep),
            Stroke::new(thickness * 2.6, t::alpha(color, 26)),
        ));
        painter.add(Shape::line(
            arc(start, start + sweep),
            Stroke::new(thickness, color),
        ));
        let end = center + Vec2::angled(start + sweep) * radius;
        painter.circle_filled(end, thickness * 0.52, t::mix(color, Color32::WHITE, 0.35));
    }
}

/// A centered sparkline of signed values, used for embedding fingerprints.
pub fn sparkline(painter: &Painter, rect: Rect, values: &[f64], color: Color32) {
    if values.is_empty() {
        return;
    }
    let max = values.iter().fold(0.0_f64, |m, v| m.max(v.abs())).max(1e-9);
    let n = values.len();
    let gap = 0.8;
    let width = ((rect.width() - gap * (n.saturating_sub(1)) as f32) / n as f32).max(0.6);
    let mid = rect.center().y;
    for (i, value) in values.iter().enumerate() {
        let h = ((value.abs() / max) as f32 * rect.height() * 0.5).max(0.6);
        let x = rect.left() + i as f32 * (width + gap);
        let bar = Rect::from_min_max(
            Pos2::new(x, mid - if *value >= 0.0 { h } else { 0.0 }),
            Pos2::new(x + width, mid + if *value < 0.0 { h } else { 0.0 }),
        );
        let c = if *value < 0.0 { t::VERMILION } else { color };
        painter.rect_filled(bar, CornerRadius::same(1), t::alpha(c, 205));
    }
    painter.line_segment(
        [Pos2::new(rect.left(), mid), Pos2::new(rect.right(), mid)],
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 18)),
    );
}

/// A horizontal pill meter.
pub fn meter(painter: &Painter, rect: Rect, fraction: f32, color: Color32) {
    painter.rect_filled(
        rect,
        CornerRadius::same((rect.height() * 0.5) as u8),
        Color32::from_rgba_unmultiplied(255, 255, 255, 16),
    );
    let w = (rect.width() * fraction.clamp(0.0, 1.0)).max(1.0);
    let filled = Rect::from_min_size(rect.min, Vec2::new(w, rect.height()));
    painter.rect_filled(
        filled,
        CornerRadius::same((rect.height() * 0.5) as u8),
        color,
    );
}

/// A travelling comet along a polyline, for the pipeline's live edges.
pub fn comet(painter: &Painter, points: &[Pos2], phase: f32, color: Color32) {
    if points.len() < 2 {
        return;
    }
    let lengths: f32 = points.windows(2).map(|w| w[0].distance(w[1])).sum();
    if lengths <= 0.0 {
        return;
    }
    let head = phase * lengths;
    let mut walked = 0.0;
    for segment in points.windows(2) {
        let seg = segment[0].distance(segment[1]);
        if walked + seg >= head {
            let k = ((head - walked) / seg).clamp(0.0, 1.0);
            let pos = segment[0] + (segment[1] - segment[0]) * k;
            let dir = (segment[1] - segment[0]).normalized();
            // tail
            for i in 1..7 {
                let back = i as f32 * 0.9;
                let p = pos - dir * back;
                let a = (48.0 * (1.0 - i as f32 / 7.0)) as u8;
                painter.circle_filled(p, 2.2 - i as f32 * 0.16, t::alpha(color, a));
            }
            painter.circle_filled(pos, 2.4, t::mix(color, Color32::WHITE, 0.4));
            return;
        }
        walked += seg;
    }
}

/// A dashed polyline, used for the loop-back path.
pub fn dashed(painter: &Painter, points: &[Pos2], dash: f32, gap: f32, stroke: Stroke) {
    let mut progress = 0.0;
    let period = dash + gap;
    for segment in points.windows(2) {
        let length = segment[0].distance(segment[1]);
        let dir = (segment[1] - segment[0]).normalized();
        let mut d = 0.0;
        while d < length {
            let phase = (progress + d) % period;
            if phase < dash {
                let take = (dash - phase).min(length - d);
                painter.line_segment(
                    [segment[0] + dir * d, segment[0] + dir * (d + take)],
                    stroke,
                );
                d += take;
            } else {
                d += period - phase;
            }
        }
        progress += length;
    }
}

// ── icons (drawn, never glyphs) ─────────────────────────────────────────────

pub fn icon_play(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let h = size * 0.55;
    painter.add(Shape::convex_polygon(
        vec![
            Pos2::new(center.x - size * 0.28, center.y - h),
            Pos2::new(center.x + size * 0.42, center.y),
            Pos2::new(center.x - size * 0.28, center.y + h),
        ],
        color,
        Stroke::NONE,
    ));
}

pub fn icon_pause(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let w = size * 0.18;
    let h = size * 0.55;
    for dx in [-size * 0.22, size * 0.06] {
        painter.rect_filled(
            Rect::from_center_size(Pos2::new(center.x + dx, center.y), Vec2::new(w, h * 2.0)),
            CornerRadius::same(2),
            color,
        );
    }
}

pub fn icon_chevron(painter: &Painter, center: Pos2, size: f32, dir: f32, color: Color32) {
    // dir: -1 points left, +1 points right
    let s = size * 0.32;
    let points = if dir < 0.0 {
        vec![
            Pos2::new(center.x + s * 0.6, center.y - s),
            Pos2::new(center.x - s * 0.4, center.y),
            Pos2::new(center.x + s * 0.6, center.y + s),
        ]
    } else {
        vec![
            Pos2::new(center.x - s * 0.6, center.y - s),
            Pos2::new(center.x + s * 0.4, center.y),
            Pos2::new(center.x - s * 0.6, center.y + s),
        ]
    };
    painter.add(Shape::line(points, Stroke::new(1.8, color)));
}

pub fn icon_close(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let s = size * 0.3;
    let stroke = Stroke::new(1.8, color);
    painter.line_segment(
        [
            Pos2::new(center.x - s, center.y - s),
            Pos2::new(center.x + s, center.y + s),
        ],
        stroke,
    );
    painter.line_segment(
        [
            Pos2::new(center.x + s, center.y - s),
            Pos2::new(center.x - s, center.y + s),
        ],
        stroke,
    );
}

/// A four-point sparkle, used as the wordmark's mark.
pub fn mark(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let r = size * 0.5;
    painter.add(Shape::convex_polygon(
        vec![
            Pos2::new(center.x, center.y - r),
            Pos2::new(center.x + r * 0.22, center.y - r * 0.22),
            Pos2::new(center.x + r, center.y),
            Pos2::new(center.x + r * 0.22, center.y + r * 0.22),
            Pos2::new(center.x, center.y + r),
            Pos2::new(center.x - r * 0.22, center.y + r * 0.22),
            Pos2::new(center.x - r, center.y),
            Pos2::new(center.x - r * 0.22, center.y - r * 0.22),
        ],
        color,
        Stroke::NONE,
    ));
}

// ── text ────────────────────────────────────────────────────────────────────

/// Lay out text with explicit tracking and line height.
pub fn job(
    text: &str,
    font: FontId,
    color: Color32,
    tracking: f32,
    line_height: Option<f32>,
    wrap: f32,
) -> LayoutJob {
    let mut job = LayoutJob::single_section(
        text.to_owned(),
        TextFormat {
            font_id: font,
            color,
            extra_letter_spacing: tracking,
            line_height,
            ..Default::default()
        },
    );
    job.wrap.max_width = wrap;
    job
}

pub fn text(
    painter: &Painter,
    pos: Pos2,
    value: &str,
    font: FontId,
    color: Color32,
    tracking: f32,
) {
    let job = job(value, font, color, tracking, None, f32::INFINITY);
    let galley = painter.layout_job(job);
    painter.galley(pos, galley, color);
}

pub fn text_centered(
    painter: &Painter,
    center: Pos2,
    value: &str,
    font: FontId,
    color: Color32,
    tracking: f32,
) {
    let job = job(value, font, color, tracking, None, f32::INFINITY);
    let galley = painter.layout_job(job);
    let pos = center - galley.size() * 0.5;
    painter.galley(pos, galley, color);
}

pub fn text_right(
    painter: &Painter,
    right: Pos2,
    value: &str,
    font: FontId,
    color: Color32,
    tracking: f32,
) {
    let job = job(value, font, color, tracking, None, f32::INFINITY);
    let galley = painter.layout_job(job);
    let pos = Pos2::new(right.x - galley.size().x, right.y);
    painter.galley(pos, galley, color);
}

/// Width of a single line at the given face, for layout decisions.
pub fn measure(painter: &Painter, value: &str, font: FontId, tracking: f32) -> f32 {
    painter
        .layout_job(job(
            value,
            font,
            Color32::WHITE,
            tracking,
            None,
            f32::INFINITY,
        ))
        .size()
        .x
}

/// The small uppercase eyebrow used above sections and cards.
pub fn eyebrow(painter: &Painter, pos: Pos2, value: &str, color: Color32) {
    text(
        painter,
        pos,
        &value.to_uppercase(),
        t::body_bold(10.5),
        color,
        1.35,
    );
}

// Keep Align2 referenced for callers that need quick centering math.
pub const CENTER: Align2 = Align2::CENTER_CENTER;
