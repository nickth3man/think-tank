//! Headless render and interaction checks for the native window.
//!
//! These run the real `eframe::App` against the real replayed report and write
//! PNGs to `target/tmp/ui-shots` for inspection. They are the visual regression
//! harness: a missing glyph panics, a blank frame fails, and every declared
//! viewport has to render without a layout panic.

use std::sync::{Mutex, OnceLock};

use think_tank::native::report::Step;
use think_tank::native::{Report, ThinkTankApp};

/// Replaying mutates process-wide environment and the shared stub, so every
/// load is serialized even when tests run on parallel threads.
fn load(scenario: &str) -> Report {
    static LOCK: Mutex<()> = Mutex::new(());
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    Report::load(scenario).unwrap_or_else(|e| panic!("replay {scenario}: {e}"))
}

fn report() -> &'static Report {
    static REPORT: OnceLock<Report> = OnceLock::new();
    REPORT.get_or_init(|| load("converge"))
}

fn forced() -> &'static Report {
    static REPORT: OnceLock<Report> = OnceLock::new();
    REPORT.get_or_init(|| load("forced"))
}

fn shots_dir() -> std::path::PathBuf {
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("ui-shots");
    std::fs::create_dir_all(&dir).expect("create the screenshot directory");
    dir
}

fn render(
    name: &str,
    report: Report,
    size: egui::Vec2,
    dpr: f32,
    prepare: impl FnOnce(&mut ThinkTankApp),
) -> image::RgbaImage {
    let mut harness = egui_kittest::Harness::builder()
        .with_size(size)
        .with_pixels_per_point(dpr)
        .wgpu()
        .build_eframe(|cc| {
            ThinkTankApp::new(
                cc,
                report,
                vec!["converge".to_owned(), "forced".to_owned()],
                "converge".to_owned(),
            )
        });
    // Settled values make the visual diff meaningful; motion itself is covered
    // by the keyboard/playback tests and the "motion" shot below.
    harness.state_mut().set_reduced(true);
    prepare(harness.state_mut());
    harness.run_steps(10);
    let image = harness.render().expect("render the native window");
    let path = shots_dir().join(format!("{name}.png"));
    image.save(&path).expect("write the screenshot");
    assert!(
        image.width() > 0 && image.height() > 0,
        "{name}: empty image"
    );
    image
}

fn colour_spread(image: &image::RgbaImage) -> usize {
    use std::collections::HashSet;
    let mut seen = HashSet::new();
    for pixel in image.pixels().step_by(37) {
        seen.insert((pixel[0], pixel[1], pixel[2]));
        if seen.len() > 64 {
            break;
        }
    }
    seen.len()
}

#[test]
fn renders_wide_at_one_and_two_x() {
    for (dpr, name) in [(1.0, "wide-1x"), (2.0, "wide-2x")] {
        let image = render(
            name,
            report().clone(),
            egui::vec2(1440.0, 900.0),
            dpr,
            |_| {},
        );
        assert_eq!(image.width(), (1440.0 * dpr) as u32);
        assert!(
            colour_spread(&image) > 24,
            "{name}: frame is nearly a single colour"
        );
    }
}

#[test]
fn renders_every_window_class() {
    for (name, size) in [
        ("wide-1920", egui::vec2(1920.0, 1080.0)),
        ("mid-1024", egui::vec2(1024.0, 768.0)),
        ("compact-760", egui::vec2(760.0, 540.0)),
        ("narrow-390", egui::vec2(390.0, 844.0)),
        ("short-1280x560", egui::vec2(1280.0, 560.0)),
    ] {
        let image = render(name, report().clone(), size, 1.0, |_| {});
        assert!(
            colour_spread(&image) > 20,
            "{name}: frame is nearly a single colour"
        );
    }
}

