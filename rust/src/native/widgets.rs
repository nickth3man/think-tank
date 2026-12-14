//! Composed surfaces for the native window.
//!
//! Layout is computed in points and painted directly, so the same code holds at
//! any window size and pixel density. Interactive regions get an explicit
//! `Response` and an accessibility label; prose uses real egui labels so
//! wrapping and screen readers behave normally.

use egui::{
    epaint::CornerRadius, Align, Color32, CursorIcon, Id, Label, Margin, Pos2, Rect, Response,
    RichText, ScrollArea, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo, WidgetText,
};

use crate::native::motion::{self, Spring};
use crate::native::paint;
use crate::native::report::{Report, Round, Step};
use crate::native::theme as t;

#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Go(u32, Step),
    Round(u32),
    StepBy(i32),
    TogglePlay,
    SetTab(Tab),
    ToggleDrawer,
    ToggleMotion,
    Scenario(String),
    /// Dismiss the command palette without choosing anything.
    ClosePalette,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Timing,
    Evidence,
    Settings,
    Fields,
    Terms,
}

impl Tab {
    pub const ALL: [Tab; 5] = [
        Tab::Timing,
        Tab::Evidence,
        Tab::Settings,
        Tab::Fields,
        Tab::Terms,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Tab::Timing => "Timing",
            Tab::Evidence => "Sources",
            Tab::Settings => "Settings",
            Tab::Fields => "Data fields",
            Tab::Terms => "Glossary",
        }
    }
}

pub struct View<'a> {
    pub report: &'a Report,
    pub round: u32,
    pub step: Step,
    pub tab: Tab,
    pub drawer: bool,
    pub playing: bool,
    pub reduced: bool,
    /// Springs toward the selected round's score.
    pub shown_score: f32,
    /// Springs toward the final score.
    pub final_score: f32,
    /// 0..1 reveal of the inspector content after a selection change.
    pub reveal: f32,
}

pub struct Chrome {
    pub scenarios: Vec<String>,
    pub current: String,
}

// ── text helpers ────────────────────────────────────────────────────────────

#[allow(clippy::too_many_arguments)]
pub fn wrapped(
    painter: &egui::Painter,
    rect: Rect,
    value: &str,
    font: egui::FontId,
    color: Color32,
    tracking: f32,
    line_height: f32,
    max_rows: usize,
) -> f32 {
    let mut job = paint::job(
        value,
        font,
        color,
        tracking,
        Some(line_height),
        rect.width(),
    );
    job.wrap.max_rows = max_rows;
    job.wrap.break_anywhere = max_rows == 1;
    let galley = painter.layout_job(job);
    let height = galley.size().y;
    painter.with_clip_rect(rect).galley(rect.min, galley, color);
    height
}

fn line(
    painter: &egui::Painter,
    rect: Rect,
    value: &str,
    font: egui::FontId,
    color: Color32,
    tracking: f32,
) {
    let job = paint::job(value, font, color, tracking, None, rect.width());
    let galley = painter.layout_job(job);
    painter.with_clip_rect(rect).galley(
        Pos2::new(rect.left(), rect.center().y - galley.size().y * 0.5),
        galley,
        color,
    );
}

/// A pill chip. Returns the interaction response.
fn chip(ui: &mut Ui, rect: Rect, label: &str, color: Color32, style: ChipStyle) -> Response {
    let response = ui.interact(
        rect,
        ui.scope_id().with(("chip", label, rect.min.x as i32)),
        Sense::hover(),
    );
    let p = ui.painter();
    match style {
        ChipStyle::Solid => {
            p.rect_filled(rect, t::pill_radius(), t::alpha(color, 30));
            p.rect(
                rect,
                t::pill_radius(),
                Color32::TRANSPARENT,
                Stroke::new(1.0, t::alpha(color, 90)),
                StrokeKind::Inside,
            );
        }
        ChipStyle::Outline => {
            p.rect(
                rect,
                t::pill_radius(),
                Color32::TRANSPARENT,
                Stroke::new(1.0, t::alpha(color, 70)),
                StrokeKind::Inside,
            );
        }
        ChipStyle::Quiet => {
            p.rect_filled(
                rect,
                t::pill_radius(),
                Color32::from_rgba_unmultiplied(255, 255, 255, 12),
            );
        }
    }
    let text_color = if style == ChipStyle::Quiet {
        t::MUTED
    } else {
        color
    };
    paint::text_centered(p, rect.center(), label, t::body_bold(11.0), text_color, 0.9);
    response
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ChipStyle {
    Solid,
    Outline,
    Quiet,
}

fn chip_width(painter: &egui::Painter, label: &str) -> f32 {
    paint::measure(painter, label, t::body_bold(11.0), 0.9) + 18.0
}

fn verdict_label(kind: &str) -> &'static str {
    match kind {
        "converged" => "AGREED",
        "forced" => "STOPPED AT LIMIT",
        "continue" => "NEXT ROUND",
        _ => "UNKNOWN",
    }
}

/// Friendly names for the recorded example runs shown in the header.
fn scenario_display(name: &str) -> &str {
    match name {
        "converge" => "Agents agreed",
        "forced" => "Stopped at round limit",
        other => other,
    }
}

/// Plain-language explanation of a round's verdict.
fn round_reason(view: &View, round: &Round) -> String {
    let target = view.report.config.alignment_threshold;
    match round.verdict.kind.as_str() {
        "converged" => format!(
            "The score {:.2} reached the {:.2} target after {} rounds, so the debate stopped.",
            round.score, target, round.number
        ),
        "forced" => format!(
            "Round {} hit the {}-round limit, so the debate stopped even though the score {:.2} was below the {:.2} target.",
            round.number, view.report.config.max_rounds, round.score, target
        ),
        _ => format!(
            "The score {:.2} was below the {:.2} target, so the debate went to another round.",
            round.score, target
        ),
    }
}

fn icon_check(painter: &egui::Painter, center: Pos2, size: f32, color: Color32) {
    let s = size * 0.5;
    painter.add(egui::Shape::line(
        vec![
            Pos2::new(center.x - s * 0.9, center.y),
            Pos2::new(center.x - s * 0.15, center.y + s * 0.7),
            Pos2::new(center.x + s * 0.95, center.y - s * 0.7),
        ],
        Stroke::new(1.6, color),
    ));
}

