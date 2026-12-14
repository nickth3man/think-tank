//! The native window: layout, keyboard control, playback and the custom shell.

use egui::{Color32, CursorIcon, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo};

use crate::native::motion::{self, Spring};
use crate::native::paint;
use crate::native::palette::{self, Palette, PaletteKey};
use crate::native::report::{Report, Step};
use crate::native::theme as t;
use crate::native::widgets::{self, Action, Chrome, Tab, View};

const PAD: f32 = 20.0;
const GAP: f32 = 14.0;
const HEADER_H: f32 = 48.0;
const PLAY_PERIOD: f32 = 1.15;

pub struct ThinkTankApp {
    report: Report,
    scenarios: Vec<String>,
    current: String,
    round: u32,
    step: Step,
    tab: Tab,
    drawer: bool,
    playing: bool,
    reduced: bool,
    play_accum: f32,
    score: Spring,
    final_score: Spring,
    shown_score: f32,
    shown_final: f32,
    grain: Option<egui::TextureHandle>,
    error: Option<String>,
    animating: bool,
    reveal: Spring,
    palette: Option<Palette>,
    focus_before_palette: Option<egui::Id>,
    focus_restore: Option<egui::Id>,
}

impl ThinkTankApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        report: Report,
        scenarios: Vec<String>,
        current: String,
    ) -> Self {
        t::install_fonts(&cc.egui_ctx);
        t::install_style(&cc.egui_ctx);
        let round = report.last_round();
        let grain = Some(paint::grain_texture(&cc.egui_ctx));
        Self {
            report,
            scenarios,
            current,
            round,
            step: Step::Arbiter,
            tab: Tab::Timing,
            drawer: false,
            playing: false,
            reduced: motion::reduced_from_env(),
            play_accum: 0.0,
            score: Spring::soft(0.0),
            final_score: Spring::soft(0.0),
            shown_score: 0.0,
            shown_final: 0.0,
            grain,
            error: None,
            animating: true,
            reveal: Spring::new(1.0),
            palette: None,
            focus_before_palette: None,
            focus_restore: None,
        }
    }

    pub fn report(&self) -> &Report {
        &self.report
    }

    pub fn selection(&self) -> (u32, Step) {
        (self.round, self.step)
    }

    pub fn select(&mut self, round: u32, step: Step) {
        if (self.round, self.step) != (round, step) {
            self.reveal.jump(0.0);
        }
        self.round = round.clamp(1, self.report.last_round());
        self.step = step;
        self.playing = false;
    }

    pub fn set_reduced(&mut self, reduced: bool) {
        self.reduced = reduced;
    }

    pub fn set_drawer(&mut self, open: bool) {
        self.drawer = open;
    }

    pub fn open_palette(&mut self) {
        self.palette = Some(Palette::open());
    }

    pub fn open_palette_from(&mut self, focused: Option<egui::Id>) {
        self.focus_before_palette = focused;
        self.palette = Some(Palette::open());
    }

    pub fn palette_open(&self) -> bool {
        self.palette.is_some()
    }

    pub fn set_palette_query(&mut self, query: &str) {
        if let Some(palette) = &mut self.palette {
            palette.query = query.to_owned();
            palette.index = 0;
        }
    }

    fn load(&mut self, scenario: &str) {
        if scenario == self.current {
            return;
        }
        match Report::load(scenario) {
            Ok(report) => {
                self.report = report;
                self.current = scenario.to_owned();
                self.round = self.report.last_round();
                self.step = Step::Arbiter;
                self.score.jump(0.0);
                self.final_score.jump(0.0);
                self.play_accum = 0.0;
                self.playing = false;
                self.error = None;
                self.animating = true;
            }
            Err(error) => self.error = Some(error),
        }
    }

    fn apply(&mut self, action: Action) {
        match action {
            Action::Go(round, step) => {
                if (self.round, self.step) != (round, step) {
                    self.reveal.jump(0.0);
                }
                self.round = round;
                self.step = step;
                self.playing = false;
            }
            Action::Round(round) => {
                self.round = round.clamp(1, self.report.last_round());
            }
            Action::StepBy(delta) => {
                self.reveal.jump(0.0);
                self.step_by(delta);
            }
            Action::TogglePlay => {
                self.playing = !self.playing;
                self.play_accum = 0.0;
                if self.playing {
                    let seq = widgets::Sequence::new(&self.report);
                    if seq.position(self.round, self.step) == Some(seq.len() - 1) {
                        self.round = 1;
                        self.step = Step::Researcher;
                    }
                }
            }
            Action::SetTab(tab) => {
                self.tab = tab;
                self.drawer = true;
            }
            Action::ToggleDrawer => self.drawer = !self.drawer,
            Action::ToggleMotion => self.reduced = !self.reduced,
            Action::Scenario(name) => self.load(&name),
            // Handled by the overlay before it reaches apply().
            Action::ClosePalette => {}
        }
    }

    fn step_by(&mut self, delta: i32) {
        let seq = widgets::Sequence::new(&self.report);
        let Some(current) = seq.position(self.round, self.step) else {
            return;
        };
        let target = (current as i32 + delta).clamp(0, seq.len() as i32 - 1) as usize;
        let (round, step) = seq.items[target];
        self.round = round;
        self.step = step;
        self.playing = false;
    }

    fn step_to_edge(&mut self, end: bool) {
        let seq = widgets::Sequence::new(&self.report);
        if seq.is_empty() {
            return;
        }
        let (round, step) = if end {
            seq.items[seq.len() - 1]
        } else {
            seq.items[0]
        };
        self.select(round, step);
    }

    fn keys(&mut self, ctx: &egui::Context) {
        if self.palette.is_some() {
            let mut close = false;
            let mut jump = None;
            {
                let state = self.palette.as_mut().expect("palette");
                let hits = palette::results(&self.report, &state.query);
                for event in ctx.input(|i| i.events.clone()) {
                    let egui::Event::Key {
                        key,
                        pressed: true,
                        modifiers,
                        ..
                    } = event
                    else {
                        continue;
                    };
                    match palette::handle_key(key, modifiers, state, hits.len()) {
                        PaletteKey::Close => close = true,
                        PaletteKey::Jump => {
                            if let Some(hit) = hits.get(state.index) {
                                jump = Some((hit.round, hit.step));
                            }
                            close = true;
                        }
                        PaletteKey::Used | PaletteKey::Ignored => {}
                    }
                }
            }
            if let Some((round, step)) = jump {
                self.select(round, step);
            }
            if close {
                self.palette = None;
                // Cancel puts the keyboard back where it was; a jump keeps the
                // new subject and lets the user Tab on from there.
                if jump.is_none() {
                    self.focus_restore = self.focus_before_palette.take();
                } else {
                    self.focus_before_palette = None;
                }
            }
            return;
        }
        // The palette chord is global: it must work even while a text field
        // owns the keyboard.
        let summon = ctx.input(|i| {
            i.events.iter().any(|event| {
                matches!(
                    event,
                    egui::Event::Key {
                        key: egui::Key::K,
                        pressed: true,
                        modifiers,
                        ..
                    } if modifiers.command
                )
            })
        });
        if summon {
            self.focus_before_palette = ctx.memory(|m| m.focused());
            self.palette = Some(Palette::open());
            return;
        }
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        let events = ctx.input(|i| i.events.clone());
        for event in events {
            let egui::Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } = event
            else {
                continue;
            };
            match key {
                egui::Key::ArrowRight => self.step_by(1),
                egui::Key::ArrowLeft => self.step_by(-1),
                egui::Key::ArrowDown => {
                    if modifiers.shift {
                        self.step_by(5);
                    } else {
                        self.round = (self.round % self.report.last_round().max(1)) + 1;
                    }
                }
                egui::Key::ArrowUp => {
                    if modifiers.shift {
                        self.step_by(-5);
                    } else {
                        let last = self.report.last_round().max(1);
                        self.round = if self.round <= 1 {
                            last
                        } else {
                            self.round - 1
                        };
                    }
                }
                egui::Key::Space => self.apply(Action::TogglePlay),
                egui::Key::Home => self.step_to_edge(false),
                egui::Key::End => self.step_to_edge(true),
                egui::Key::Escape => self.drawer = false,
                egui::Key::Num1 => self.pick_step(Step::Researcher),
                egui::Key::Num2 => self.pick_step(Step::Skeptic),
                egui::Key::Num3 => self.pick_step(Step::Visionary),
                egui::Key::Num4 => self.pick_step(Step::Synthesizer),
                egui::Key::Num5 => self.pick_step(Step::Arbiter),
                egui::Key::Num0 => self.pick_step(Step::Final),
                egui::Key::D => self.drawer = !self.drawer,
                egui::Key::M => self.reduced = !self.reduced,
                egui::Key::OpenBracket => self.cycle_tab(-1),
                egui::Key::CloseBracket => self.cycle_tab(1),
                _ => {}
            }
        }
    }

    fn pick_step(&mut self, step: Step) {
        self.step = step;
        self.playing = false;
    }

    fn cycle_tab(&mut self, delta: i32) {
        let tabs = Tab::ALL;
        let current = tabs.iter().position(|t| *t == self.tab).unwrap_or(0) as i32;
        let next = (current + delta).rem_euclid(tabs.len() as i32) as usize;
        self.tab = tabs[next];
        self.drawer = true;
    }

    fn advance(&mut self, dt: f32) {
        if !self.playing {
            return;
        }
        self.play_accum += dt;
        if self.play_accum < PLAY_PERIOD {
            return;
        }
        self.play_accum = 0.0;
        let seq = widgets::Sequence::new(&self.report);
        let Some(current) = seq.position(self.round, self.step) else {
            self.playing = false;
            return;
        };
        if current + 1 >= seq.len() {
            self.playing = false;
            return;
        }
        let (round, step) = seq.items[current + 1];
        self.round = round;
        self.step = step;
    }

    fn update_springs(&mut self, dt: f32) {
        let score = self
            .report
            .round(self.round)
            .map(|r| r.score as f32)
            .unwrap_or(0.0);
        self.score.set(score);
        self.final_score
            .set(self.report.final_state.alignment_score as f32);
        self.reveal.set(1.0);
        let a = self.score.step(dt, self.reduced);
        let b = self.final_score.step(dt, self.reduced);
        let c = self.reveal.step(dt, self.reduced);
        self.shown_score = self.score.value();
        self.shown_final = self.final_score.value();
        self.animating = a || b || c || self.playing;
        if self.animating {
            self.score.set(score);
        }
    }

    fn view(&self) -> View<'_> {
        View {
            report: &self.report,
            round: self.round,
            step: self.step,
            tab: self.tab,
            drawer: self.drawer,
            playing: self.playing,
            reduced: self.reduced,
            shown_score: self.shown_score,
            final_score: self.shown_final,
            reveal: self.reveal.value(),
        }
    }

    fn chrome(&self) -> Chrome {
        Chrome {
            scenarios: self.scenarios.clone(),
            current: self.current.clone(),
        }
    }
}

