# Native presentation layer

A bespoke desktop window over the same report the web dashboard reads. This
directory contains presentation only: no deliberation, provider, retrieval or
scoring logic lives here.

## Run

```bash
cargo run --release --manifest-path rust/Cargo.toml --bin think-tank-app -- converge
cargo run --release --manifest-path rust/Cargo.toml --bin think-tank-app -- --list
THINK_TANK_REDUCE_MOTION=1 cargo run …          # start with motion suppressed
```

The window loads one recorded scenario through the real agent loop against the
local stub (no network), then renders it. `converge` and `forced` are the
available recordings.

## Design system

| Token | Value | Use |
|---|---|---|
| background | `#0A0D11` with three low-alpha blooms + tiled grain | canvas, never a flat fill |
| surface | `glass(0.16 … 0.75)` over the backdrop | panels, inset cards, hover |
| ink / soft / muted / faint | `#EFF3F7` / `#D3DBE4` / `#9BA6B4` / `#7C8796` | 15.8 / 12.6 / 7.2 / 4.8 : 1 on the panel |
| brass | `#E6B45C` | decision, focus, the Arbiter |
| jade / vermilion | `#64D6A4` / `#E86B5F` | converged / forced, support / oppose |
| cobalt / violet | `#6EA8FE` / `#BC8DEA` | Researcher / Visionary |

Type scale (points): display 17–31 (Archivo, weight pinned per family through the
`wght` axis), body 10.5–15 (Inter), metrics 10.5–30 (Geist Mono). Spacing is a
4-point rhythm: 4 / 8 / 12 / 16 / 24 / 32 / 48. Nothing is set on egui's default
font stack or default widget style.

Depth is three cues, never one: a translucent fill, a soft shadow, and a 1px top
sheen. Hairlines alone never delimit a surface.

## Motion contract

* Springs (`motion::Spring`, stiffness 180–320) drive selection, the score ring,
  and every value tween. They integrate the real frame delta and settle; they are
  not fixed-duration easings.
* Pointer feedback uses short exponential approaches (55 ms hover, 30 ms press).
* Changing selection resets a reveal spring: the inspector fades and lifts 12 pt
  into place over ~200 ms, so the interface answers the action instead of cutting.
* Continuous flow (comet along the active pipeline edge, breathing active node)
  only runs on the active step and only while the window is repainting.
* When nothing is animating the app stops requesting frames (`request_repaint_after`
  500 ms), so an idle window costs nothing.
* `THINK_TANK_REDUCE_MOTION=1` or the header toggle (also `M`) snaps springs and
  removes pulses. The macOS accessibility flag is not exposed by the windowing
  stack, so it cannot be read here; that is a known limitation, not an omission.

## Keyboard

| Key | Action |
|---|---|
| `←` / `→` | previous / next step |
| `1` … `5` | Researcher, Skeptic, Visionary, Synthesizer, Arbiter |
| `0` | the verdict |
| `↑` / `↓` | previous / next round |
| `Shift` + `↑` / `↓` | jump five steps |
| `Space` | play / pause the replay |
| `Home` / `End` | first / last step |
| `[` / `]` | previous / next drawer tab |
| `D` | expand / collapse the drawer |
| `M` | reduced motion |
| `Cmd/Ctrl + K` | jump to any claim, challenge, idea, round or the verdict |
| `Esc` | close the palette, then collapse the drawer |

Every custom-painted control registers an accessibility label and role through
`Response::widget_info`, so the window is navigable by assistive technology even
though it is painted rather than assembled from stock widgets. Focusable controls
paint a 2 pt brass ring with a soft halo whenever `Response::has_focus()` is true,
so Tab traversal is visible rather than implied.

The command palette (`palette.rs`) searches every artefact by text with a small
ranking ladder (prefix > word prefix > substring > subsequence). It is painted,
but its query field is a real `TextEdit` so IME, selection and paste behave
natively.

## Layout

* ≥ 1200 pt: argument rail | process + score ledger + grounding | inspector + provenance.
* 900–1200 pt: rail | process, ledger, grounding, inspector stacked.
* < 900 pt: single column with a horizontal step strip; the pipeline becomes a
  vertical list below 560 pt.
* The drawer height is computed from its wrapped tab rows, not hard-coded.

## Verification

```bash
cargo test --manifest-path rust/Cargo.toml --test native_ui
```

This renders the real `eframe::App` through `egui_kittest`/wgpu at 1× and 2×,
five window classes, every step, the drawer, both outcomes and reduced motion;
PNGs land in `rust/target/tmp/ui-shots`. A missing glyph panics and a near-flat
frame fails the test. Keyboard, playback, Tab focus and the palette are asserted
directly; `focus-tab.png` and `palette.png` are written for inspection.

Not verified here: a screen-reader session, macOS system-level reduced-motion,
and real GPU behaviour other than the Metal adapter on this machine.