fn icon_cross(painter: &egui::Painter, center: Pos2, size: f32, color: Color32) {
    let s = size * 0.4;
    let stroke = Stroke::new(1.6, color);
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

// ── header ──────────────────────────────────────────────────────────────────

pub fn header(ui: &mut Ui, rect: Rect, view: &View, chrome: &Chrome) -> Option<Action> {
    let mut action = None;
    let p = ui.painter().clone();

    paint::mark(
        &p,
        Pos2::new(rect.left() + 10.0, rect.center().y),
        17.0,
        t::BRASS,
    );
    paint::text(
        &p,
        Pos2::new(rect.left() + 26.0, rect.center().y - 9.0),
        "THINK TANK",
        t::display(15.0),
        t::INK,
        2.6,
    );

    let mut x = rect.left() + 26.0 + paint::measure(&p, "THINK TANK", t::display(15.0), 2.6) + 18.0;
    p.line_segment(
        [
            Pos2::new(x, rect.center().y - 11.0),
            Pos2::new(x, rect.center().y + 11.0),
        ],
        Stroke::new(1.0, t::HAIRLINE),
    );
    x += 18.0;

    // right cluster first, so the topic knows its budget
    let mut right = rect.right();
    let show_scenarios = rect.width() >= 700.0;
    let show_replay = rect.width() >= 560.0;
    let toggle_w = 34.0;
    let toggle = Rect::from_center_size(
        Pos2::new(right - toggle_w * 0.5, rect.center().y),
        Vec2::new(toggle_w, 26.0),
    );
    let toggle_response = ui
        .interact(toggle, ui.scope_id().with("motion-toggle"), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    toggle_response.widget_info(|| {
        WidgetInfo::labeled(
            egui::Role::CheckBox,
            true,
            if view.reduced {
                "Reduced motion on"
            } else {
                "Reduced motion off"
            },
        )
    });
    let tp = ui.painter();
    tp.rect(
        toggle,
        t::pill_radius(),
        if toggle_response.hovered() {
            t::glass(0.7)
        } else {
            t::glass(0.25)
        },
        Stroke::new(
            1.0,
            if view.reduced {
                t::alpha(t::BRASS, 120)
            } else {
                t::HAIRLINE
            },
        ),
        StrokeKind::Inside,
    );
    let wave_center = toggle.center();
    let wave_color = if view.reduced { t::BRASS } else { t::MUTED };
    for (i, h) in [3.0_f32, 6.0, 9.0, 6.0, 3.0].iter().enumerate() {
        let wx = wave_center.x - 8.0 + i as f32 * 4.0;
        tp.line_segment(
            [
                Pos2::new(wx, wave_center.y - h * 0.5),
                Pos2::new(wx, wave_center.y + h * 0.5),
            ],
            Stroke::new(1.6, wave_color),
        );
    }
    if toggle_response.has_focus() {
        paint::focus_ring(tp, toggle, t::pill_radius());
    }
    if toggle_response.clicked() {
        action = Some(Action::ToggleMotion);
    }
    right -= toggle_w + 10.0;

    if show_replay {
        let replay = "REPLAY";
        let replay_w = chip_width(&p, replay);
        let replay_rect = Rect::from_min_size(
            Pos2::new(right - replay_w, rect.center().y - 10.0),
            Vec2::new(replay_w, 20.0),
        );
        chip(ui, replay_rect, replay, t::BRASS, ChipStyle::Outline)
            .on_hover_text("A recorded example run played back through the real agent code.");
        right -= replay_w + 12.0;
    }

    if !show_scenarios {
        right = rect.right() - toggle_w - 10.0;
    }
    for name in chrome.scenarios.iter().rev() {
        if !show_scenarios {
            break;
        }
        let display = scenario_display(name);
        let w = paint::measure(&p, display, t::body_med(12.0), 0.1) + 20.0;
        let r = Rect::from_min_size(
            Pos2::new(right - w, rect.center().y - 13.0),
            Vec2::new(w, 26.0),
        );
        let selected = *name == chrome.current;
        let response = ui
            .interact(
                r,
                ui.scope_id().with(("scenario", name.as_str())),
                Sense::click(),
            )
            .on_hover_cursor(CursorIcon::PointingHand);
        response
            .widget_info(|| WidgetInfo::selected(egui::Role::RadioButton, true, selected, display));
        let sp = ui.painter();
        sp.rect(
            r,
            t::pill_radius(),
            if selected {
                t::alpha(t::BRASS, 26)
            } else {
                Color32::TRANSPARENT
            },
            Stroke::new(
                1.0,
                if selected {
                    t::alpha(t::BRASS, 110)
                } else {
                    t::HAIRLINE
                },
            ),
            StrokeKind::Inside,
        );
        paint::text_centered(
            sp,
            r.center(),
            display,
            t::body_med(12.0),
            if selected { t::BRASS } else { t::MUTED },
            0.1,
        );
        if response.has_focus() {
            paint::focus_ring(sp, r, t::pill_radius());
        }
        if response.clicked() {
            action = Some(Action::Scenario(name.clone()));
        }
        right -= w + 6.0;
    }

    let topic_right = right - 16.0;
    if topic_right > x + 40.0 {
        let rect = Rect::from_min_max(
            Pos2::new(x, rect.top()),
            Pos2::new(topic_right, rect.bottom()),
        );
        let font = t::body_med(13.5);
        let width = paint::measure(&p, &view.report.topic, font.clone(), 0.1);
        if width < rect.width() {
            line(&p, rect, &view.report.topic, font, t::INK_SOFT, 0.1);
        } else {
            wrapped(
                &p,
                Rect::from_min_max(rect.min, Pos2::new(rect.right(), rect.center().y + 9.0)),
                &view.report.topic,
                font,
                t::INK_SOFT,
                0.1,
                18.0,
                1,
            );
        }
    }

    action
}

// ── verdict band ────────────────────────────────────────────────────────────

pub fn verdict(ui: &mut Ui, rect: Rect, view: &View) -> Option<Action> {
    let mut action = None;
    let p = ui.painter().clone();
    paint::card(&p, rect, paint::CardStyle::raised());

    let synthesis = view.report.final_state.synthesis.as_ref()?;
    let converged = view.report.converged();
    let accent = if converged { t::JADE } else { t::VERMILION };
    let target = view.report.config.alignment_threshold as f32;

    let narrow = rect.width() < 560.0;
    let ring_d = (rect.height() - 40.0).clamp(96.0, 148.0);
    let ring_area = Rect::from_min_size(
        Pos2::new(rect.right() - ring_d - 34.0, rect.center().y - ring_d * 0.5),
        Vec2::splat(ring_d),
    );
    let body = if narrow {
        // No gauge at this width: the statement gets the room, the score becomes
        // a compact line next to the seal.
        Rect::from_min_max(
            rect.min + Vec2::new(20.0, 16.0),
            Pos2::new(rect.right() - 20.0, rect.bottom() - 52.0),
        )
    } else {
        Rect::from_min_max(
            rect.min + Vec2::new(26.0, 20.0),
            Pos2::new(ring_area.left() - 26.0, rect.bottom() - 18.0),
        )
    };

    paint::mark(
        &p,
        Pos2::new(body.left() + 4.0, body.top() + 8.0),
        9.0,
        t::BRASS,
    );
    paint::eyebrow(
        &p,
        Pos2::new(body.left() + 16.0, body.top() + 1.0),
        "the answer",
        t::BRASS,
    );
    let eyebrow_w = paint::measure(&p, "THE ANSWER", t::body_bold(11.0), 1.35);
    paint::rule(
        &p,
        body.left() + 16.0 + eyebrow_w + 12.0,
        body.right(),
        body.top() + 8.0,
        30,
    );

    let text_rect = Rect::from_min_max(
        Pos2::new(body.left(), body.top() + 26.0),
        Pos2::new(
            body.right(),
            if narrow {
                body.bottom()
            } else {
                body.bottom() - 32.0
            },
        ),
    );
    let mut size: f32 = if body.width() > 620.0 {
        31.0
    } else if body.width() > 460.0 {
        26.0
    } else {
        21.0
    };
    let (size, rows) = loop {
        let lh = (size * 1.24).round();
        let mut probe = paint::job(
            &synthesis.content,
            t::display(size),
            t::INK,
            -0.5,
            Some(lh),
            text_rect.width(),
        );
        // Measure the whole statement, not a capped preview, so the loop can
        // tell the difference between "fits" and "ends in an ellipsis".
        probe.wrap.max_rows = usize::MAX;
        probe.wrap.break_anywhere = false;
        let full = p.layout_job(probe).size().y;
        let allowed = (text_rect.height() / lh).floor().max(1.0) as usize;
        if full <= text_rect.height() || size <= 14.0 {
            break (size, allowed);
        }
        size -= 1.0;
    };
    let lh = (size * 1.24).round();
    wrapped(
        &p,
        text_rect,
        &synthesis.content,
        t::display(size),
        t::INK,
        -0.5,
        lh,
        rows,
    );

    let seal = if converged {
        "AGREED"
    } else {
        "STOPPED AT LIMIT"
    };
    let seal_w = chip_width(&p, seal);
    let seal_y = if narrow {
        rect.bottom() - 40.0
    } else {
        body.bottom() - 23.0
    };
    let seal_rect = Rect::from_min_size(Pos2::new(body.left(), seal_y), Vec2::new(seal_w, 22.0));
    chip(ui, seal_rect, seal, accent, ChipStyle::Solid);

    if narrow {
        paint::text(
            &p,
            Pos2::new(seal_rect.right() + 12.0, seal_rect.center().y - 6.0),
            &format!("{:.2} score · target {:.2}", view.final_score, target),
            t::mono(11.0),
            t::MUTED,
            0.3,
        );
    } else {
        let outcome = if converged {
            format!(
                "Score {:.2} reached the {:.2} target after {} rounds, so the debate stopped.",
                synthesis.alignment_score, target, synthesis.rounds_taken
            )
        } else {
            format!(
                "Stopped at the {}-round limit; the score {:.2} was below the {:.2} target.",
                view.report.config.max_rounds, synthesis.alignment_score, target
            )
        };
        paint::text(
            &p,
            Pos2::new(seal_rect.right() + 14.0, seal_rect.center().y - 6.0),
            &outcome,
            t::body(12.0),
            t::MUTED,
            0.1,
        );
    }

    if !narrow {
        let center = ring_area.center();
        let radius = ring_area.width() * 0.5 - 10.0;
        paint::ring(&p, center, radius, 9.0, view.final_score, accent);
        paint::text_centered(
            &p,
            center - Vec2::new(0.0, 8.0),
            &format!("{:.2}", view.final_score),
            t::mono_bold(30.0),
            t::INK,
            -1.2,
        );
        paint::text_centered(
            &p,
            center + Vec2::new(0.0, 18.0),
            "SCORE",
            t::body_bold(9.5),
            t::FAINT,
            1.5,
        );
        let angle = -std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * target.clamp(0.0, 1.0);
        let a = center + Vec2::angled(angle) * (radius - 12.0);
        let b = center + Vec2::angled(angle) * (radius + 12.0);
        p.line_segment([a, b], Stroke::new(1.5, t::alpha(t::BRASS, 150)));
        paint::text_centered(
            &p,
            Pos2::new(ring_area.center().x, ring_area.bottom() + 8.0),
            &format!("target {:.2}", target),
            t::mono(11.0),
            t::FAINT,
            0.4,
        );
    }

    let hit = if narrow { rect } else { ring_area };
    let response = ui
        .interact(hit, ui.scope_id().with("verdict-ring"), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    response.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, "Open the final answer"));
    if response.clicked() {
        action = Some(Action::Go(view.report.last_round(), Step::Final));
    }
    action
}

// ── transport ───────────────────────────────────────────────────────────────

pub fn transport(ui: &mut Ui, rect: Rect, view: &View) -> Option<Action> {
    let mut action = None;
    let p = ui.painter().clone();

    let button = |ui: &mut Ui, center: Pos2, size: f32, label: &str| {
        let r = Rect::from_center_size(center, Vec2::splat(size));
        let response = ui
            .interact(r, ui.scope_id().with(("transport", label)), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        response.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, label));
        response
    };

    let play_center = Pos2::new(rect.left() + 17.0, rect.center().y);
    let play = button(
        ui,
        play_center,
        34.0,
        if view.playing { "Pause" } else { "Play" },
    );
    let hovered = motion::hovered_amount(ui.ctx(), play.id, play.hovered());
    let fill = t::mix(t::BRASS_DIM, t::BRASS, hovered);
    ui.painter().circle(
        play_center,
        16.0,
        fill,
        Stroke::new(1.0, t::alpha(t::BRASS, 160)),
    );
    if view.playing {
        paint::icon_pause(ui.painter(), play_center, 13.0, t::BG_DEEP);
    } else {
        paint::icon_play(ui.painter(), play_center, 13.0, t::BG_DEEP);
    }
    if play.has_focus() {
        paint::focus_ring(ui.painter(), play.rect, t::pill_radius());
    }
    if play.clicked() {
        action = Some(Action::TogglePlay);
    }

    let prev = button(
        ui,
        Pos2::new(rect.left() + 48.0, rect.center().y),
        28.0,
        "Previous step",
    );
    paint::icon_chevron(ui.painter(), prev.rect.center(), 13.0, -1.0, t::MUTED);
    if prev.has_focus() {
        paint::focus_ring(ui.painter(), prev.rect, t::pill_radius());
    }
    if prev.clicked() {
        action = Some(Action::StepBy(-1));
    }
    let next = button(
        ui,
        Pos2::new(rect.left() + 76.0, rect.center().y),
        28.0,
        "Next step",
    );
    paint::icon_chevron(ui.painter(), next.rect.center(), 13.0, 1.0, t::MUTED);
    if next.has_focus() {
        paint::focus_ring(ui.painter(), next.rect, t::pill_radius());
    }
    if next.clicked() {
        action = Some(Action::StepBy(1));
    }

    let mut x = rect.left() + 100.0;
    for round in &view.report.rounds {
        let label = format!("R{}", round.number);
        let w = paint::measure(&p, &label, t::mono_bold(11.5), 0.3) + 18.0;
        if x + w > rect.right() - 50.0 {
            break;
        }
        let r = Rect::from_min_size(Pos2::new(x, rect.center().y - 12.0), Vec2::new(w, 24.0));
        let selected = round.number == view.round;
        let response = ui
            .interact(
                r,
                ui.scope_id().with(("round", round.number)),
                Sense::click(),
            )
            .on_hover_cursor(CursorIcon::PointingHand);
        response.widget_info(|| {
            WidgetInfo::selected(
                egui::Role::Tab,
                true,
                selected,
                format!("Round {}", round.number),
            )
        });
        ui.painter().rect(
            r,
            t::pill_radius(),
            if selected {
                t::alpha(t::BRASS, 30)
            } else {
                Color32::TRANSPARENT
            },
            Stroke::new(
                1.0,
                if selected {
                    t::alpha(t::BRASS, 120)
                } else {
                    t::HAIRLINE
                },
            ),
            StrokeKind::Inside,
        );
        paint::text_centered(
            ui.painter(),
            r.center(),
            &label,
            t::mono_bold(11.5),
            if selected { t::BRASS } else { t::MUTED },
            0.3,
        );
        if response.has_focus() {
            paint::focus_ring(ui.painter(), r, t::pill_radius());
        }
        if response.clicked() {
            action = Some(Action::Round(round.number));
        }
        x += w + 6.0;
    }

    let seq = Sequence::new(view.report);
    let position = seq
        .position(view.round, view.step)
        .map(|i| format!("{:02}/{:02}", i + 1, seq.len()))
        .unwrap_or_default();
    paint::text_right(
        ui.painter(),
        Pos2::new(rect.right(), rect.center().y - 7.0),
        &position,
        t::mono(11.0),
        t::FAINT,
        0.6,
    );

    action
}