impl eframe::App for ThinkTankApp {
    fn ui(&mut self, root: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = root.ctx().clone();
        self.keys(&ctx);
        let dt = motion::dt(&ctx);
        self.advance(dt);
        self.update_springs(dt);

        let rect = root.max_rect();
        let painter = root.painter().clone();
        let drift = if self.animating {
            (motion::time(&ctx) as f32 * 0.18).sin()
        } else {
            0.0
        };
        let parallax = ctx
            .input(|i| i.pointer.hover_pos())
            .map(|p| {
                Vec2::new(
                    (p.x / rect.width() - 0.5) * 2.0,
                    (p.y / rect.height() - 0.5) * 2.0,
                )
            })
            .unwrap_or(Vec2::ZERO);
        paint::backdrop(&painter, rect, self.grain.as_ref(), drift, parallax);

        let mut ui = root.new_child(
            egui::UiBuilder::new()
                .max_rect(rect)
                .layout(egui::Layout::top_down(egui::Align::LEFT)),
        );

        let action = self.frame(&mut ui);
        if let Some(action) = action {
            self.apply(action);
        }

        if self.palette.is_some() {
            let mut chosen = None;
            if let Some(state) = self.palette.as_mut() {
                chosen = palette::show(&mut ui, rect, &self.report, state, self.reduced);
            }
            if let Some(action) = chosen {
                self.palette = None;
                if matches!(action, Action::ClosePalette) {
                    self.focus_restore = self.focus_before_palette.take();
                } else {
                    self.apply(action);
                }
            }
        }

        if let Some(error) = &self.error {
            toast(&ui, error);
        }

        // Request focus after the frame's widgets exist; requesting it while
        // the palette's text field is still alive gets discarded with it.
        if let Some(id) = self.focus_restore.take() {
            ctx.memory_mut(|m| m.request_focus(id));
        }

        if self.animating {
            ctx.request_repaint();
        } else {
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
        }
    }
}