#[test]
fn renders_each_step_and_the_drawer() {
    for step in Step::ALL
        .iter()
        .copied()
        .chain(std::iter::once(Step::Final))
    {
        let image = render(
            &format!("step-{}", step.id()),
            report().clone(),
            egui::vec2(1440.0, 900.0),
            1.0,
            |app| app.select(1, step),
        );
        assert!(colour_spread(&image) > 24, "{}: flat frame", step.id());
    }
    let _ = render(
        "drawer-open",
        report().clone(),
        egui::vec2(1440.0, 900.0),
        1.0,
        |app| app.set_drawer(true),
    );
    let _ = render(
        "reduced-motion",
        report().clone(),
        egui::vec2(1440.0, 900.0),
        1.0,
        |app| app.set_reduced(true),
    );
    // One frame group with motion enabled, to prove the animated path renders.
    let _ = render(
        "motion-on",
        report().clone(),
        egui::vec2(1440.0, 900.0),
        1.0,
        |app| app.set_reduced(false),
    );
}

#[test]
fn renders_the_forced_outcome() {
    let image = render(
        "forced-outcome",
        forced().clone(),
        egui::vec2(1440.0, 900.0),
        1.0,
        |app| app.select(1, Step::Final),
    );
    assert!(colour_spread(&image) > 24);
}

#[test]
fn tab_traverses_controls_and_paints_a_focus_ring() {
    let mut harness = egui_kittest::Harness::builder()
        .with_size(egui::vec2(1440.0, 900.0))
        .wgpu()
        .build_eframe(|cc| {
            ThinkTankApp::new(
                cc,
                report().clone(),
                vec!["converge".to_owned()],
                "converge".to_owned(),
            )
        });
    harness.run_steps(2);
    let first = harness.ctx.memory(|m| m.focused());
    harness.key_press(egui::Key::Tab);
    harness.run_steps(2);
    let second = harness.ctx.memory(|m| m.focused());
    assert!(first.is_some() || second.is_some(), "Tab focused nothing");
    assert_ne!(first, second, "Tab did not move focus");
    // Render the focused frame so the ring is inspectable, not just asserted.
    let image = harness.render().expect("render focused frame");
    image
        .save(shots_dir().join("focus-tab.png"))
        .expect("write focus screenshot");
}

#[test]
fn command_palette_opens_searches_and_jumps() {
    let mut harness = egui_kittest::Harness::builder()
        .with_size(egui::vec2(1440.0, 900.0))
        .wgpu()
        .build_eframe(|cc| {
            ThinkTankApp::new(
                cc,
                report().clone(),
                vec!["converge".to_owned()],
                "converge".to_owned(),
            )
        });
    harness.run_steps(2);
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::K);
    harness.run_steps(2);
    assert!(
        harness.state().palette_open(),
        "Cmd+K did not open the palette"
    );
    harness.state_mut().set_palette_query("productivity");
    harness.run_steps(3);
    let image = harness.render().expect("render palette");
    image
        .save(shots_dir().join("palette.png"))
        .expect("write palette screenshot");
    assert!(colour_spread(&image) > 24);
    harness.state_mut().set_palette_query("hybrid");
    harness.run_steps(3);
    harness
        .render()
        .expect("render hybrid palette")
        .save(shots_dir().join("palette-hybrid.png"))
        .expect("write hybrid palette screenshot");
    harness.key_press(egui::Key::Enter);
    harness.run_steps(3);
    assert!(
        !harness.state().palette_open(),
        "Enter did not close the palette"
    );
}

#[test]
fn palette_fits_a_phone_width_window() {
    let mut harness = egui_kittest::Harness::builder()
        .with_size(egui::vec2(390.0, 844.0))
        .wgpu()
        .build_eframe(|cc| {
            ThinkTankApp::new(
                cc,
                report().clone(),
                vec!["converge".to_owned()],
                "converge".to_owned(),
            )
        });
    harness.run_steps(2);
    harness.state_mut().open_palette();
    harness.state_mut().set_palette_query("remote");
    harness.run_steps(3);
    let image = harness.render().expect("render narrow palette");
    image
        .save(shots_dir().join("palette-390.png"))
        .expect("write narrow palette screenshot");
    // The card must leave a margin on both sides; sample the outer columns.
    let (w, h) = image.dimensions();
    let edge_lit = (0..h).any(|y| image.get_pixel(2, y).0[0] > 30);
    let edge_lit_r = (0..h).any(|y| image.get_pixel(w - 3, y).0[0] > 30);
    assert!(
        !edge_lit && !edge_lit_r,
        "palette card reaches a window edge"
    );
}