// ── rail ────────────────────────────────────────────────────────────────────

pub struct Sequence {
    pub items: Vec<(u32, Step)>,
}

impl Sequence {
    pub fn new(report: &Report) -> Self {
        let mut items = Vec::new();
        for round in &report.rounds {
            for step in Step::ALL {
                items.push((round.number, step));
            }
        }
        items.push((report.last_round(), Step::Final));
        Self { items }
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn position(&self, round: u32, step: Step) -> Option<usize> {
        self.items
            .iter()
            .position(|(r, s)| *r == round && *s == step)
    }
}

pub fn preview(round: &Round, step: Step) -> String {
    match step {
        Step::Researcher => round
            .artifacts
            .claims
            .first()
            .map(|c| c.content.clone())
            .unwrap_or_default(),
        Step::Skeptic => round
            .artifacts
            .challenges
            .first()
            .map(|c| format!("{} — {}", stance_display(c.stance.as_str()), c.content))
            .unwrap_or_default(),
        Step::Visionary => round
            .artifacts
            .lateral_ideas
            .first()
            .map(|c| c.content.clone())
            .unwrap_or_default(),
        Step::Synthesizer => round
            .artifacts
            .synthesis_attempts
            .first()
            .map(|c| c.content.clone())
            .unwrap_or_default(),
        Step::Arbiter => format!(
            "score {:.2} · {}",
            round.score,
            verdict_label(&round.verdict.kind).to_lowercase()
        ),
        Step::Final => String::new(),
    }
}

fn stance_display(stance: &str) -> &str {
    match stance {
        "oppose" => "Disagrees",
        "support" => "Agrees",
        "refine" => "Partly agrees",
        other => other,
    }
}

fn count_for(round: &Round, step: Step) -> String {
    match step {
        Step::Researcher => format!(
            "{} finding{}",
            round.artifacts.claims.len(),
            if round.artifacts.claims.len() == 1 {
                ""
            } else {
                "s"
            }
        ),
        Step::Skeptic => format!(
            "{} challenge{}",
            round.artifacts.challenges.len(),
            if round.artifacts.challenges.len() == 1 {
                ""
            } else {
                "s"
            }
        ),
        Step::Visionary => format!(
            "{} idea{}",
            round.artifacts.lateral_ideas.len(),
            if round.artifacts.lateral_ideas.len() == 1 {
                ""
            } else {
                "s"
            }
        ),
        Step::Synthesizer => format!(
            "{} draft{}",
            round.artifacts.synthesis_attempts.len(),
            if round.artifacts.synthesis_attempts.len() == 1 {
                ""
            } else {
                "s"
            }
        ),
        Step::Arbiter => format!("score {:.2}", round.score),
        Step::Final => String::new(),
    }
}

pub fn rail(ui: &mut Ui, rect: Rect, view: &View) -> Option<Action> {
    let mut action = None;

    let eyebrow_row = Rect::from_min_size(rect.min, Vec2::new(rect.width(), 16.0));
    paint::eyebrow(
        ui.painter(),
        Pos2::new(eyebrow_row.left() + 2.0, eyebrow_row.top()),
        "the debate · round by round",
        t::MUTED,
    );
    let head = Rect::from_min_size(
        Pos2::new(rect.left(), eyebrow_row.bottom() + 2.0),
        Vec2::new(rect.width(), 34.0),
    );
    if let Some(act) = transport(ui, head, view) {
        action = Some(act);
    }

    let list = Rect::from_min_max(Pos2::new(rect.left(), head.bottom() + 8.0), rect.max);
    let row_h = 32.0;
    let round_head_h = 30.0;

    let mut rail_child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(list)
            .layout(egui::Layout::top_down(egui::Align::LEFT)),
    );
    let rail_out = ScrollArea::vertical()
        .id_salt("rail")
        .auto_shrink([false, false])
        .max_height(list.height())
        .show(&mut rail_child, |ui| {
            ui.set_width(list.width());
            let width = ui.available_width();
            for round in &view.report.rounds {
                let (head_rect, _) =
                    ui.allocate_exact_size(Vec2::new(width, round_head_h), Sense::hover());
                paint::text(
                    ui.painter(),
                    Pos2::new(head_rect.left() + 2.0, head_rect.top() + 8.0),
                    &format!("ROUND {}", round.number),
                    t::mono_bold(11.5),
                    t::FAINT,
                    1.2,
                );
                let chip_label = verdict_label(&round.verdict.kind);
                let color = t::verdict_color(&round.verdict.kind);
                let w = chip_width(ui.painter(), chip_label);
                let chip_rect = Rect::from_min_size(
                    Pos2::new(head_rect.left() + 74.0, head_rect.top() + 5.0),
                    Vec2::new(w, 18.0),
                );
                chip(ui, chip_rect, chip_label, color, ChipStyle::Outline);
                paint::text_right(
                    ui.painter(),
                    Pos2::new(head_rect.right() - 2.0, head_rect.top() + 6.0),
                    &format!("{:.2}", round.score),
                    t::mono_bold(12.0),
                    t::INK_SOFT,
                    -0.2,
                );

                let steps: Vec<Step> = if round.number == view.report.last_round() {
                    Step::ALL
                        .iter()
                        .copied()
                        .chain(std::iter::once(Step::Final))
                        .collect()
                } else {
                    Step::ALL.to_vec()
                };
                for step in steps {
                    let (row, response) =
                        ui.allocate_exact_size(Vec2::new(width, row_h), Sense::click());
                    let response = response.on_hover_cursor(CursorIcon::PointingHand);
                    let selected = round.number == view.round && step == view.step;
                    response.widget_info(|| {
                        WidgetInfo::selected(
                            egui::Role::Button,
                            true,
                            selected,
                            format!("Round {} {}", round.number, step.name()),
                        )
                    });
                    let hover = motion::hovered_amount(ui.ctx(), response.id, response.hovered());
                    let lit =
                        ui.ctx()
                            .animate_bool_with_time(response.id.with("lit"), selected, 0.18);
                    let color = if step == Step::Final {
                        t::verdict_color(&round.verdict.kind)
                    } else {
                        t::agent_color(step.id())
                    };
                    let p = ui.painter();
                    if hover > 0.01 || lit > 0.01 {
                        let amount = (0.55 * hover + 0.45 * lit).clamp(0.0, 1.0);
                        p.rect_filled(
                            row.shrink2(Vec2::new(0.0, 1.0)),
                            CornerRadius::same(7),
                            t::mix(
                                Color32::from_rgba_unmultiplied(255, 255, 255, 8),
                                t::alpha(color, 34),
                                lit,
                            )
                            .gamma_multiply(amount),
                        );
                    }
                    if lit > 0.01 {
                        let spine = Rect::from_min_max(
                            Pos2::new(row.left(), row.top() + 5.0),
                            Pos2::new(row.left() + 2.0, row.bottom() - 5.0),
                        );
                        p.rect_filled(
                            spine,
                            CornerRadius::same(1),
                            t::alpha(color, (235.0 * lit) as u8),
                        );
                    }
                    let dot = Pos2::new(row.left() + 13.0, row.center().y);
                    p.circle_filled(
                        dot,
                        if step == Step::Final { 4.2 } else { 3.0 },
                        t::alpha(color, if selected { 255 } else { 150 }),
                    );
                    if selected {
                        p.circle_stroke(dot, 7.0, Stroke::new(1.0, t::alpha(color, 90)));
                    }
                    let name_color = if selected {
                        t::INK
                    } else if hover > 0.5 {
                        t::INK_SOFT
                    } else {
                        t::alpha(color, 220)
                    };
                    paint::text(
                        p,
                        Pos2::new(row.left() + 24.0, row.center().y - 8.0),
                        step.name(),
                        t::body_bold(12.5),
                        name_color,
                        0.05,
                    );
                    let count = if step == Step::Final {
                        String::new()
                    } else {
                        count_for(round, step)
                    };
                    paint::text_right(
                        p,
                        Pos2::new(row.right() - 4.0, row.center().y - 7.0),
                        &count,
                        t::mono(11.0),
                        t::alpha(t::FAINT, if selected { 255 } else { 170 }),
                        0.2,
                    );
                    if response.has_focus() {
                        paint::focus_ring(p, row, CornerRadius::same(7));
                    }
                    if response.clicked() {
                        action = Some(Action::Go(round.number, step));
                    }
                }

                let (gap_rect, _) = ui.allocate_exact_size(Vec2::new(width, 8.0), Sense::hover());
                paint::rule(
                    ui.painter(),
                    gap_rect.left() + 2.0,
                    gap_rect.right() - 2.0,
                    gap_rect.center().y,
                    16,
                );
            }
            ui.allocate_space(Vec2::new(width, 4.0));
        });
    if rail_out.content_size.y > rail_out.inner_rect.height() + 1.0 {
        let fade_h = 30.0;
        paint::fade_bottom(
            ui.painter(),
            Rect::from_min_size(
                Pos2::new(list.left(), list.bottom() - fade_h),
                Vec2::new(list.width(), fade_h),
            ),
            t::BG,
        );
    }

