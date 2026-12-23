//! The HW Tools state machine. Keys go in, [`Effect`]s come out; the shell performs
//! the effects against the hardware. See the crate docs for the write rule.

use crate::settings::Settings;
use precursor_appkit_core::keys::Key;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    System,
    Trends,
    Gpio,
    Uart,
}

impl Tab {
    pub const ALL: [Tab; 4] = [Tab::System, Tab::Trends, Tab::Gpio, Tab::Uart];

    pub fn index(self) -> u8 {
        match self {
            Tab::System => 0,
            Tab::Gpio => 1,
            Tab::Uart => 2,
            Tab::Trends => 3,
        }
    }

    pub fn from_index(i: u8) -> Tab {
        match i {
            1 => Tab::Gpio,
            2 => Tab::Uart,
            3 => Tab::Trends,
            _ => Tab::System,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Tab::System => "System",
            Tab::Trends => "Trends",
            Tab::Gpio => "GPIO",
            Tab::Uart => "UART mux",
        }
    }

    /// The next (`by` 1) or previous (`by` 3) tab, going round.
    fn step(self, by: usize) -> Tab {
        let at = Tab::ALL.iter().position(|t| *t == self).unwrap_or(0);
        Tab::ALL[(at + by) % Tab::ALL.len()]
    }
}

/// Where the UART output is routed (llio `UartType`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mux {
    Kernel,
    Log,
    Application,
}

impl Mux {
    pub fn label(self) -> &'static str {
        match self {
            Mux::Kernel => "Kernel",
            Mux::Log => "Log",
            Mux::Application => "Application",
        }
    }
}

/// A pending hardware write waiting for the user's Enter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Confirm {
    GpioOutput(u8),
    Mux(Mux),
}

/// What the shell must do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    /// Re-read everything, including values that never change.
    Refresh,
    /// Write the GPIO direction mask (bit set = output). The ONLY GPIO write.
    SetGpioDirections(u8),
    /// Select the UART mux. The ONLY UART write.
    SetUartMux(Mux),
    Leave,
}

pub struct HwApp {
    pub tab: Tab,
    pub settings: Settings,
    dirty: bool,
    pub selected_pin: u8,
    /// Pins this app has switched to output (bit set). Never loaded from storage.
    pub out_mask: u8,
    /// The mux this app last selected; `None` = never touched (the app does not know the current one).
    pub mux: Option<Mux>,
    pub confirm: Option<Confirm>,
    pub reveal_dna: bool,
    pub status: String,
    /// Set when stored settings could not be used: settings are not saved over them.
    pub read_only: bool,
}

impl HwApp {
    pub fn new(settings: Settings) -> Self {
        let tab = Tab::from_index(settings.last_tab);
        Self {
            tab,
            settings,
            dirty: false,
            selected_pin: 0,
            out_mask: 0,
            mux: None,
            confirm: None,
            reveal_dna: false,
            status: String::new(),
            read_only: false,
        }
    }

    pub fn set_tab(&mut self, tab: Tab) -> Vec<Effect> {
        if tab != self.tab {
            self.tab = tab;
            self.settings.last_tab = tab.index();
            self.dirty = true;
            self.status.clear();
        }
        Vec::new()
    }

    /// Settings to write now, if anything changed (and they may be written). Clears the flag.
    pub fn take_save(&mut self) -> Option<Settings> {
        if self.dirty && !self.read_only {
            self.dirty = false;
            Some(self.settings.clone())
        } else {
            None
        }
    }

    /// The effects that put the hardware back to its safe default: all GPIO pins to
    /// input, the UART mux to Log. That is not always what was set before this app
    /// ran, which `llio` can't tell us. Empty when this
    /// app changed nothing. Call on leaving and when going to the background.
    pub fn restore(&mut self) -> Vec<Effect> {
        let mut out = Vec::new();
        if self.out_mask != 0 {
            self.out_mask = 0;
            out.push(Effect::SetGpioDirections(0));
        }
        if matches!(self.mux, Some(Mux::Kernel) | Some(Mux::Application)) {
            self.mux = Some(Mux::Log);
            out.push(Effect::SetUartMux(Mux::Log));
        }
        out
    }

    pub fn on_background(&mut self) -> Vec<Effect> {
        self.confirm = None;
        self.restore()
    }

