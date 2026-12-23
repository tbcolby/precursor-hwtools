//! Effects, storage and drawing for HW Tools. What may be written, and when, is decided
//! by `hwtools-core::HwApp`; this file only performs the effects it returns.

use crate::hw::Hw;
use gam::menu::Point;
use gam::GlyphStyle;
use hwtools_core::convert::{bar_fill, gpio_level, gpio_mv, system_sections, volts};
use hwtools_core::history::Trace;
use hwtools_core::{Effect, History, HwApp, Settings, Snapshot, Tab};
use precursor_appkit::screen::Screen;
use precursor_appkit::store::Store;

pub use precursor_appkit::keys::Key;

/// PDDB dictionary and key for the settings (just the last tab).
pub const DICT: &str = "hwtools";
const SETTINGS_KEY: &str = "settings";
const MARGIN: isize = 8;
/// Where the columns of the pin table begin.
const COLUMNS: [isize; 4] = [20, 70, 160, 220];

#[derive(PartialEq, Eq)]
pub enum Action {
    Stay,
    Leave,
}

pub struct App {
    screen: Screen,
    store: Store,
    hw: Hw,
    core: HwApp,
    snap: Snapshot,
    history: History,
}

impl App {
    pub fn new(xns: &xous_names::XousNames, screen: Screen, store: Store) -> Self {
        let mut app = Self { screen, store, hw: Hw::new(xns), core: HwApp::new(Settings::default()), snap: Snapshot::default(), history: History::default() };
        app.reload();
        app.hw.read_static(&mut app.snap);
        app.sample();
        app
    }

    pub fn screen(&self) -> &Screen { &self.screen }

    /// (Re)load the saved settings (at start, and when the open PDDB bases change).
    /// Hardware state is never loaded: nothing is written to the hardware from storage.
    pub fn reload(&mut self) {
        let (settings, read_only) = match self.store.load::<Settings>(SETTINGS_KEY) {
            Ok(Some(s)) if s.is_newer() => (Settings::default(), true),
            Ok(Some(s)) => (s, false),
            Ok(None) => (Settings::default(), false),
            Err(e) => {
                log::warn!("couldn't read settings: {:?}", e.kind());
                (Settings::default(), true)
            }
        };
        // Keep what this session has changed on the hardware; only the tab comes from storage.
        let tab = Tab::from_index(settings.last_tab);
        self.core.settings = settings;
        self.core.read_only = read_only;
        self.core.set_tab(tab);
        self.core.take_save(); // loading is not a change
    }

    /// Refresh the readings the visible tab shows. Reads only.
    fn refresh(&mut self) {
        match self.core.tab {
            Tab::System | Tab::Trends => self.hw.read_system(&mut self.snap),
            Tab::Gpio => self.hw.read_gpio(&mut self.snap),
            Tab::Uart => {}
        }
    }

    /// One reading for the trends, whichever tab is open. Reads only.
    fn sample(&mut self) {
        self.hw.read_system(&mut self.snap);
        self.history.push(&self.snap);
        if self.core.tab == Tab::Gpio {
            self.hw.read_gpio(&mut self.snap);
        }
    }

    pub fn on_tick(&mut self) {
        self.sample();
        self.draw();
    }

    pub fn on_foreground(&mut self) {
        self.screen.refresh_size();
        self.refresh();
        self.draw();
    }

    /// Going to the background (or leaving): put the hardware back and save settings if they changed.
    pub fn on_background(&mut self) {
        self.history.pause();
        let fx = self.core.on_background();
        self.apply(fx);
        self.save();
    }

    fn save(&mut self) {
        if let Some(s) = self.core.take_save() {
            if let Err(e) = self.store.save(SETTINGS_KEY, &s) {
                log::warn!("couldn't save settings: {:?}", e.kind());
            }
        }
    }

    pub fn on_key(&mut self, key: Key) -> Action {
        let before = self.core.tab;
        let fx = self.core.on_key(key);
        let left = self.apply(fx);
        if self.core.tab != before {
            self.refresh();
        }
        if left {
            Action::Leave
        } else {
            Action::Stay
        }
    }

    /// Perform effects in order. Returns true if one of them was `Leave`.
    fn apply(&mut self, effects: Vec<Effect>) -> bool {
        let mut leave = false;
        for e in effects {
            match e {
                Effect::Refresh => {
                    self.hw.read_static(&mut self.snap);
                    self.hw.read_system(&mut self.snap);
                }
                Effect::SetGpioDirections(mask) => self.hw.write_gpio_directions(mask),
                Effect::SetUartMux(m) => self.hw.write_uart_mux(m),
                Effect::Leave => leave = true,
            }
        }
        leave
    }