    action
}

// ── pipeline ────────────────────────────────────────────────────────────────

pub fn pipeline(ui: &mut Ui, rect: Rect, view: &View) -> Option<Action> {
    if rect.width() < 560.0 {
        return pipeline_stacked(ui, rect, view);
    }
    let mut action = None;
    let p = ui.painter().clone();
    paint::card(&p, rect, paint::CardStyle::panel());

    let round = view.report.round(view.round)?;

    let inner = rect.shrink2(Vec2::new(18.0, 14.0));
    paint::eyebrow(&p, inner.min, "process", t::MUTED);
    let hint = if round.verdict.kind == "continue" {
        "score below the target — the Arbiter sends the debate round again"
    } else if round.verdict.kind == "converged" {
        "score reached the target — the Arbiter stops the debate"
    } else {
        "round limit reached — the Arbiter has to stop the debate"
    };
    let eyebrow_w = paint::measure(&p, "PROCESS", t::body_bold(11.0), 1.35);
    paint::text(
        &p,
        Pos2::new(inner.left() + eyebrow_w + 14.0, inner.top() + 1.0),
        hint,
        t::body(12.0),
        t::FAINT,
        0.1,
    );

    let top = inner.top() + 26.0;
    let node_h = 46.0;
    let gap = 18.0;
    let n = Step::ALL.len() as f32;
    let node_w = ((inner.width() - gap * (n - 1.0)) / n).clamp(64.0, 132.0);
    let total = node_w * n + gap * (n - 1.0);
    let x0 = inner.center().x - total * 0.5;
    let mid_y = top + node_h * 0.5;

    let mut centers = Vec::new();
    for i in 0..Step::ALL.len() {
        let x = x0 + i as f32 * (node_w + gap);
        centers.push(Pos2::new(x + node_w * 0.5, mid_y));
    }

    let idx = view.step.index();
    let done = |i: usize| view.step == Step::Final || i < idx;
    let active = |i: usize| view.step != Step::Final && i == idx;

    for i in 0..Step::ALL.len() - 1 {
        let a = Pos2::new(centers[i].x + node_w * 0.5, mid_y);
        let b = Pos2::new(centers[i + 1].x - node_w * 0.5, mid_y);
        let lit = done(i) || active(i);
        let stroke = Stroke::new(
            if lit { 1.6 } else { 1.0 },
            if lit {
                t::alpha(t::MUTED, 190)
            } else {
                t::HAIRLINE
            },
        );
        p.line_segment([a, b], stroke);
        p.add(egui::Shape::convex_polygon(
            vec![
                Pos2::new(b.x - 4.0, b.y - 3.4),
                Pos2::new(b.x, b.y),
                Pos2::new(b.x - 4.0, b.y + 3.4),
            ],
            stroke.color,
            Stroke::NONE,
        ));
        if active(i) && !view.reduced {
            let phase = motion::phase(ui.ctx(), 1.9);
            paint::comet(&p, &[a, b], phase, t::BRASS);
        }
    }

    for (i, step) in Step::ALL.iter().enumerate() {
        let is_active = active(i);
        let is_done = done(i);
        let color = t::agent_color(step.id());
        let r = Rect::from_center_size(centers[i], Vec2::new(node_w, node_h));
        let response = ui
            .interact(r, ui.scope_id().with(("pipe", step.id())), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        response.widget_info(|| {
            WidgetInfo::selected(
                egui::Role::Button,
                true,
                is_active,
                format!("Round {} {}", view.round, step.name()),
            )
        });
        let hover = motion::hovered_amount(ui.ctx(), response.id, response.hovered());
        let glow = ui
            .ctx()
            .animate_bool_with_time(response.id.with("glow"), is_active, 0.22);

        if glow > 0.01 {
            p.add(
                egui::epaint::Shadow {
                    offset: [0, 0],
                    blur: (18.0 * glow) as u8,
                    spread: 0,
                    color: t::alpha(color, (70.0 * glow) as u8),
                }
                .as_shape(r, CornerRadius::same(10)),
            );
        }
        let fill = if is_active {
            t::mix(t::glass(0.4), t::alpha(color, 46), glow)
        } else if is_done {
            t::alpha(color, 22)
        } else {
            Color32::from_rgba_unmultiplied(255, 255, 255, 10)
        };
        let border = if is_active {
            t::alpha(color, 210)
        } else if hover > 0.4 {
            t::alpha(color, 120)
        } else if is_done {
            t::alpha(color, 90)
        } else {
            t::HAIRLINE
        };
        p.rect(
            r,
            CornerRadius::same(10),
            fill,
            Stroke::new(if is_active { 1.4 } else { 1.0 }, border),
            StrokeKind::Inside,
        );
        paint::text(
            &p,
            Pos2::new(r.left() + 10.0, r.top() + 9.0),
            step.name(),
            t::body_bold(11.5),
            if is_active || is_done {
                t::INK
            } else {
                t::MUTED
            },
            0.1,
        );
        paint::text(
            &p,
            Pos2::new(r.left() + 10.0, r.top() + 25.0),
            &count_for(round, *step),
            t::mono(11.0),
            t::alpha(color, if is_active || is_done { 235 } else { 150 }),
            0.2,
        );
        if is_active {
            let breathe = 0.5 + 0.5 * (motion::time(ui.ctx()) as f32 * 2.2).sin();
            p.circle_filled(
                Pos2::new(r.right() - 12.0, r.top() + 14.0),
                2.4,
                t::alpha(color, (140.0 + 100.0 * breathe) as u8),
            );
        }
        if response.has_focus() {
            paint::focus_ring(&p, r, CornerRadius::same(10));
        }
        if response.clicked() {
            action = Some(Action::Go(view.round, *step));
        }
    }

    let again = round.verdict.kind == "continue";
    let y_bottom = top + node_h + 20.0;
    let loop_points = vec![
        Pos2::new(centers[4].x, top + node_h),
        Pos2::new(centers[4].x, y_bottom),
        Pos2::new(centers[0].x, y_bottom),
        Pos2::new(centers[0].x, top + node_h + 2.0),
    ];
    paint::dashed(
        &p,
        &loop_points,
        5.0,
        5.0,
        Stroke::new(
            1.2,
            if again {
                t::alpha(t::BRASS, 190)
            } else {
                t::HAIRLINE
            },
        ),
    );
    let reason = if again {
        format!(
            "AGAIN — score {:.2} is below the {:.2} target",
            round.score, view.report.config.alignment_threshold
        )
    } else if round.verdict.kind == "forced" {
        "AGAIN — blocked by the round limit".to_owned()
    } else {
        "AGAIN — not needed this round".to_owned()
    };
    let job = paint::job(
        &reason,
        t::mono(11.0),
        if again { t::BRASS } else { t::FAINT },
        0.3,
        None,
        f32::INFINITY,
    );
    let galley = p.layout_job(job);
    let bubble = Rect::from_center_size(
        Pos2::new((centers[0].x + centers[4].x) * 0.5, y_bottom),
        galley.size() + Vec2::new(16.0, 8.0),
    );
    p.rect_filled(bubble, t::pill_radius(), t::BG);
    p.rect(
        bubble,
        t::pill_radius(),
        Color32::TRANSPARENT,
        Stroke::new(
            1.0,
            if again {
                t::alpha(t::BRASS, 70)
            } else {
                t::HAIRLINE
            },
        ),
        StrokeKind::Inside,
    );
    p.galley(bubble.center() - galley.size() * 0.5, galley, t::BRASS);

    if !again {
        let exit_y = mid_y;
        let start = Pos2::new(centers[4].x + node_w * 0.5, exit_y - 24.0);
        let end = Pos2::new(inner.right() - 4.0, exit_y - 24.0);
        if end.x > start.x + 20.0 {
            p.line_segment([start, end], Stroke::new(1.4, t::alpha(t::JADE, 200)));
            paint::text_right(
                &p,
                Pos2::new(end.x, exit_y - 46.0),
                if view.report.converged() {
                    "STOP — agreed"
                } else {
                    "STOP — round limit"
                },
                t::mono(11.0),
                t::verdict_color(&round.verdict.kind),
                0.4,
            );
        }
    }

    action
}

/// Vertical pipeline for windows where five nodes cannot sit side by side.
fn pipeline_stacked(ui: &mut Ui, rect: Rect, view: &View) -> Option<Action> {
    let mut action = None;
    let p = ui.painter().clone();
    paint::card(&p, rect, paint::CardStyle::panel());
    let inner = rect.shrink2(Vec2::new(16.0, 12.0));
    let round = view.report.round(view.round)?;
    paint::eyebrow(&p, inner.min, "process", t::MUTED);
    let again = round.verdict.kind == "continue";
    paint::text_right(
        &p,
        Pos2::new(inner.right(), inner.top() + 1.0),
        if again {
            "goes to another round"
        } else if round.verdict.kind == "converged" {
            "stops: agreed"
        } else {
            "stops: round limit"
        },
        t::mono(11.0),
        if again { t::BRASS } else { t::JADE },
        0.3,
    );

    let top = inner.top() + 22.0;
    let list = Step::ALL
        .iter()
        .copied()
        .chain(std::iter::once(Step::Final));
    let count = 6.0;
    let row_h = ((inner.bottom() - top - 16.0) / count).clamp(20.0, 30.0);
    let idx = view.step.index();
    let spine_x = inner.left() + 7.0;
    p.line_segment(
        [
            Pos2::new(spine_x, top + 6.0),
            Pos2::new(spine_x, top + row_h * 5.0 + 6.0),
        ],
        Stroke::new(1.0, t::HAIRLINE),
    );
    for (i, step) in list.enumerate() {
        let y = top + i as f32 * row_h;
        let row = Rect::from_min_size(Pos2::new(inner.left(), y), Vec2::new(inner.width(), row_h));
        let color = if step == Step::Final {
            t::verdict_color(&round.verdict.kind)
        } else {
            t::agent_color(step.id())
        };
        let selected = step == view.step;
        let response = ui
            .interact(
                row,
                ui.scope_id().with(("stack-pipe", step.id())),
                Sense::click(),
            )
            .on_hover_cursor(CursorIcon::PointingHand);
        response.widget_info(|| {
            WidgetInfo::selected(
                egui::Role::Button,
                true,
                selected,
                format!("Round {} {}", view.round, step.name()),
            )
        });
        if selected {
            p.rect_filled(row, CornerRadius::same(6), t::alpha(color, 30));
        }
        let active = step != Step::Final && i == idx;
        p.circle_filled(
            Pos2::new(spine_x, row.center().y),
            if active { 4.0 } else { 3.0 },
            t::alpha(color, if selected || active { 255 } else { 140 }),
        );
        paint::text(
            &p,
            Pos2::new(spine_x + 12.0, row.center().y - 7.0),
            step.name(),
            t::body_bold(11.5),
            if selected {
                t::INK
            } else {
                t::alpha(color, 220)
            },
            0.05,
        );
        paint::text_right(
            &p,
            Pos2::new(row.right() - 4.0, row.center().y - 6.5),
            &count_for(round, step),
            t::mono(11.0),
            t::FAINT,
            0.2,
        );
        if response.has_focus() {
            paint::focus_ring(&p, row, CornerRadius::same(6));
        }
        if response.clicked() {
            action = Some(Action::Go(view.round, step));
        }
    }
    action
}

// ── score ledger ────────────────────────────────────────────────────────────

pub fn score_ledger(ui: &mut Ui, rect: Rect, view: &View) -> Option<Action> {
    let round = view.report.round(view.round)?;
    let p = ui.painter().clone();
    paint::card(&p, rect, paint::CardStyle::panel());
    let inner = rect.shrink2(Vec2::new(18.0, 14.0));

    let eyebrow = if round.verdict.kind == "continue" {
        "why it continues"
    } else {
        "why it stopped"
    };
    paint::eyebrow(&p, inner.min, eyebrow, t::MUTED);
    let chip_label = verdict_label(&round.verdict.kind);
    let color = t::verdict_color(&round.verdict.kind);
    let w = chip_width(&p, chip_label);
    let title_w = paint::measure(&p, &eyebrow.to_uppercase(), t::body_bold(11.0), 1.35);
    let chip_rect = Rect::from_min_size(
        Pos2::new(inner.left() + title_w + 12.0, inner.top() - 1.0),
        Vec2::new(w, 18.0),
    );
    chip(ui, chip_rect, chip_label, color, ChipStyle::Outline);

    let parts = &round.score_parts;
    let weights = &parts.weights;
    let bar = Rect::from_min_size(
        Pos2::new(inner.left(), inner.top() + 24.0),
        Vec2::new(inner.width(), 8.0),
    );
    let sem = (view.shown_score * weights.semantic as f32).clamp(0.0, 1.0);
    let opp = (view.shown_score * weights.opposition as f32).clamp(0.0, 1.0);
    paint::meter(
        &p,
        bar,
        1.0,
        Color32::from_rgba_unmultiplied(255, 255, 255, 10),
    );
    let sem_w = bar.width() * sem;
    let opp_w = bar.width() * opp;
    if sem_w > 0.5 {
        p.rect_filled(
            Rect::from_min_size(bar.min, Vec2::new(sem_w.max(1.0), bar.height())),
            CornerRadius::same(4),
            t::COBALT,
        );
    }
    if opp_w > 0.5 {
        p.rect_filled(
            Rect::from_min_size(
                Pos2::new(bar.left() + sem_w + 2.0, bar.top()),
                Vec2::new(opp_w.max(1.0), bar.height()),
            ),
            CornerRadius::same(4),
            t::BRASS,
        );
    }

    let mut y = bar.bottom() + 14.0;
    let row_h = 22.0;
    let label_w = (inner.width() * 0.46).max(120.0);
    let rows = [
        (
            "steady position",
            format!("{:.2}", parts.semantic_alignment),
            format!("× {:.2}", weights.semantic),
            format!("{:.2}", parts.semantic_term),
            t::COBALT,
        ),
        (
            "little opposition",
            format!("{:.2}", 1.0 - parts.opposition_ratio),
            format!("× {:.2}", weights.opposition),
            format!("{:.2}", parts.opposition_term),
            t::BRASS,
        ),
    ];
    for (label, value, weight, term, hue) in rows {
        p.circle_filled(Pos2::new(inner.left() + 3.0, y + 8.0), 3.0, hue);
        paint::text(
            &p,
            Pos2::new(inner.left() + 12.0, y),
            label,
            t::body(12.0),
            t::INK_SOFT,
            0.05,
        );
        paint::text_right(
            &p,
            Pos2::new(inner.left() + label_w, y),
            &value,
            t::mono(11.5),
            t::MUTED,
            0.2,
        );
        paint::text_right(
            &p,
            Pos2::new(inner.left() + label_w + 52.0, y),
            &weight,
            t::mono(11.0),
            t::FAINT,
            0.2,
        );
        paint::text_right(
            &p,
            Pos2::new(inner.right(), y),
            &term,
            t::mono_bold(12.0),
            t::INK,
            0.2,
        );
        y += row_h;
    }

    paint::rule(&p, inner.left(), inner.right(), y + 2.0, 40);
    y += 10.0;
    paint::text(
        &p,
        Pos2::new(inner.left(), y + 6.0),
        "SCORE",
        t::body_bold(10.0),
        t::MUTED,
        1.2,
    );
    paint::text_right(
        &p,
        Pos2::new(inner.right(), y - 4.0),
        &format!("{:.2}", view.shown_score),
        t::mono_bold(24.0),
        t::INK,
        -0.8,
    );

    let checks_y = y + 40.0;
    let threshold = view.report.config.alignment_threshold;
    let hit_limit = round.number >= view.report.config.max_rounds;
    let checks = [
        (
            round.score >= threshold,
            format!("score {:.2} vs target {:.2}", round.score, threshold),
        ),
        (
            round.number >= view.report.config.min_rounds,
            format!(
                "rounds {} / min {}",
                round.number, view.report.config.min_rounds
            ),
        ),
        (
            !hit_limit,
            format!(
                "limit {} {}",
                view.report.config.max_rounds,
                if hit_limit { "reached" } else { "not reached" }
            ),
        ),
    ];
    let mut cx = inner.left();
    for (ok, text) in checks {
        let w = paint::measure(&p, &text, t::mono(11.0), 0.2) + 30.0;
        if cx + w > inner.right() {
            break;
        }
        let r = Rect::from_min_size(Pos2::new(cx, checks_y), Vec2::new(w, 20.0));
        p.rect(
            r,
            t::pill_radius(),
            Color32::from_rgba_unmultiplied(255, 255, 255, 8),
            Stroke::new(1.0, t::HAIRLINE),
            StrokeKind::Inside,
        );
        if ok {
            icon_check(&p, Pos2::new(r.left() + 11.0, r.center().y), 10.0, t::JADE);
        } else {
            icon_cross(&p, Pos2::new(r.left() + 11.0, r.center().y), 10.0, t::BRASS);
        }
        paint::text(
            &p,
            Pos2::new(r.left() + 20.0, r.center().y - 6.5),
            &text,
            t::mono(11.0),
            if ok { t::MUTED } else { t::INK_SOFT },
            0.2,
        );
        cx += w + 6.0;
    }

    None
}

// ── provenance ──────────────────────────────────────────────────────────────

/// Where this run came from: the receipt that stops the UI from looking invented.
fn provenance_card(ui: &mut Ui, view: &View) {
    let report = view.report;
    let chat = report
        .providers
        .chat
        .as_ref()
        .map(|p| format!("{} · {}", p.name, p.default_model))
        .unwrap_or_else(|| "—".to_owned());
    let embedding = report
        .providers
        .embedding
        .as_ref()
        .map(|p| format!("{} · {}", p.name, p.model))
        .unwrap_or_else(|| "—".to_owned());
    let rows = [
        (
            "example",
            format!(
                "{} · {}",
                report.source.kind,
                report
                    .source
                    .scenario
                    .as_deref()
                    .map(scenario_display)
                    .unwrap_or_default()
            ),
        ),
        ("ai model", chat),
        ("embedding", embedding),
        (
            "run id",
            report
                .run_id
                .chars()
                .rev()
                .take(12)
                .collect::<String>()
                .chars()
                .rev()
                .collect(),
        ),
        (
            "generated",
            report
                .generated_at
                .split('T')
                .nth(1)
                .map(|value| value.trim_end_matches('Z').to_owned())
                .unwrap_or_else(|| report.generated_at.clone()),
        ),
    ];

    egui::Frame::new()
        .fill(t::glass(0.32))
        .stroke(Stroke::new(1.0, t::HAIRLINE))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            let (head, _) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 14.0), Sense::hover());
            paint::eyebrow(ui.painter(), head.min, "run details", t::MUTED);
            ui.add_space(4.0);
            for (key, value) in rows {
                let (row, _) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width(), 19.0), Sense::hover());
                paint::text(
                    ui.painter(),
                    Pos2::new(row.left(), row.center().y - 7.0),
                    key,
                    t::body_bold(10.0),
                    t::FAINT,
                    1.1,
                );
                wrapped(
                    ui.painter(),
                    Rect::from_min_max(
                        Pos2::new(row.left() + 74.0, row.top()),
                        Pos2::new(row.right(), row.bottom()),
                    ),
                    &value,
                    t::mono(10.5),
                    t::MUTED,
                    0.1,
                    15.0,
                    1,
                );
            }
        });
}

