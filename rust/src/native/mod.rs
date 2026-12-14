//! Native desktop presentation layer.
//!
//! A bespoke window over the same report the web dashboard reads: custom paint,
//! variable-weight typography, spring motion and keyboard-first navigation. The
//! deliberation loop, providers and scoring are untouched — this module only
//! renders what [`crate::uireport`] already produced.

pub mod app;
pub mod motion;
pub mod paint;
pub mod palette;
pub mod report;
pub mod theme;
pub mod widgets;

pub use app::ThinkTankApp;
pub use report::Report;