    // ---------------------------------------------------------------- drawing

    fn row(&self, y: isize, label: &str, value: &str) -> isize {
        let w = self.screen.size().x;
        let h = self.screen.line_height(GlyphStyle::Small);
        self.screen.text_in(Point::new(MARGIN, y), Point::new(MARGIN + 92, y + h), GlyphStyle::Small, label);
        self.screen.text_in(Point::new(MARGIN + 92, y), Point::new(w - MARGIN, y + h), GlyphStyle::Monospace, value);
        y + h + 2
    }

    pub fn draw(&mut self) {
        self.screen.clear();
        let tabs: Vec<String> = Tab::ALL
            .iter()
            .map(|t| if *t == self.core.tab { format!("[{}]", t.label()) } else { t.label().to_string() })
            .collect();
        let top = self.screen.header(&tabs.join(" "));
        let hint = if self.core.confirm.is_some() {
            "⏎ do it · Backspace cancel"
        } else {
            match self.core.tab {
                Tab::System => "←→ tab · r refresh · d show DNA · F4 quit",
                Tab::Trends => "←→ tab · F4 quit",
                Tab::Gpio => "←→ tab · ↑↓ pin · o output... · i input · F4 quit",
                Tab::Uart => "←→ tab · k kernel · l log · a app · F4 quit",
            }
        };
        let mut bottom = self.screen.footer(hint);
        if !self.core.status.is_empty() {
            let h = self.screen.line_height(GlyphStyle::Small);
            bottom -= h + 2;
            self.screen.text_in(
                Point::new(MARGIN, bottom + 2),
                Point::new(self.screen.size().x - MARGIN, bottom + 2 + h),
                GlyphStyle::Small,
                &self.core.status,
            );
        }
        if self.core.confirm.is_some() {
            self.draw_confirm(top, bottom);
        } else {
            match self.core.tab {
                Tab::System => self.draw_system(top),
                Tab::Trends => self.draw_trends(top, bottom),
                Tab::Gpio => self.draw_gpio(top, bottom),
                Tab::Uart => self.draw_uart(top, bottom),
            }
        }
        self.screen.flush();
    }

    fn draw_confirm(&self, top: isize, bottom: isize) {
        let mut y = top;
        for (i, line) in self.core.confirm_lines().iter().enumerate() {
            let style = if i == 0 { GlyphStyle::Bold } else { GlyphStyle::Small };
            y = self.screen.para(y, bottom, style, line);
        }
    }

    fn draw_system(&self, top: isize) {
        let mut y = top;
        for sec in system_sections(&self.snap, self.core.reveal_dna) {
            let h = self.screen.line_height(GlyphStyle::Bold);
            self.screen.text_in(Point::new(MARGIN, y), Point::new(self.screen.size().x - MARGIN, y + h), GlyphStyle::Bold, sec.title);
            y += h + 2;
            for (label, value) in &sec.rows {
                let row_y = y;
                y = self.row(y, label, value);
                if sec.title == "BATTERY" && *label == "Charge" {
                    if let Some(p) = self.snap.batt_soc {
                        self.battery_bar(row_y, p);
                    }
                }
            }
            y += 4;
        }
    }

    fn battery_bar(&self, y: isize, pct: u32) {
        let w = self.screen.size().x;
        let (x0, x1) = (w - MARGIN - 80, w - MARGIN);
        let h = self.screen.line_height(GlyphStyle::Small);
        self.screen.frame(Point::new(x0, y + 2), Point::new(x1, y + h - 2), 1);
        let fill = bar_fill(pct, (x1 - x0 - 4) as u32) as isize;
        if fill > 0 {
            self.screen.fill(Point::new(x0 + 2, y + 4), Point::new(x0 + 2 + fill, y + h - 4), gam::menu::PixelColor::Dark);
        }
    }

