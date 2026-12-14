//! Native desktop window for Think Tank.
//!
//! Loads one recorded scenario through the real agent loop (local stub, no
//! network), then hands the typed report to the presentation layer.
//!
//! ```text
//! cargo run --release --manifest-path rust/Cargo.toml --bin think-tank-app -- [scenario]
//! THINK_TANK_REDUCE_MOTION=1 ... # start with motion suppressed
//! ```

use think_tank::native::{app, Report, ThinkTankApp};
use think_tank::uireport;

fn main() -> eframe::Result {
    let mut args = std::env::args().skip(1);
    let first = args.next();
    if matches!(first.as_deref(), Some("--list") | Some("-l")) {
        println!("{}", uireport::scenario_names().join("\n"));
        return Ok(());
    }
    let scenarios = uireport::scenario_names();
    let scenario = match first {
        Some(name) if scenarios.contains(&name) => name,
        Some(name) => {
            eprintln!(
                "unknown scenario {name:?}; available: {}",
                scenarios.join(", ")
            );
            std::process::exit(2);
        }
        None => scenarios
            .first()
            .cloned()
            .unwrap_or_else(|| "converge".to_owned()),
    };

    let report = match Report::load(&scenario) {
        Ok(report) => report,
        Err(error) => {
            eprintln!("cannot build the report: {error}");
            std::process::exit(1);
        }
    };

    eframe::run_native(
        "Think Tank",
        app::options(),
        Box::new(move |cc| Ok(Box::new(ThinkTankApp::new(cc, report, scenarios, scenario)))),
    )
}