// ── detail ──────────────────────────────────────────────────────────────────

fn para(ui: &mut Ui, text: &str, size: f32, color: Color32, tracking: f32, line: f32) {
    let job = paint::job(
        text,
        t::body(size),
        color,
        tracking,
        Some(line),
        ui.available_width(),
    );
    ui.add(
        Label::new(WidgetText::LayoutJob(std::sync::Arc::new(job)))
            .wrap_mode(egui::TextWrapMode::Wrap),
    );
}

fn kicker(ui: &mut Ui, text: &str) {
    ui.add_space(10.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 14.0), Sense::hover());
    paint::eyebrow(ui.painter(), rect.min, text, t::FAINT);
    ui.add_space(3.0);
}

fn card_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(t::glass(0.4))
        .stroke(Stroke::new(1.0, t::HAIRLINE))
        .corner_radius(CornerRadius::same(11))
        .inner_margin(Margin::symmetric(14, 11))
}

fn badge(ui: &mut Ui, id: &str, label: &str) {
    badge_tint(ui, label, t::agent_color(id));
}

fn badge_tint(ui: &mut Ui, label: &str, color: Color32) {
    let text = RichText::new(label)
        .font(t::body_bold(10.0))
        .color(t::BG_DEEP)
        .background_color(color);
    ui.add(Label::new(text).selectable(false));
}

