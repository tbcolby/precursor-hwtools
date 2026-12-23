//! Raw readings to display text. All integer maths, no floats.

/// One snapshot of everything the System and GPIO tabs show. `None` = unavailable.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub batt_voltage_mv: Option<u32>,
    pub batt_soc: Option<u32>,
    pub batt_current_ma: Option<i32>,
    pub batt_remaining_mah: Option<u32>,
    pub charging: Option<bool>,
    pub ec_uptime_ms: Option<u64>,
    /// (git revision, dirty)
    pub ec_git: Option<(u32, bool)>,
    /// (major, minor, revision)
    pub ec_fw: Option<(u32, u32, u32)>,
    /// (major, minor, revision, commit)
    pub soc_rev: Option<(u32, u32, u32, Option<u32>)>,
    pub dna: Option<u64>,
    pub vbus_raw: Option<u16>,
    pub temp_raw: Option<u16>,
    pub vccint_raw: Option<u16>,
    pub vccaux_raw: Option<u16>,
    pub gyro: Option<(i16, i16, i16)>,
    pub gpio2_raw: Option<u16>,
    pub gpio5_raw: Option<u16>,
}

/// ADC full scale for the GPIO inputs, in millivolts. Unverified against the board's
/// dividers (see the README); the number is used consistently so display and threshold agree.
pub const GPIO_FULL_SCALE_MV: u32 = 3300;
/// A reading at or above this many millivolts is shown as logic 1.
pub const GPIO_THRESHOLD_MV: u32 = 1500;

pub fn gpio_mv(raw: u16) -> u32 { raw as u32 * GPIO_FULL_SCALE_MV / 4096 }

/// Smallest raw reading that shows as logic 1, derived from the same conversion as the display.
pub fn gpio_threshold_raw() -> u16 { (GPIO_THRESHOLD_MV * 4096).div_ceil(GPIO_FULL_SCALE_MV) as u16 }

/// Logic level of a GPIO ADC reading.
pub fn gpio_level(raw: u16) -> bool { raw >= gpio_threshold_raw() }

pub fn vbus_mv(raw: u16) -> u32 { raw as u32 * 503 / 100 }

/// Die temperature in whole degrees Celsius, rounded. The scale is the one
/// `shellchat`'s `sensors` command uses (0.12304 C per count from -273.15 C).
pub fn temp_c(raw: u16) -> i32 { (raw as i32 * 12_304 - 27_315_000 + 50_000).div_euclid(100_000) }

/// VCCINT / VCCAUX in millivolts (3 V full scale, 12 bit).
pub fn rail_mv(raw: u16) -> u32 { raw as u32 * 3000 / 4096 }

/// `3.98 V` from millivolts (truncated to 10 mV).
pub fn volts(mv: u32) -> String { format!("{}.{:02} V", mv / 1000, (mv % 1000) / 10) }

pub fn percent(p: u32) -> u32 { p.min(100) }

/// Width in pixels of a bar `inner` wide filled to `pct` percent; never exceeds `inner`.
pub fn bar_fill(pct: u32, inner: u32) -> u32 { inner * percent(pct) / 100 }

pub fn duration_hms(total_ms: u64) -> String {
    let s = total_ms / 1000;
    let (h, m, sec) = (s / 3600, (s % 3600) / 60, s % 60);
    if h > 0 {
        format!("{h}h {m}m {sec}s")
    } else if m > 0 {
        format!("{m}m {sec}s")
    } else {
        format!("{sec}s")
    }
}

/// The SoC DNA is a unique device identifier: masked unless the user asks for it.
pub fn dna_text(dna: u64, reveal: bool) -> String {
    if reveal {
        format!("{dna:016x}")
    } else {
        format!("************{:04x}", dna & 0xffff)
    }
}

pub struct Section {
    pub title: &'static str,
    pub rows: Vec<(&'static str, String)>,
}

fn or_na<T>(v: Option<T>, f: impl FnOnce(T) -> String) -> String { v.map(f).unwrap_or_else(|| "N/A".into()) }

/// The System tab as sections of label/value rows.
pub fn system_sections(s: &Snapshot, reveal_dna: bool) -> Vec<Section> {
    let current = match (s.batt_current_ma, s.charging) {
        (Some(c), Some(true)) => format!("{c:+} mA (charging)"),
        (Some(c), _) if c < 0 => format!("{c} mA (discharging)"),
        (Some(c), _) => format!("{c:+} mA"),
        (None, _) => "N/A".into(),
    };
    vec![
        Section {
            title: "BATTERY",
            rows: vec![
                ("Voltage", or_na(s.batt_voltage_mv, volts)),
                ("Charge", or_na(s.batt_soc, |p| format!("{}%", percent(p)))),
                ("Current", current),
                ("Remaining", or_na(s.batt_remaining_mah, |c| format!("{c} mAh"))),
            ],
        },
        Section {
            title: "SYSTEM",
            rows: vec![
                ("EC uptime", or_na(s.ec_uptime_ms, duration_hms)),
                ("EC git", or_na(s.ec_git, |(r, d)| format!("{r:08x}{}", if d { " dirty" } else { "" }))),
                ("EC fw", or_na(s.ec_fw, |(a, b, c)| format!("v{a}.{b}.{c}"))),
                (
                    "SoC",
                    or_na(s.soc_rev, |(a, b, c, commit)| match commit {
                        Some(h) => format!("v{a}.{b}.{c} ({h:08x})"),
                        None => format!("v{a}.{b}.{c}"),
                    }),
                ),
                ("DNA", or_na(s.dna, |d| dna_text(d, reveal_dna))),
            ],
        },
        Section {
            title: "ADC / SENSORS",
            rows: vec![
                ("VBUS", or_na(s.vbus_raw, |r| volts(vbus_mv(r)))),
                ("Temp", or_na(s.temp_raw, |r| format!("{} C", temp_c(r)))),
                ("VccInt", or_na(s.vccint_raw, |r| volts(rail_mv(r)))),
                ("VccAux", or_na(s.vccaux_raw, |r| volts(rail_mv(r)))),
                ("Accel", or_na(s.gyro, |(x, y, z)| format!("{x} {y} {z}"))),
            ],
        },
    ]
}