    /// Lines of the confirmation shown for the pending write.
    pub fn confirm_lines(&self) -> Vec<String> {
        match self.confirm {
            Some(Confirm::GpioOutput(pin)) => vec![
                format!("Drive GPIO{pin} as an OUTPUT?"),
                "This app never sets the output level: the pin drives whatever the SoC latched (low after reset).".into(),
                "Anything wired to it that drives high will fight it.".into(),
                "All pins go back to input when you leave or switch apps.".into(),
                "Enter: do it. Backspace: cancel.".into(),
            ],
            Some(Confirm::Mux(m)) => {
                let mut v = vec![format!("Route the UART to {}?", m.label())];
                match m {
                    Mux::Kernel | Mux::Application => {
                        v.push("This turns OFF the CPU's idle (WFI) so the console works: the battery drains faster.".into());
                        v.push("The console goes to the debug connector. It is set back to Log when you leave or switch apps.".into());
                    }
                    Mux::Log => {
                        v.push("This turns the CPU idle (WFI) back ON. Unsafe if timing-critical work is under way (for example flashing the SPI NOR).".into());
                    }
                }
                v.push("Enter: do it. Backspace: cancel.".into());
                v
            }
            None => Vec::new(),
        }
    }

    pub fn on_key(&mut self, key: Key) -> Vec<Effect> {
        if let Some(c) = self.confirm {
            return self.key_confirm(c, key);
        }
        // Global keys. Digits and letters belong to the active tab.
        match key {
            Key::F(4) | Key::Backspace | Key::Char('q') | Key::Char('Q') => {
                let mut fx = self.restore();
                fx.push(Effect::Leave);
                return fx;
            }
            Key::F(1) => return self.set_tab(Tab::System),
            Key::F(2) => return self.set_tab(Tab::Gpio),
            Key::F(3) => return self.set_tab(Tab::Uart),
            Key::Right => return self.set_tab(self.tab.step(1)),
            Key::Left => return self.set_tab(self.tab.step(3)),
            _ => {}
        }
        match self.tab {
            Tab::System => self.key_system(key),
            Tab::Trends => Vec::new(),
            Tab::Gpio => self.key_gpio(key),
            Tab::Uart => self.key_uart(key),
        }
    }

    fn key_confirm(&mut self, c: Confirm, key: Key) -> Vec<Effect> {
        match key {
            Key::Enter => {
                self.confirm = None;
                match c {
                    Confirm::GpioOutput(pin) => {
                        self.out_mask |= 1 << pin;
                        self.status = format!("GPIO{pin} is an output");
                        vec![Effect::SetGpioDirections(self.out_mask)]
                    }
                    Confirm::Mux(m) => {
                        self.mux = Some(m);
                        self.status = format!("UART mux: {}", m.label());
                        vec![Effect::SetUartMux(m)]
                    }
                }
            }
            Key::Backspace | Key::F(4) => {
                self.confirm = None;
                self.status = "Cancelled".into();
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    fn key_system(&mut self, key: Key) -> Vec<Effect> {
        match key {
            Key::Char('r') | Key::Char('R') | Key::Enter => vec![Effect::Refresh],
            Key::Char('d') | Key::Char('D') => {
                self.reveal_dna = !self.reveal_dna;
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    fn key_gpio(&mut self, key: Key) -> Vec<Effect> {
        match key {
            Key::Up => self.selected_pin = (self.selected_pin + 7) % 8,
            Key::Down => self.selected_pin = (self.selected_pin + 1) % 8,
            // Digits only select a pin; they never change it.
            Key::Char(c @ '0'..='7') => self.selected_pin = c as u8 - b'0',
            Key::Char('o') | Key::Char('O') => {
                if self.out_mask >> self.selected_pin & 1 == 1 {
                    self.status = format!("GPIO{} is already an output", self.selected_pin);
                } else {
                    self.confirm = Some(Confirm::GpioOutput(self.selected_pin));
                }
            }
            Key::Char('i') | Key::Char('I') => {
                // Back to input is the safe direction: no confirmation, but only if this app made it an output.
                if self.out_mask >> self.selected_pin & 1 == 1 {
                    self.out_mask &= !(1 << self.selected_pin);
                    self.status = format!("GPIO{} is an input", self.selected_pin);
                    return vec![Effect::SetGpioDirections(self.out_mask)];
                }
                self.status = format!("GPIO{} was not changed by this app", self.selected_pin);
            }
            _ => {}
        }
        Vec::new()
    }

    fn key_uart(&mut self, key: Key) -> Vec<Effect> {
        let target = match key {
            Key::Char('k') | Key::Char('K') => Mux::Kernel,
            Key::Char('l') | Key::Char('L') => Mux::Log,
            Key::Char('a') | Key::Char('A') => Mux::Application,
            _ => return Vec::new(),
        };
        if self.mux == Some(target) {
            self.status = format!("Already set to {}", target.label());
        } else {
            self.confirm = Some(Confirm::Mux(target));
        }
        Vec::new()
    }
}