fn micro_chip(ui: &mut Ui, label: &str, color: Color32) {
    let text = RichText::new(label)
        .font(t::mono(11.0))
        .color(color)
        .background_color(t::alpha(color, 22));
    ui.add(Label::new(text).selectable(false));
}

fn clipped(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_owned();
    }
    let mut out = String::new();
    for word in text.split_whitespace() {
        let extra = word.chars().count() + usize::from(!out.is_empty());
        if out.chars().count() + extra > max.saturating_sub(1) {
            break;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    if out.is_empty() {
        out = text.chars().take(max.saturating_sub(1)).collect();
    }
    out.push('…');
    out
}

fn link_row(
    ui: &mut Ui,
    label: &str,
    color: Color32,
    action: &mut Option<Action>,
    round: u32,
    step: Step,
) {
    let response = ui.add(
        Label::new(
            RichText::new(format!("↗ {label}"))
                .font(t::body_med(12.0))
                .color(color),
        )
        .sense(Sense::click()),
    );
    if response.clicked() {
        *action = Some(Action::Go(round, step));
    }
}

pub fn detail(ui: &mut Ui, rect: Rect, view: &View) -> Option<Action> {
    let mut outer = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(egui::Layout::top_down(Align::LEFT)),
    );
    let out = ScrollArea::vertical()
        .id_salt(("detail", view.round, view.step.id()))
        .auto_shrink([false, false])
        .show(&mut outer, |ui| {
            ui.set_width(rect.width());
            let action = detail_card(ui, view);
            ui.add_space(t::space::M);
            provenance_card(ui, view);
            action
        });
    if out.content_size.y > out.inner_rect.height() + 1.0 {
        let fade_h = 26.0;
        paint::fade_bottom(
            ui.painter(),
            Rect::from_min_size(
                Pos2::new(rect.left(), rect.bottom() - fade_h),
                Vec2::new(rect.width(), fade_h),
            ),
            t::BG,
        );
    }
    out.inner
}

/// The selected artefact, sized to its own content instead of a fixed column.
fn detail_card(ui: &mut Ui, view: &View) -> Option<Action> {
    let round = view.report.round(view.round)?;
    let step = view.step;
    let sub = if step == Step::Final {
        "the final answer".to_owned()
    } else {
        step.role().to_owned()
    };
    ui.set_opacity(view.reveal.clamp(0.0, 1.0));
    ui.add_space((1.0 - view.reveal.clamp(0.0, 1.0)) * 12.0);
    let mut action = None;
    egui::Frame::new()
        .fill(t::glass(0.46))
        .stroke(Stroke::new(1.0, t::HAIRLINE))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::same(18))
        .show(ui, |ui| {
            let (head, _) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 16.0), Sense::hover());
            paint::eyebrow(
                ui.painter(),
                head.min,
                &if step == Step::Final {
                    "final answer".to_owned()
                } else {
                    format!("round {} · {}", round.number, step.name())
                },
                t::MUTED,
            );
            paint::text_right(
                ui.painter(),
                Pos2::new(head.right(), head.top() + 1.0),
                &sub,
                t::body(12.0),
                t::FAINT,
                0.1,
            );
            ui.add_space(6.0);
            match step {
                Step::Researcher => {
                    for claim in &round.artifacts.claims {
                        card_frame().show(ui, |ui| {
                            ui.horizontal(|ui| {
                                badge(ui, "researcher", "RESEARCHER");
                                micro_chip(
                                    ui,
                                    &format!("Confidence: {}", claim.confidence.as_str()),
                                    t::stance_color(claim.confidence.as_str()),
                                );
                                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                                    ui.label(
                                        RichText::new(
                                            claim.created_at.format("%H:%M:%S").to_string(),
                                        )
                                        .font(t::mono(11.0))
                                        .color(t::FAINT),
                                    );
                                });
                            });
                            ui.add_space(6.0);
                            para(ui, &claim.content, 14.5, t::INK, 0.0, 22.0);
                            if !claim.evidence_summary.is_empty() {
                                kicker(ui, "Evidence");
                                para(ui, &claim.evidence_summary, 12.5, t::MUTED, 0.0, 19.0);
                            }
                            if !claim.dimensions.is_empty() {
                                kicker(ui, "Rated on");
                                ui.horizontal_wrapped(|ui| {
                                    for (key, value) in claim.dimensions.iter() {
                                        micro_chip(ui, &format!("{key}: {value}"), t::MUTED);
                                    }
                                });
                            }
                        });
                        ui.add_space(8.0);
                    }
                }
                Step::Skeptic => {
                    for challenge in &round.artifacts.challenges {
                        card_frame().show(ui, |ui| {
                            ui.horizontal(|ui| {
                                badge(ui, "skeptic", "SKEPTIC");
                                micro_chip(
                                    ui,
                                    stance_display(challenge.stance.as_str()),
                                    t::stance_color(challenge.stance.as_str()),
                                );
                                micro_chip(
                                    ui,
                                    if challenge.resolved {
                                        "Resolved"
                                    } else {
                                        "Still open"
                                    },
                                    if challenge.resolved {
                                        t::JADE
                                    } else {
                                        t::BRASS
                                    },
                                );
                            });
                            ui.add_space(6.0);
                            para(ui, &challenge.content, 14.5, t::INK, 0.0, 22.0);
                            kicker(ui, "Why");
                            para(ui, &challenge.reasoning, 12.5, t::MUTED, 0.0, 19.0);
                            kicker(ui, "About this finding");
                            if let Some((claim, round)) =
                                view.report.claim(&challenge.target_claim_id)
                            {
                                let label =
                                    format!("Round {round} finding — {}", clipped(&claim.content, 50));
                                link_row(
                                    ui,
                                    &label,
                                    t::COBALT,
                                    &mut action,
                                    round,
                                    Step::Researcher,
                                );
                            }
                        });
                        ui.add_space(8.0);
                    }
                }
                Step::Visionary => {
                    for idea in &round.artifacts.lateral_ideas {
                        card_frame().show(ui, |ui| {
                            ui.horizontal(|ui| {
                                badge(ui, "visionary", "VISIONARY");
                            });
                            ui.add_space(6.0);
                            para(ui, &idea.content, 14.5, t::INK, 0.0, 22.0);
                            kicker(ui, "Why it's new");
                            para(ui, &idea.novelty_rationale, 12.5, t::MUTED, 0.0, 19.0);
                            if !idea.related_claim_ids.is_empty() {
                                kicker(ui, "Builds on");
                                for id in &idea.related_claim_ids {
                                    if let Some((claim, round)) = view.report.claim(id) {
                                        let label = format!(
                                            "Round {round} finding — {}",
                                            clipped(&claim.content, 50)
                                        );
                                        link_row(
                                            ui,
                                            &label,
                                            t::COBALT,
                                            &mut action,
                                            round,
                                            Step::Researcher,
                                        );
                                    }
                                }
                            }
                        });
                        ui.add_space(8.0);
                    }
                }
                Step::Synthesizer => {
                    for attempt in &round.artifacts.synthesis_attempts {
                        card_frame().show(ui, |ui| {
                            ui.horizontal(|ui| {
                                badge(ui, "synthesizer", "SYNTHESIZER");
                                micro_chip(
                                    ui,
                                    &format!("Confidence: {}", attempt.confidence.as_str()),
                                    t::stance_color(attempt.confidence.as_str()),
                                );
                            });
                            ui.add_space(6.0);
                            para(ui, &attempt.content, 14.5, t::INK, 0.0, 22.0);
                            kicker(ui, "Settled points");
                            for item in &attempt.resolved_tensions {
                                ui.label(
                                    RichText::new(format!("· {item}"))
                                        .font(t::body(12.5))
                                        .color(t::JADE),
                                );
                            }
                            kicker(ui, "Still unresolved");
                            for item in &attempt.remaining_tensions {
                                ui.label(
                                    RichText::new(format!("· {item}"))
                                        .font(t::body(12.5))
                                        .color(t::BRASS),
                                );
                            }
                        });
                        ui.add_space(8.0);
                    }
                }
                Step::Arbiter => {
                    card_frame().show(ui, |ui| {
                        ui.horizontal(|ui| {
                            badge(ui, "arbiter", "ARBITER");
                            micro_chip(ui, "simple scoring rule, not an AI model", t::FAINT);
                        });
                        ui.add_space(6.0);
                        para(ui, &round_reason(view, round), 14.0, t::INK, 0.0, 21.0);
                        kicker(ui, "Finding pairs · how similar in meaning");
                        if round.score_parts.comparisons.is_empty() {
                            ui.label(
                                RichText::new(
                                    "No earlier round to compare with yet, so this part of the score is 0.",
                                )
                                .font(t::body(12.0))
                                .color(t::FAINT),
                            );
                        }
                        for comparison in &round.score_parts.comparisons {
                            let label = |id: &str| {
                                view.report
                                    .claim(id)
                                    .map(|(claim, round)| {
                                        format!(
                                            "Round {round} finding — {}",
                                            clipped(&claim.content, 52)
                                        )
                                    })
                                    .unwrap_or_else(|| id.chars().take(8).collect())
                            };
                            ui.label(
                                RichText::new(label(&comparison.a))
                                    .font(t::body(11.5))
                                    .color(t::MUTED),
                            );
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(format!("↔ {}", label(&comparison.b)))
                                        .font(t::body(11.5))
                                        .color(t::MUTED),
                                );
                            });
                            ui.horizontal(|ui| {
                                let (r, _) =
                                    ui.allocate_exact_size(Vec2::new(76.0, 10.0), Sense::hover());
                                paint::meter(
                                    ui.painter(),
                                    r,
                                    comparison.cosine.clamp(0.0, 1.0) as f32,
                                    t::COBALT,
                                );
                                ui.label(
                                    RichText::new(format!(
                                        "{:.0}% similar",
                                        comparison.cosine.clamp(0.0, 1.0) * 100.0
                                    ))
                                    .font(t::mono(11.0))
                                    .color(t::INK_SOFT),
                                );
                                ui.label(
                                    RichText::new(if comparison.scope == "same_round" {
                                        "same round"
                                    } else {
                                        "earlier round"
                                    })
                                    .font(t::body(10.5))
                                    .color(t::FAINT),
                                );
                            });
                            ui.add_space(4.0);
                        }
                        if round.verdict.kind == "continue" {
                            if let Some(directive) = &round.directive {
                                kicker(ui, "What the Arbiter told the agents next");
                                para(ui, &directive.prompt, 13.0, t::INK_SOFT, 0.0, 20.0);
                                ui.horizontal_wrapped(|ui| {
                                    for focus in &directive.focus_dimensions {
                                        micro_chip(ui, focus, t::BRASS);
                                    }
                                });
                            }
                        }
                    });
                }
                Step::Final => {
                    if let Some(synthesis) = &view.report.final_state.synthesis {
                        card_frame().show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let (label, color) = if view.report.converged() {
                                    ("AGREED", t::JADE)
                                } else {
                                    ("STOPPED AT LIMIT", t::VERMILION)
                                };
                                badge_tint(ui, label, color);
                                micro_chip(
                                    ui,
                                    &format!("score {:.2}", synthesis.alignment_score),
                                    color,
                                );
                                micro_chip(
                                    ui,
                                    &format!("{} rounds", synthesis.rounds_taken),
                                    t::MUTED,
                                );
                            });
                            ui.add_space(6.0);
                            para(ui, &synthesis.content, 15.0, t::INK, 0.0, 23.0);
                            kicker(ui, "Based on");
                            for id in &synthesis.contributing_claim_ids {
                                if let Some((claim, round)) = view.report.claim(id) {
                                    let label =
                                        format!("Round {round} finding — {}", clipped(&claim.content, 50));
                                    link_row(
                                        ui,
                                        &label,
                                        t::COBALT,
                                        &mut action,
                                        round,
                                        Step::Researcher,
                                    );
                                }
                            }
                            if !synthesis.unresolved_challenges.is_empty() {
                                kicker(
                                    ui,
                                    &format!(
                                        "Still unresolved · {}",
                                        synthesis.unresolved_challenges.len()
                                    ),
                                );
                                for id in &synthesis.unresolved_challenges {
                                    if let Some((challenge, round)) = view.report.challenge(id) {
                                        let label = format!(
                                            "Round {round} challenge — {}",
                                            clipped(&challenge.content, 50)
                                        );
                                        link_row(
                                            ui,
                                            &label,
                                            t::BRASS,
                                            &mut action,
                                            round,
                                            Step::Skeptic,
                                        );
                                    }
                                }
                            }
                        });
                    }
                }
            }

            ui.add_space(2.0);
        });
    action
}

