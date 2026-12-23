//! HW Tools core: readout formatting, settings and the state machine that decides
//! when hardware may be written. No Xous dependencies.
//!
//! The rule this crate enforces: **a hardware write only ever comes out of
//! [`HwApp`] as an [`Effect`] after the user pressed Enter on a confirmation
//! screen, or as the restore-to-safe-state effect when the app is left or goes
//! to the background.** Nothing is written at launch, on a timer or while
//! drawing. Views are read-only by default.

pub mod app;
pub mod convert;
pub mod history;
pub mod settings;

pub use app::{Confirm, Effect, HwApp, Mux, Tab};
pub use convert::Snapshot;
pub use history::History;
pub use settings::Settings;

#[cfg(test)]
mod tests;
