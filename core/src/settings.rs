//! Persisted settings. Only the last tab is kept. GPIO directions and the UART mux
//! are deliberately NOT stored: restoring them at launch would re-apply hardware
//! writes the user never asked for in this session.

use serde::{Deserialize, Serialize};

pub const SETTINGS_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    pub version: u32,
    /// 0 = System, 1 = GPIO, 2 = UART, 3 = Trends (0.2 opens System for it).
    pub last_tab: u8,
}

impl Default for Settings {
    fn default() -> Self { Self { version: SETTINGS_VERSION, last_tab: 0 } }
}

impl Settings {
    /// Was this written by a newer version (so it must not be overwritten)?
    pub fn is_newer(&self) -> bool { self.version > SETTINGS_VERSION }
}