// ── evidence strip ──────────────────────────────────────────────────────────

pub fn evidence_strip(ui: &mut Ui, rect: Rect, view: &View) -> Option<Action> {
    let p = ui.painter().clone();
    paint::card(&p, rect, paint::CardStyle::panel());
    let inner = rect.shrink2(Vec2::new(18.0, 14.0));
    paint::eyebrow(&p, inner.min, "sources", t::MUTED);
    let total = view.report.evidence.documents.len();
    let shown = total.min(4);
    let caption = if total > shown {
        format!("the {shown} closest of {total} passages from the document library · score 0 to 1")
    } else {
        format!("the {shown} closest passages from the document library · score 0 to 1")
    };
    paint::text(
        &p,
        Pos2::new(
            inner.left() + paint::measure(&p, "SOURCES", t::body_bold(11.0), 1.35) + 14.0,
            inner.top() + 1.0,
        ),
        &caption,
        t::body(12.0),
        t::FAINT,
        0.1,
    );

    let top = inner.top() + 26.0;
    let docs: Vec<_> = view.report.evidence.documents.iter().take(4).collect();
    let count = docs.len().max(1);
    let row_h = ((inner.bottom() - top) / count as f32).clamp(18.0, 34.0);
    for (i, doc) in docs.iter().enumerate() {
        let y = top + i as f32 * row_h;
        if y + row_h > inner.bottom() + 2.0 {
            break;
        }
        let row = Rect::from_min_size(Pos2::new(inner.left(), y), Vec2::new(inner.width(), row_h));
        p.rect_filled(
            row,
            CornerRadius::same(6),
            if i % 2 == 0 {
                Color32::from_rgba_unmultiplied(255, 255, 255, 6)
            } else {
                Color32::TRANSPARENT
            },
        );
        paint::text(
            &p,
            Pos2::new(row.left() + 8.0, row.center().y - 7.0),
            &format!("{:02}", i + 1),
            t::mono(11.0),
            t::FAINT,
            0.3,
        );
        let meter_w = 92.0;
        let text_rect = Rect::from_min_max(
            Pos2::new(row.left() + 32.0, row.top() + 2.0),
            Pos2::new(row.right() - meter_w - 16.0, row.bottom() - 2.0),
        );
        let line = (row_h - 5.0).min(18.0);
        let rows = ((text_rect.height() / line).floor() as usize).clamp(1, 2);
        wrapped(
            &p,
            text_rect,
            &doc.text,
            t::body(12.0),
            t::INK_SOFT,
            0.0,
            line,
            rows,
        );
        let meter = Rect::from_min_size(
            Pos2::new(row.right() - meter_w - 8.0, row.center().y - 3.0),
            Vec2::new(58.0, 6.0),
        );
        paint::meter(&p, meter, doc.similarity.clamp(0.0, 1.0) as f32, t::COBALT);
        paint::text_right(
            &p,
            Pos2::new(row.right() - 8.0, row.center().y - 7.0),
            &format!("{:.2}", doc.similarity),
            t::mono(11.0),
            t::MUTED,
            0.2,
        );
    }
    None
}

// ── drawer ──────────────────────────────────────────────────────────────────

fn tab_width(tab: Tab) -> f32 {
    // Slightly generous per-character width keeps the wrap calculation and the
    // painted labels in agreement at every window size.
    tab.label().chars().count() as f32 * 6.9 + 20.0
}

pub fn tab_rows(width: f32) -> usize {
    let available = (width - 16.0 - 78.0).max(120.0);
    let mut rows = 1;
    let mut x = 0.0;
    for tab in Tab::ALL {
        let w = tab_width(tab);
        if x + w > available && x > 0.0 {
            rows += 1;
            x = 0.0;
        }
        x += w + 4.0;
    }
    rows
}

/// Height the drawer needs for the current width and state.
pub fn drawer_height(width: f32, open: bool) -> f32 {
    let rows = tab_rows(width) as f32;
    let tabs = rows * 26.0 + (rows - 1.0) * 2.0;
    if open {
        tabs + 8.0 + 214.0
    } else {
        tabs + 36.0
    }
}