impl ThinkTankApp {
    fn frame(&self, ui: &mut Ui) -> Option<Action> {
        let rect = ui.max_rect();
        if rect.width() < 2.0 || rect.height() < 2.0 {
            return None;
        }
        let compact = rect.width() < 900.0;
        let pad = if compact { 12.0 } else { PAD };
        let content = rect.shrink2(Vec2::new(pad, 14.0));
        let mut action = None;
        let chrome = self.chrome();
        let view = self.view();

        let header = Rect::from_min_size(content.min, Vec2::new(content.width(), HEADER_H));
        if let Some(act) = widgets::header(ui, header, &view, &chrome) {
            action = Some(act);
        }

        let verdict_h = if rect.width() < 560.0 {
            236.0_f32.min(content.height() * 0.42)
        } else if compact {
            196.0_f32.min(content.height() * 0.36)
        } else {
            (content.height() * 0.245).clamp(176.0, 226.0)
        };
        let verdict = Rect::from_min_size(
            Pos2::new(content.left(), header.bottom() + GAP),
            Vec2::new(content.width(), verdict_h),
        );
        if let Some(act) = widgets::verdict(ui, verdict, &view) {
            action = Some(act);
        }

        let needed = widgets::drawer_height(content.width(), view.drawer);
        let drawer_h = if view.drawer {
            needed.min((content.height() * 0.42).max(200.0))
        } else {
            needed
        };
        let drawer = Rect::from_min_size(
            Pos2::new(content.left(), content.bottom() - drawer_h),
            Vec2::new(content.width(), drawer_h),
        );
        let main_top = verdict.bottom() + GAP;
        let main_bottom = drawer.top() - 12.0;

        if main_bottom - main_top < 120.0 {
            // Window too short for the split: scroll the middle instead of clipping.
            let body = Rect::from_min_max(
                Pos2::new(content.left(), main_top),
                Pos2::new(content.right(), main_bottom.max(main_top + 40.0)),
            );
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(body)
                    .layout(egui::Layout::top_down(egui::Align::LEFT)),
            );
            egui::ScrollArea::vertical()
                .id_salt("window-body")
                .auto_shrink([false, false])
                .show(&mut child, |ui| {
                    ui.set_width(body.width());
                    if let Some(act) = stacked(ui, &view, body.width()) {
                        action = Some(act);
                    }
                });
        } else if compact {
            let nav = Rect::from_min_size(
                Pos2::new(content.left(), main_top),
                Vec2::new(content.width(), 42.0),
            );
            if let Some(act) = step_strip(ui, nav, &view) {
                action = Some(act);
            }
            let body = Rect::from_min_max(
                Pos2::new(content.left(), nav.bottom() + 8.0),
                Pos2::new(content.right(), main_bottom),
            );
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(body)
                    .layout(egui::Layout::top_down(egui::Align::LEFT)),
            );
            egui::ScrollArea::vertical()
                .id_salt("window-body")
                .auto_shrink([false, false])
                .show(&mut child, |ui| {
                    ui.set_width(body.width());
                    if let Some(act) = stacked(ui, &view, body.width()) {
                        action = Some(act);
                    }
                });
        } else if rect.width() >= 1200.0 {
            let rail_w = 288.0;
            let detail_w = (content.width() * 0.30).clamp(360.0, 430.0);
            let rail = Rect::from_min_max(
                Pos2::new(content.left(), main_top),
                Pos2::new(content.left() + rail_w, main_bottom),
            );
            let detail = Rect::from_min_max(
                Pos2::new(content.right() - detail_w, main_top),
                Pos2::new(content.right(), main_bottom),
            );
            let center = Rect::from_min_max(
                Pos2::new(rail.right() + GAP, main_top),
                Pos2::new(detail.left() - GAP, main_bottom),
            );
            if let Some(act) = widgets::rail(ui, rail, &view) {
                action = Some(act);
            }
            widgets::divider(
                ui.painter(),
                rail.right() + GAP * 0.5,
                main_top,
                main_bottom,
            );
            let process_h = 158.0_f32.min(center.height() * 0.42);
            let process = Rect::from_min_size(center.min, Vec2::new(center.width(), process_h));
            if let Some(act) = widgets::pipeline(ui, process, &view) {
                action = Some(act);
            }
            let ledger_h = 196.0_f32.min(center.height() - process_h - GAP * 2.0);
            let ledger = Rect::from_min_size(
                Pos2::new(center.left(), process.bottom() + GAP),
                Vec2::new(center.width(), ledger_h),
            );
            if let Some(act) = widgets::score_ledger(ui, ledger, &view) {
                action = Some(act);
            }
            let evidence = Rect::from_min_max(
                Pos2::new(center.left(), ledger.bottom() + GAP),
                Pos2::new(center.right(), center.bottom()),
            );
            if evidence.height() > 84.0 {
                if let Some(act) = widgets::evidence_strip(ui, evidence, &view) {
                    action = Some(act);
                }
            }
            if let Some(act) = widgets::detail(ui, detail, &view) {
                action = Some(act);
            }
        } else {
            let rail_w = 250.0;
            let rail = Rect::from_min_max(
                Pos2::new(content.left(), main_top),
                Pos2::new(content.left() + rail_w, main_bottom),
            );
            let right = Rect::from_min_max(
                Pos2::new(rail.right() + GAP, main_top),
                Pos2::new(content.right(), main_bottom),
            );
            if let Some(act) = widgets::rail(ui, rail, &view) {
                action = Some(act);
            }
            let process_h = 150.0_f32;
            let process = Rect::from_min_size(right.min, Vec2::new(right.width(), process_h));
            if let Some(act) = widgets::pipeline(ui, process, &view) {
                action = Some(act);
            }
            let ledger_h = 186.0_f32.min((right.height() - process_h - GAP * 2.0) * 0.5);
            let ledger = Rect::from_min_size(
                Pos2::new(right.left(), process.bottom() + GAP),
                Vec2::new(right.width(), ledger_h),
            );
            if let Some(act) = widgets::score_ledger(ui, ledger, &view) {
                action = Some(act);
            }
            let rest = Rect::from_min_max(
                Pos2::new(right.left(), ledger.bottom() + GAP),
                Pos2::new(right.right(), right.bottom()),
            );
            if rest.height() > 220.0 {
                let evidence = Rect::from_min_size(rest.min, Vec2::new(rest.width(), 108.0));
                if let Some(act) = widgets::evidence_strip(ui, evidence, &view) {
                    action = Some(act);
                }
                let detail = Rect::from_min_max(
                    Pos2::new(rest.left(), evidence.bottom() + GAP),
                    Pos2::new(rest.right(), rest.bottom()),
                );
                if detail.height() > 80.0 {
                    if let Some(act) = widgets::detail(ui, detail, &view) {
                        action = Some(act);
                    }
                }
            } else if rest.height() > 80.0 {
                if let Some(act) = widgets::detail(ui, rest, &view) {
                    action = Some(act);
                }
            }
        }

        if let Some(act) = widgets::drawer(ui, drawer, &view) {
            action = Some(act);
        }

        action
    }
}