    /// The last five minutes, newest at the right.
    fn draw_trends(&self, top: isize, bottom: isize) {
        let s = &self.screen;
        let w = s.size().x - 2 * MARGIN;
        let small = s.line_height(GlyphStyle::Small);
        let bold = s.line_height(GlyphStyle::Bold);
        let y0 = s.para(top, bottom, GlyphStyle::Regular, &self.history.time_left(&self.snap)) + 6;
        let each = (bottom - y0) / 3;
        for (i, t) in Trace::ALL.into_iter().enumerate() {
            let y = y0 + i as isize * each;
            let now = self.history.trace(t).flatten().last();
            s.text_in(Point::new(MARGIN, y), Point::new(MARGIN + w / 2, y + bold), GlyphStyle::Bold, t.label());
            let value = now.map_or("N/A".into(), |v| format!("{v} {}", t.unit()));
            s.text_right(Point::new(MARGIN + w, y), (w / 2) as u16, GlyphStyle::Bold, &value);
            let (a, b) = (Point::new(MARGIN, y + bold + 2), Point::new(MARGIN + w, y + each - small - 8));
            s.frame(a, b, 1);
            let (gw, gh) = ((b.x - a.x - 4) as i32, (b.y - a.y - 8) as i32);
            let (ox, oy) = (a.x as i32 + 2, a.y as i32 + 4);
            let segs = self.history.segments(t, gw, gh);
            // Drawn twice, a pixel apart, so the line is two pixels thick.
            let thick = segs.iter().flat_map(|(p, q)| [0, 1].map(|d| ((ox + p.0, oy + p.1 + d), (ox + q.0, oy + q.1 + d))));
            s.lines(thick, ((a.x as i32, a.y as i32), (b.x as i32, b.y as i32)), 1);
            let note = match self.history.range(t) {
                Some((lo, hi)) => format!("5 min ago to now. Lowest {lo}, highest {hi} {}", t.unit()),
                None => "No readings".into(),
            };
            s.text_in(Point::new(MARGIN, b.y + 2), Point::new(MARGIN + w, b.y + 2 + small), GlyphStyle::Small, &note);
        }
    }

    fn draw_gpio(&self, top: isize, bottom: isize) {
        let w = self.screen.size().x;
        let h = self.screen.line_height(GlyphStyle::Monospace) + 2;
        let mut y = self.screen.para(top, top + 40, GlyphStyle::Small, "Read-only until you press o and confirm. Pins 2 and 5 can be read (ADC).");
        for (x, name) in COLUMNS.into_iter().zip(["pin", "direction", "level", "volts"]) {
            self.screen.text_in(Point::new(x, y + 2), Point::new(x + 70, y + h), GlyphStyle::Small, name);
        }
        y += h;
        for pin in 0..8u8 {
            let out = self.core.out_mask >> pin & 1 == 1;
            let raw = match pin {
                2 => self.snap.gpio2_raw,
                5 => self.snap.gpio5_raw,
                _ => None,
            };
            let (level, adc) = match (pin, raw) {
                (2 | 5, Some(r)) => (if gpio_level(r) { "1" } else { "0" }.to_string(), volts(gpio_mv(r))),
                (2 | 5, None) => ("?".into(), "N/A".into()),
                _ => ("-".into(), "-".into()),
            };
            // The font's spaces are narrower than its letters, so each column has its own place.
            for (x, cell) in COLUMNS.into_iter().zip([pin.to_string(), if out { "OUT" } else { "in" }.into(), level, adc]) {
                self.screen.text_in(Point::new(x, y), Point::new(x + 70, y + h), GlyphStyle::Monospace, &cell);
            }
            if pin == self.core.selected_pin {
                self.screen.frame(Point::new(MARGIN - 2, y - 1), Point::new(w - MARGIN + 2, y + h - 1), 1);
            }
            y += h;
        }
        self.screen.para(
            y + 4,
            bottom,
            GlyphStyle::Small,
            "Levels for 2 and 5 are inferred from the ADC at 1.5 V; the scale is unverified. Other pins can't be read. The output level can't be set from here.",
        );
    }

    fn draw_uart(&self, top: isize, bottom: isize) {
        let mux = match self.core.mux {
            None => "not changed by this app (current setting unknown)".to_string(),
            Some(m) => format!("{} (set by this app)", m.label()),
        };
        let mut y = self.screen.para(top, bottom, GlyphStyle::Bold, "UART mux");
        y = self.screen.para(y, bottom, GlyphStyle::Regular, &mux);
        y = self.screen.para(
            y,
            bottom,
            GlyphStyle::Small,
            "Chooses where the serial port is routed. Kernel and Application switch off the CPU idle (WFI) and drain the battery; Log switches it back on.",
        );
        y = self.screen.para(
            y,
            bottom,
            GlyphStyle::Small,
            "Every change asks first. When you leave or switch apps, Kernel/Application is set back to Log.",
        );
        self.screen.para(y, bottom, GlyphStyle::Small, "This app does not capture or send serial data.");
    }
}
