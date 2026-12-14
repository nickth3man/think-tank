//! Command palette: jump to any artefact by what you remember about it.
//!
//! Painted rather than assembled from stock widgets, but the query field is a
//! real `TextEdit` so IME, selection and paste behave natively.

use egui::{Color32, CursorIcon, Key, Modifiers, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};

use crate::native::paint;
use crate::native::report::{Report, Step};
use crate::native::theme as t;
use crate::native::widgets::Action;

#[derive(Debug, Default)]
pub struct Palette {
    pub query: String,
    pub index: usize,
    pub focus_pending: bool,
    last_query: String,
}

impl Palette {
    pub fn open() -> Self {
        Self {
            query: String::new(),
            index: 0,
            focus_pending: true,
            last_query: String::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Hit {
    pub round: u32,
    pub step: Step,
    pub tag: &'static str,
    pub title: String,
    pub detail: String,
}

fn clip(text: &str, max: usize) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= max {
        flat
    } else {
        format!(
            "{}…",
            flat.chars().take(max.saturating_sub(1)).collect::<String>()
        )
    }
}

/// Everything searchable, in a stable order so equal scores do not shuffle.
pub fn all(report: &Report) -> Vec<Hit> {
    let mut hits = Vec::new();
    let verdict_text = report
        .final_state
        .synthesis
        .as_ref()
        .map(|s| s.content.trim().to_owned());
    if let Some(synthesis) = &report.final_state.synthesis {
        hits.push(Hit {
            round: report.last_round(),
            step: Step::Final,
            tag: "verdict",
            title: clip(&synthesis.content, 96),
            detail: format!(
                "score {:.4} · {} rounds",
                synthesis.alignment_score, synthesis.rounds_taken
            ),
        });
    }
    for round in &report.rounds {
        hits.push(Hit {
            round: round.number,
            step: Step::Arbiter,
            tag: "round",
            title: format!("Round {} · score {:.4}", round.number, round.score),
            detail: clip(&round.verdict.reason, 90),
        });
        for claim in &round.artifacts.claims {
            hits.push(Hit {
                round: round.number,
                step: Step::Researcher,
                tag: "claim",
                title: clip(&claim.content, 96),
                detail: format!(
                    "{} confidence · {}",
                    claim.confidence.as_str(),
                    clip(&claim.evidence_summary, 60)
                ),
            });
        }
        for challenge in &round.artifacts.challenges {
            hits.push(Hit {
                round: round.number,
                step: Step::Skeptic,
                tag: "challenge",
                title: clip(&challenge.content, 96),
                detail: format!(
                    "{} · {}",
                    challenge.stance.as_str(),
                    clip(&challenge.reasoning, 60)
                ),
            });
        }
        for idea in &round.artifacts.lateral_ideas {
            hits.push(Hit {
                round: round.number,
                step: Step::Visionary,
                tag: "idea",
                title: clip(&idea.content, 96),
                detail: clip(&idea.novelty_rationale, 80),
            });
        }
        for attempt in &round.artifacts.synthesis_attempts {
            // The final synthesis reuses the last attempt; listing both would
            // show the same sentence twice.
            if verdict_text.as_deref() == Some(attempt.content.trim()) {
                continue;
            }
            hits.push(Hit {
                round: round.number,
                step: Step::Synthesizer,
                tag: "merge",
                title: clip(&attempt.content, 96),
                detail: format!("{} confidence", attempt.confidence.as_str()),
            });
        }
    }
    // Agents often restate a claim or idea across rounds; two rows with the
    // same sentence read as a bug, so keep the first (earliest round) only.
    let mut seen = std::collections::HashSet::new();
    hits.retain(|hit| seen.insert(hit.title.trim_end_matches('…').trim().to_lowercase()));
    hits
}

fn subsequence(needle: &str, haystack: &str) -> bool {
    let mut chars = haystack.chars();
    needle
        .chars()
        .all(|want| chars.any(|c| c.eq_ignore_ascii_case(&want)))
}

/// Rank: exact prefix beats word prefix beats substring beats subsequence.
fn score(query: &str, hit: &Hit) -> Option<u32> {
    if query.is_empty() {
        return Some(1);
    }
    let title = hit.title.to_lowercase();
    let detail = hit.detail.to_lowercase();
    let q = query.to_lowercase();
    if title.starts_with(&q) {
        Some(100)
    } else if title.split_whitespace().any(|w| w.starts_with(&q)) {
        Some(80)
    } else if title.contains(&q) {
        Some(60)
    } else if detail.contains(&q) {
        Some(35)
    } else if subsequence(&q, &title) {
        Some(15)
    } else {
        None
    }
}

pub fn results(report: &Report, query: &str) -> Vec<Hit> {
    let mut scored: Vec<(u32, Hit)> = all(report)
        .into_iter()
        .filter_map(|hit| score(query, &hit).map(|s| (s, hit)))
        .collect();
    scored.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
    scored.into_iter().take(8).map(|(_, hit)| hit).collect()
}

/// Draw the overlay. Returns the chosen jump, if any.
pub fn show(
    ui: &mut Ui,
    screen: Rect,
    report: &Report,
    state: &mut Palette,
    _reduced: bool,
) -> Option<Action> {
    let p = ui.painter().clone();
    let scrim = ui.interact(screen, ui.scope_id().with("palette-scrim"), Sense::click());
    p.rect_filled(
        screen,
        egui::CornerRadius::ZERO,
        Color32::from_black_alpha(180),
    );

    let hits = results(report, &state.query);
    if state.query != state.last_query {
        state.last_query = state.query.clone();
        state.index = 0;
    }
    if hits.is_empty() {
        state.index = 0;
    } else {
        state.index = state.index.min(hits.len() - 1);
    }
    let pointer_moved = ui.input(|i| i.pointer.delta().length_sq() > 0.0);

    let width = (screen.width() * 0.52)
        .clamp(300.0, 620.0)
        .min(screen.width() - 24.0);
    let row_h = 46.0;
    let visible = hits.len().min(8);
    let content_h = 16.0 + 14.0 + 18.0 + 42.0 + 10.0 + visible as f32 * row_h + 20.0 + 24.0;
    let height = content_h
        .max(196.0)
        .min((screen.height() * 0.78).min(560.0));
    let card = Rect::from_center_size(screen.center(), Vec2::new(width, height));
    paint::card(&p, card, paint::CardStyle::raised());
    // Absorb clicks so the palette is modal.
    let panel = ui.interact(card, ui.scope_id().with("palette-card"), Sense::click());

    let inner = card.shrink2(Vec2::new(18.0, 16.0));
    paint::eyebrow(&p, inner.min, "jump to", t::BRASS);
    paint::text_right(
        &p,
        Pos2::new(inner.right(), inner.top() + 1.0),
        "cmd K",
        t::mono(10.5),
        t::FAINT,
        0.4,
    );

    let field = Rect::from_min_size(
        Pos2::new(inner.left(), inner.top() + 20.0),
        Vec2::new(inner.width(), 42.0),
    );
    p.rect(
        field,
        egui::CornerRadius::same(9),
        Color32::from_rgba_unmultiplied(255, 255, 255, 8),
        Stroke::new(1.0, t::HAIRLINE_STRONG),
        StrokeKind::Inside,
    );
    let glass = Pos2::new(field.left() + 16.0, field.center().y - 1.0);
    p.circle_stroke(glass, 5.5, Stroke::new(1.5, t::MUTED));
    p.line_segment(
        [glass + Vec2::new(4.0, 4.0), glass + Vec2::new(9.0, 9.0)],
        Stroke::new(1.5, t::MUTED),
    );

    let mut query = std::mem::take(&mut state.query);
    let text_rect = Rect::from_min_max(
        Pos2::new(field.left() + 32.0, field.top() + 8.0),
        Pos2::new(field.right() - 10.0, field.bottom() - 8.0),
    );
    let response = ui.put(
        text_rect,
        egui::TextEdit::singleline(&mut query)
            .font(t::body(15.0))
            .text_color(t::INK)
            .frame(egui::Frame::NONE)
            .margin(egui::Margin::same(0))
            .desired_width(text_rect.width())
            .hint_text(egui::RichText::new("a claim, a challenge, round 2…").color(t::FAINT)),
    );
    if state.focus_pending {
        response.request_focus();
        state.focus_pending = false;
    }
    state.query = query;

    let narrow = inner.width() < 400.0;
    let list_top = field.bottom() + 8.0;
    let mut action = if scrim.clicked() && !panel.contains_pointer() {
        Some(Action::ClosePalette)
    } else {
        None
    };
    for (i, hit) in hits.iter().enumerate() {
        let y = list_top + i as f32 * row_h;
        if y + row_h > inner.bottom() - 30.0 {
            break;
        }
        let row = Rect::from_min_size(
            Pos2::new(inner.left(), y),
            Vec2::new(inner.width(), row_h - 2.0),
        );
        let selected = i == state.index;
        let resp = ui
            .interact(row, ui.scope_id().with(("hit", i)), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        if resp.hovered() && !selected && pointer_moved {
            state.index = i;
        }
        let color = t::agent_color(hit.step.id());
        if selected {
            ui.painter().rect(
                row,
                egui::CornerRadius::same(8),
                t::alpha(color, 34),
                Stroke::new(1.0, t::alpha(color, 90)),
                StrokeKind::Inside,
            );
            let spine = Rect::from_min_max(
                Pos2::new(row.left() + 1.0, row.top() + 6.0),
                Pos2::new(row.left() + 3.0, row.bottom() - 6.0),
            );
            ui.painter()
                .rect_filled(spine, egui::CornerRadius::same(1), color);
        } else if resp.hovered() {
            ui.painter().rect_filled(
                row,
                egui::CornerRadius::same(8),
                Color32::from_rgba_unmultiplied(255, 255, 255, 8),
            );
        }
        ui.painter().circle_filled(
            Pos2::new(row.left() + 15.0, row.center().y),
            3.0,
            t::alpha(color, if selected { 255 } else { 150 }),
        );

        let text_left = row.left() + 27.0;
        let text_right = row.right() - if narrow { 10.0 } else { 74.0 };
        let title_rect = Rect::from_min_max(
            Pos2::new(text_left, row.top() + 5.0),
            Pos2::new(text_right, row.top() + 23.0),
        );
        crate::native::widgets::wrapped(
            ui.painter(),
            title_rect,
            &hit.title,
            t::body_med(13.0),
            if selected { t::INK } else { t::INK_SOFT },
            0.0,
            18.0,
            1,
        );
        let detail_rect = Rect::from_min_max(
            Pos2::new(text_left, row.top() + 24.0),
            Pos2::new(text_right, row.top() + 40.0),
        );
        crate::native::widgets::wrapped(
            ui.painter(),
            detail_rect,
            &format!("{} · R{} · {}", hit.tag, hit.round, hit.detail),
            t::mono(10.5),
            t::MUTED,
            0.2,
            15.0,
            1,
        );
        if !narrow {
            paint::text_right(
                ui.painter(),
                Pos2::new(row.right() - 8.0, row.center().y - 7.0),
                hit.step.name(),
                t::body_bold(10.0),
                t::alpha(color, if selected { 230 } else { 130 }),
                0.9,
            );
        }
        if resp.clicked() {
            action = Some(Action::Go(hit.round, hit.step));
        }
    }

    let foot_y = inner.bottom() - 4.0;
    paint::rule(&p, inner.left(), inner.right(), foot_y - 16.0, 30);
    paint::text(
        &p,
        Pos2::new(inner.left(), foot_y),
        if hits.is_empty() {
            "nothing matches — try fewer words"
        } else if narrow {
            "enter open   ·   esc close"
        } else {
            "up / down move   ·   enter open   ·   esc close"
        },
        t::mono(10.5),
        if hits.is_empty() { t::BRASS } else { t::FAINT },
        0.3,
    );
    if !hits.is_empty() {
        paint::text_right(
            &p,
            Pos2::new(inner.right(), foot_y),
            &format!("{}/{}", state.index + 1, hits.len()),
            t::mono(10.5),
            t::FAINT,
            0.3,
        );
    }

    action
}

/// Keys the palette owns while it is open. Returns true when the event was used.
pub fn handle_key(
    key: Key,
    modifiers: Modifiers,
    state: &mut Palette,
    hits_len: usize,
) -> PaletteKey {
    match key {
        Key::Escape => PaletteKey::Close,
        Key::Enter => PaletteKey::Jump,
        Key::ArrowDown => {
            if hits_len > 0 {
                state.index = (state.index + 1) % hits_len;
            }
            PaletteKey::Used
        }
        Key::ArrowUp => {
            if hits_len > 0 {
                state.index = state.index.saturating_sub(1);
            }
            PaletteKey::Used
        }
        Key::K if modifiers.command => PaletteKey::Close,
        _ => PaletteKey::Ignored,
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum PaletteKey {
    Close,
    Jump,
    Used,
    Ignored,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefix_beats_substring_beats_subsequence() {
        let hit = |title: &str| Hit {
            round: 1,
            step: Step::Researcher,
            tag: "claim",
            title: title.to_owned(),
            detail: String::new(),
        };
        let prefix = score("prod", &hit("productivity rises")).unwrap();
        let substring = score("prod", &hit("remote productivity rises")).unwrap();
        let subseq = score("prod", &hit("pragmatic road")).unwrap();
        assert!(prefix > substring && substring > subseq);
    }

    fn report() -> &'static Report {
        static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        static REPORT: std::sync::OnceLock<Report> = std::sync::OnceLock::new();
        REPORT.get_or_init(|| {
            let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
            Report::load("converge").expect("replay")
        })
    }

    #[test]
    fn empty_query_lists_verdict_first_and_caps_results() {
        let report = report();
        let hits = results(report, "");
        assert!(hits.len() <= 8, "palette exceeded its row cap");
        assert!(!hits.is_empty());
        assert_eq!(hits[0].tag, "verdict");
    }

    #[test]
    fn the_verdict_is_not_also_listed_as_a_merge() {
        let report = report();
        let verdict = report
            .final_state
            .synthesis
            .as_ref()
            .map(|s| s.content.trim().to_owned())
            .expect("verdict");
        assert!(!all(report)
            .iter()
            .any(|h| { h.tag == "merge" && verdict.starts_with(h.title.trim_end_matches('…')) }));
    }

    #[test]
    fn titles_are_unique_across_rounds() {
        let hits = all(report());
        let unique: std::collections::HashSet<_> = hits
            .iter()
            .map(|h| h.title.trim_end_matches('…').trim().to_lowercase())
            .collect();
        assert_eq!(unique.len(), hits.len(), "duplicate titles in the palette");
    }

    #[test]
    fn a_missing_word_matches_nothing() {
        assert!(results(report(), "zzzz-not-present").is_empty());
    }
}