/// The single-column stack used by compact and short windows.
fn stacked(ui: &mut Ui, view: &View, width: f32) -> Option<Action> {
    let mut action = None;
    let process_h = if width < 560.0 { 186.0 } else { 152.0 };
    let (r, _) = ui.allocate_exact_size(Vec2::new(width, process_h), Sense::hover());
    if let Some(act) = widgets::pipeline(ui, r, view) {
        action = Some(act);
    }
    ui.add_space(GAP);
    let (r, _) = ui.allocate_exact_size(Vec2::new(width, 214.0), Sense::hover());
    if let Some(act) = widgets::score_ledger(ui, r, view) {
        action = Some(act);
    }
    ui.add_space(GAP);
    let (r, _) = ui.allocate_exact_size(Vec2::new(width, 112.0), Sense::hover());
    if let Some(act) = widgets::evidence_strip(ui, r, view) {
        action = Some(act);
    }
    ui.add_space(GAP);
    let (r, _) = ui.allocate_exact_size(Vec2::new(width, 380.0), Sense::hover());
    if let Some(act) = widgets::detail(ui, r, view) {
        action = Some(act);
    }
    action
}

/// Horizontal step selector for windows too narrow for the rail.
fn step_strip(ui: &mut Ui, rect: Rect, view: &View) -> Option<Action> {
    let mut action = None;
    let items: Vec<Step> = Step::ALL
        .iter()
        .copied()
        .chain(std::iter::once(Step::Final))
        .collect();
    let gap = 6.0;
    let w = ((rect.width() - gap * (items.len() as f32 - 1.0)) / items.len() as f32).max(52.0);
    let mut x = rect.left();
    for step in items {
        if x + w > rect.right() + 1.0 {
            break;
        }
        let r = Rect::from_min_size(Pos2::new(x, rect.top() + 6.0), Vec2::new(w, 30.0));
        let selected = step == view.step;
        let response = ui
            .interact(r, ui.scope_id().with(("strip", step.id())), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        response.widget_info(|| {
            WidgetInfo::selected(
                egui::Role::Tab,
                true,
                selected,
                format!("Round {} {}", view.round, step.name()),
            )
        });
        let color = t::agent_color(step.id());
        ui.painter().rect(
            r,
            t::pill_radius(),
            if selected {
                t::alpha(color, 30)
            } else {
                Color32::from_rgba_unmultiplied(255, 255, 255, 9)
            },
            Stroke::new(
                1.0,
                if selected {
                    t::alpha(color, 150)
                } else {
                    t::HAIRLINE
                },
            ),
            StrokeKind::Inside,
        );
        let label = if w < 62.0 { step.short() } else { step.name() };
        paint::text_centered(
            ui.painter(),
            r.center(),
            label,
            t::body_bold(10.5),
            if selected { t::INK } else { t::MUTED },
            0.2,
        );
        if response.has_focus() {
            paint::focus_ring(ui.painter(), r, t::pill_radius());
        }
        if response.clicked() {
            action = Some(Action::Go(view.round, step));
        }
        x += w + gap;
    }
    action
}

fn toast(ui: &Ui, message: &str) {
    let rect = ui.max_rect();
    let width = (rect.width() * 0.5).clamp(240.0, 520.0);
    let r = Rect::from_min_size(
        Pos2::new(rect.right() - width - 24.0, rect.bottom() - 64.0),
        Vec2::new(width, 40.0),
    );
    let p = ui.painter();
    p.rect(
        r,
        t::card_radius(),
        t::alpha(t::VERMILION, 34),
        Stroke::new(1.0, t::alpha(t::VERMILION, 120)),
        StrokeKind::Inside,
    );
    paint::text(
        p,
        Pos2::new(r.left() + 12.0, r.top() + 12.0),
        message,
        t::body(12.0),
        t::INK,
        0.0,
    );
}

/// Native window options shared by the binary and the render tests.
pub fn options() -> eframe::NativeOptions {
    eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([720.0, 520.0])
            .with_title("Think Tank — how the agents reached an answer"),
        ..Default::default()
    }
}