#[test]
fn closing_the_palette_returns_focus() {
    let mut harness = egui_kittest::Harness::builder()
        .with_size(egui::vec2(1440.0, 900.0))
        .wgpu()
        .build_eframe(|cc| {
            ThinkTankApp::new(
                cc,
                report().clone(),
                vec!["converge".to_owned()],
                "converge".to_owned(),
            )
        });
    harness.run_steps(2);
    harness.key_press(egui::Key::Tab);
    harness.run_steps(2);
    let before = harness.ctx.memory(|m| m.focused());
    assert!(
        before.is_some(),
        "nothing focused before opening the palette"
    );
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::K);
    harness.run_steps(2);
    assert!(
        harness.state().palette_open(),
        "palette did not open on Cmd+K"
    );
    harness.key_press(egui::Key::Escape);
    harness.run_steps(2);
    let after = harness.ctx.memory(|m| m.focused());
    assert_eq!(
        before, after,
        "focus was not restored after closing the palette"
    );
}

#[test]
fn clicking_outside_the_palette_dismisses_it() {
    let mut harness = egui_kittest::Harness::builder()
        .with_size(egui::vec2(1440.0, 900.0))
        .wgpu()
        .build_eframe(|cc| {
            ThinkTankApp::new(
                cc,
                report().clone(),
                vec!["converge".to_owned()],
                "converge".to_owned(),
            )
        });
    harness.run_steps(2);
    harness.key_press(egui::Key::Tab);
    harness.run_steps(2);
    let before = harness.ctx.memory(|m| m.focused());
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::K);
    harness.run_steps(2);
    assert!(harness.state().palette_open());
    let corner = egui::pos2(18.0, 18.0);
    harness
        .input_mut()
        .events
        .push(egui::Event::PointerMoved(corner));
    for pressed in [true, false] {
        harness.input_mut().events.push(egui::Event::PointerButton {
            pos: corner,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        });
    }
    harness.run_steps(2);
    assert!(
        !harness.state().palette_open(),
        "outside click did not dismiss"
    );
    assert_eq!(
        before,
        harness.ctx.memory(|m| m.focused()),
        "focus was not restored after a dismiss"
    );
}

#[test]
fn keyboard_navigation_moves_the_selection() {
    let mut harness = egui_kittest::Harness::builder()
        .with_size(egui::vec2(1440.0, 900.0))
        .wgpu()
        .build_eframe(|cc| {
            ThinkTankApp::new(
                cc,
                report().clone(),
                vec!["converge".to_owned(), "forced".to_owned()],
                "converge".to_owned(),
            )
        });
    harness.run_steps(2);
    harness.state_mut().select(1, Step::Researcher);
    harness.run_steps(2);
    harness.key_press(egui::Key::ArrowRight);
    harness.run_steps(2);
    assert_eq!(harness.state().selection(), (1, Step::Skeptic));
    harness.key_press(egui::Key::Num4);
    harness.run_steps(2);
    assert_eq!(harness.state().selection(), (1, Step::Synthesizer));
    harness.key_press(egui::Key::End);
    harness.run_steps(2);
    assert_eq!(harness.state().selection(), (2, Step::Final));
}

#[test]
fn playback_advances_and_stops_at_the_end() {
    assert_eq!(report().last_round(), 2);
    let mut harness = egui_kittest::Harness::builder()
        .with_size(egui::vec2(1440.0, 900.0))
        .with_step_dt(0.02)
        .wgpu()
        .build_eframe(|cc| {
            ThinkTankApp::new(
                cc,
                report().clone(),
                vec!["converge".to_owned()],
                "converge".to_owned(),
            )
        });
    harness.state_mut().select(1, Step::Researcher);
    harness.key_press(egui::Key::Space);
    // 11 steps at 1.15 s each, 20 ms per frame: advance well past the end.
    for _ in 0..800 {
        harness.step();
    }
    let (round, step) = harness.state().selection();
    assert_eq!((round, step), (2, Step::Final));
}