pub fn drawer(ui: &mut Ui, rect: Rect, view: &View) -> Option<Action> {
    let mut action = None;
    paint::card(ui.painter(), rect, paint::CardStyle::quiet());
    let inner = rect.shrink2(Vec2::new(16.0, 8.0));

    let tab_h = 26.0;
    let avail = inner.width() - 78.0;
    let mut x = 0.0;
    let mut row = 0usize;
    for tab in Tab::ALL {
        let w = paint::measure(ui.painter(), tab.label(), t::body_med(11.5), 0.1) + 20.0;
        if x + w > avail && x > 0.0 {
            row += 1;
            x = 0.0;
        }
        let r = Rect::from_min_size(
            Pos2::new(inner.left() + x, inner.top() + 2.0 + row as f32 * 28.0),
            Vec2::new(w, tab_h),
        );
        let selected = view.tab == tab;
        let response = ui
            .interact(r, ui.scope_id().with(("tab", tab.label())), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        response.widget_info(|| WidgetInfo::selected(egui::Role::Tab, true, selected, tab.label()));
        let p = ui.painter();
        let hover = motion::hovered_amount(ui.ctx(), response.id, response.hovered());
        if selected {
            p.rect_filled(r, CornerRadius::same(6), t::alpha(t::BRASS, 26));
        } else if hover > 0.05 {
            p.rect_filled(
                r,
                CornerRadius::same(6),
                Color32::from_rgba_unmultiplied(255, 255, 255, (10.0 * hover) as u8),
            );
        }
        paint::text_centered(
            p,
            r.center(),
            tab.label(),
            t::body_med(11.5),
            if selected {
                t::BRASS
            } else if hover > 0.4 {
                t::INK_SOFT
            } else {
                t::MUTED
            },
            0.1,
        );
        if response.has_focus() {
            paint::focus_ring(p, r, CornerRadius::same(6));
        }
        if response.clicked() {
            action = Some(Action::SetTab(tab));
        }
        x += w + 4.0;
    }

    let toggle = Rect::from_min_size(
        Pos2::new(inner.right() - 74.0, inner.top() + 2.0),
        Vec2::new(74.0, tab_h),
    );
    let response = ui
        .interact(toggle, ui.scope_id().with("drawer-toggle"), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    response.widget_info(|| {
        WidgetInfo::labeled(
            egui::Role::Button,
            true,
            if view.drawer {
                "Collapse details"
            } else {
                "Expand details"
            },
        )
    });
    paint::text_right(
        ui.painter(),
        Pos2::new(toggle.right() - 14.0, toggle.center().y - 7.0),
        if view.drawer { "LESS" } else { "MORE" },
        t::body_bold(10.0),
        t::FAINT,
        1.2,
    );
    paint::icon_chevron(
        ui.painter(),
        Pos2::new(toggle.right() - 5.0, toggle.center().y),
        10.0,
        if view.drawer { -1.0 } else { 1.0 },
        t::FAINT,
    );
    if response.has_focus() {
        paint::focus_ring(ui.painter(), toggle, CornerRadius::same(6));
    }
    if response.clicked() {
        action = Some(Action::ToggleDrawer);
    }

    if !view.drawer {
        let facts = format!(
            "Recorded example · {} tokens · {} ms runtime",
            view.report.tokens(),
            (view.report.telemetry.wall_clock_s * 1000.0).round(),
        );
        let rows = tab_rows(inner.width()) as f32;
        paint::text(
            ui.painter(),
            Pos2::new(inner.left() + 2.0, inner.top() + 8.0 + rows * 28.0),
            &facts,
            t::mono(11.0),
            t::MUTED,
            0.3,
        );
        return action;
    }

    let rows = tab_rows(inner.width()) as f32;
    let body = Rect::from_min_max(
        Pos2::new(inner.left(), inner.top() + rows * 28.0 + 4.0),
        inner.max,
    );
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(body)
            .layout(egui::Layout::top_down(Align::LEFT)),
    );
    ScrollArea::vertical()
        .id_salt("drawer")
        .auto_shrink([false, false])
        .show(&mut child, |ui| {
            ui.set_width(body.width());
            match view.tab {
                Tab::Timing => timing(ui, view),
                Tab::Evidence => evidence(ui, view),
                Tab::Settings => settings(ui, view),
                Tab::Fields => fields(ui, view),
                Tab::Terms => terms(ui),
            }
        });

    action
}

fn timing(ui: &mut Ui, view: &View) {
    let wall = view.report.wall_ms() as f32;
    let label_w = 230.0_f32.min(ui.available_width() * 0.42);
    let track_w = (ui.available_width() - label_w - 78.0).max(40.0);
    ui.horizontal(|ui| {
        ui.add_sized(
            Vec2::new(label_w, 14.0),
            Label::new(
                RichText::new("what ran")
                    .font(t::body_bold(10.0))
                    .color(t::FAINT),
            ),
        );
        ui.add_sized(
            Vec2::new(track_w, 14.0),
            Label::new(
                RichText::new("when, across the run")
                    .font(t::body_bold(10.0))
                    .color(t::FAINT),
            ),
        );
        ui.label(
            RichText::new("duration")
                .font(t::body_bold(10.0))
                .color(t::FAINT),
        );
    });
    for span in &view.report.telemetry.spans {
        let agent = if span.name.starts_with("kb.") {
            "researcher"
        } else {
            span.name.split('.').next().unwrap_or("")
        };
        let color = t::agent_color(agent);
        ui.horizontal(|ui| {
            let label = RichText::new(format!("{}{}", "  ".repeat(span.depth), span.name))
                .font(t::mono(11.0))
                .color(if span.depth == 0 {
                    t::INK_SOFT
                } else {
                    t::MUTED
                });
            ui.add_sized(Vec2::new(label_w, 16.0), Label::new(label));
            let (r, _) = ui.allocate_exact_size(Vec2::new(track_w, 12.0), Sense::hover());
            let p = ui.painter();
            p.rect_filled(
                r,
                CornerRadius::same(3),
                Color32::from_rgba_unmultiplied(255, 255, 255, 10),
            );
            let left = r.left() + (span.offset_ms as f32 / wall).clamp(0.0, 1.0) * r.width();
            let width = ((span.duration_ms as f32 / wall) * r.width()).max(1.5);
            p.rect_filled(
                Rect::from_min_size(Pos2::new(left, r.top()), Vec2::new(width, r.height())),
                CornerRadius::same(3),
                t::alpha(color, 220),
            );
            ui.add_sized(
                Vec2::new(64.0, 16.0),
                Label::new(
                    RichText::new(format!("{:.2} ms", span.duration_ms))
                        .font(t::mono(11.0))
                        .color(t::MUTED),
                ),
            );
        });
    }
}

fn evidence(ui: &mut Ui, view: &View) {
    for (i, doc) in view.report.evidence.documents.iter().enumerate() {
        ui.horizontal(|ui| {
            ui.add_sized(
                Vec2::new(26.0, 16.0),
                Label::new(
                    RichText::new(format!("{:02}", i + 1))
                        .font(t::mono(11.0))
                        .color(t::FAINT),
                ),
            );
            let width = (ui.available_width() - 130.0).max(120.0);
            ui.add_sized(
                Vec2::new(width, 30.0),
                Label::new(
                    RichText::new(&doc.text)
                        .font(t::body(12.0))
                        .color(t::INK_SOFT),
                )
                .wrap_mode(egui::TextWrapMode::Truncate),
            );
            let (r, _) = ui.allocate_exact_size(Vec2::new(70.0, 8.0), Sense::hover());
            paint::meter(
                ui.painter(),
                r,
                doc.similarity.clamp(0.0, 1.0) as f32,
                t::COBALT,
            );
            ui.label(
                RichText::new(format!("{:.2}", doc.similarity))
                    .font(t::mono(11.0))
                    .color(t::MUTED),
            );
        });
    }
}

fn settings(ui: &mut Ui, view: &View) {
    let report = view.report;
    let mut chips = vec![
        (
            "target",
            format!("{:.2}", report.config.alignment_threshold),
        ),
        ("min rounds", report.config.min_rounds.to_string()),
        ("max rounds", report.config.max_rounds.to_string()),
        (
            "chat",
            report
                .providers
                .chat
                .as_ref()
                .map(|p| format!("{} · {}", p.name, p.default_model))
                .unwrap_or_else(|| "—".into()),
        ),
        (
            "embeddings",
            report
                .providers
                .embedding
                .as_ref()
                .map(|p| format!("{} · {}", p.name, p.model))
                .unwrap_or_else(|| "—".into()),
        ),
        ("run", report.run_id.clone()),
        ("schema", report.schema_version.to_string()),
        (
            "source",
            format!(
                "{} · {}",
                report.source.kind,
                report.source.scenario.clone().unwrap_or_default()
            ),
        ),
    ];
    for (key, value) in report.config.values.iter() {
        chips.push((key.as_str(), value.clone()));
    }
    ui.horizontal_wrapped(|ui| {
        for (key, value) in chips {
            let text = RichText::new(format!("{key}  {value}"))
                .font(t::mono(11.0))
                .color(t::MUTED)
                .background_color(Color32::from_rgba_unmultiplied(255, 255, 255, 10));
            ui.add(Label::new(text).selectable(false));
        }
    });
    ui.add_space(6.0);
    para(ui, &report.source.note, 11.5, t::FAINT, 0.0, 17.0);
}

fn fields(ui: &mut Ui, view: &View) {
    let mut groups: Vec<(String, Vec<&crate::native::report::StateField>)> = Vec::new();
    for field in &view.report.state_fields {
        match groups.iter_mut().find(|(name, _)| *name == field.group) {
            Some((_, list)) => list.push(field),
            None => groups.push((field.group.clone(), vec![field])),
        }
    }
    for (group, list) in groups {
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(group.to_uppercase())
                    .font(t::body_bold(10.0))
                    .color(t::FAINT),
            );
            for field in list {
                let text =
                    RichText::new(field.field.split('.').next_back().unwrap_or(&field.field))
                        .font(t::mono(11.0))
                        .color(t::MUTED)
                        .background_color(Color32::from_rgba_unmultiplied(255, 255, 255, 9));
                let response = ui.add(Label::new(text).selectable(false));
                response.on_hover_text(&field.place);
            }
        });
    }
}

fn terms(ui: &mut Ui) {
    let terms = [
        (
            "finding (claim)",
            "The Researcher's position, with the evidence behind it.",
        ),
        (
            "challenge",
            "The Skeptic's reply to a finding: disagrees, agrees or partly agrees.",
        ),
        (
            "steady position",
            "How much this round's finding means the same as earlier rounds' findings, 0 to 1.",
        ),
        (
            "little opposition",
            "1 minus the share of this round's challenges that disagreed.",
        ),
        (
            "score",
            "How settled the answer is, 0 to 1: 0.80 × steady position + 0.20 × few disagreements.",
        ),
        (
            "target",
            "The score the debate must reach before it may stop with agreement.",
        ),
        (
            "round limit",
            "The debate always stops after this many rounds, even below the target.",
        ),
        (
            "arbiter",
            "Not an AI model: a simple rule that scores each round and decides go again or stop.",
        ),
        (
            "replay",
            "A recorded example run played back through the real agent code, not a live model.",
        ),
    ];
    for (term, definition) in terms {
        ui.horizontal_top(|ui| {
            ui.add_sized(
                Vec2::new(150.0, 18.0),
                Label::new(
                    RichText::new(term)
                        .font(t::body_med(12.0))
                        .color(t::INK_SOFT),
                ),
            );
            let width = ui.available_width();
            ui.add_sized(
                Vec2::new(width, 18.0),
                Label::new(
                    RichText::new(definition)
                        .font(t::body(12.0))
                        .color(t::MUTED),
                ),
            );
        });
    }
}

/// A hairline that fades at both ends, used as a seam between columns.
pub fn divider(painter: &egui::Painter, x: f32, top: f32, bottom: f32) {
    let steps = 40;
    for i in 0..steps {
        let k = i as f32 / (steps - 1) as f32;
        let y = top + (bottom - top) * k;
        let a = (1.0 - (2.0 * k - 1.0).abs()).powf(1.2);
        painter.line_segment(
            [
                Pos2::new(x, y),
                Pos2::new(x, y + (bottom - top) / steps as f32 + 1.0),
            ],
            Stroke::new(
                1.0,
                Color32::from_rgba_unmultiplied(255, 255, 255, (24.0 * a) as u8),
            ),
        );
    }
}

/// Advance a caller-owned spring toward `target`.
pub fn tween(spring: &mut Spring, target: f32, dt: f32, reduced: bool) -> f32 {
    spring.set(target);
    spring.step(dt, reduced);
    spring.value()
}

/// Keeps `Id` in the public surface for callers that cache animation ids.
pub fn focus_id(ui: &Ui, source: &str) -> Id {
    ui.scope_id().with(source)
}
