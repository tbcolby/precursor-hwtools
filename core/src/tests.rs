use crate::app::{Confirm, Effect, HwApp, Mux, Tab};
use crate::convert::*;
use crate::settings::{Settings, SETTINGS_VERSION};
use precursor_appkit_core::keys::Key;

fn app() -> HwApp { HwApp::new(Settings::default()) }

fn press(a: &mut HwApp, keys: &[Key]) -> Vec<Effect> {
    let mut all = Vec::new();
    for &k in keys {
        all.extend(a.on_key(k));
    }
    all
}

// ----------------------------------------------------------------- the write rule

#[test]
fn nothing_is_written_at_startup_or_when_browsing() {
    // Audit: UartTab::new wrote the mux at launch; refresh() wrote GPIO directions every 2 s.
    let mut a = app();
    assert!(a.confirm.is_none());
    assert_eq!(a.out_mask, 0);
    assert_eq!(a.mux, None);
    // Browse every tab and press every navigation key: no hardware effect.
    let fx = press(
        &mut a,
        &[Key::F(2), Key::Down, Key::Down, Key::Char('3'), Key::Up, Key::Left, Key::Right, Key::Right, Key::F(1), Key::Char('d'), Key::Char('d')],
    );
    assert!(fx.is_empty(), "{fx:?}");
}

#[test]
fn restoring_without_changes_writes_nothing() {
    let mut a = app();
    assert!(a.restore().is_empty());
    assert!(a.on_background().is_empty());
    // Leaving an untouched app is only a Leave.
    assert_eq!(a.on_key(Key::F(4)), vec![Effect::Leave]);
}

#[test]
fn gpio_output_needs_confirmation() {
    let mut a = app();
    press(&mut a, &[Key::F(2), Key::Char('4')]);
    assert_eq!(a.selected_pin, 4);
    // Requesting does not write.
    assert!(a.on_key(Key::Char('o')).is_empty());
    assert_eq!(a.confirm, Some(Confirm::GpioOutput(4)));
    assert_eq!(a.out_mask, 0);
    // Cancel: still nothing.
    assert!(a.on_key(Key::Backspace).is_empty());
    assert_eq!(a.confirm, None);
    assert_eq!(a.out_mask, 0);
    // Request again and confirm: exactly one write.
    a.on_key(Key::Char('o'));
    let fx = a.on_key(Key::Enter);
    assert_eq!(fx, vec![Effect::SetGpioDirections(0b0001_0000)]);
    assert_eq!(a.out_mask, 0b0001_0000);
}

#[test]
fn digit_keys_select_pins_without_writing() {
    // Audit: pressing a digit on an input pin switched it to output at once.
    let mut a = app();
    a.on_key(Key::F(2));
    for d in '0'..='7' {
        assert!(a.on_key(Key::Char(d)).is_empty());
        assert_eq!(a.selected_pin, d as u8 - b'0');
    }
    assert_eq!(a.out_mask, 0);
}

#[test]
fn digits_one_two_three_are_not_tab_switches() {
    // Audit: global 1/2/3 stole pins 1, 2, 3 from the GPIO tab.
    let mut a = app();
    a.on_key(Key::F(2));
    a.on_key(Key::Char('2'));
    assert_eq!(a.tab, Tab::Gpio);
    assert_eq!(a.selected_pin, 2);
}

#[test]
fn setting_back_to_input_is_immediate_and_only_for_our_pins() {
    let mut a = app();
    a.on_key(Key::F(2));
    a.on_key(Key::Char('1'));
    a.on_key(Key::Char('o'));
    a.on_key(Key::Enter);
    a.on_key(Key::Char('6'));
    a.on_key(Key::Char('o'));
    assert_eq!(a.on_key(Key::Enter), vec![Effect::SetGpioDirections(0b0100_0010)]);
    a.on_key(Key::Char('1'));
    assert_eq!(a.on_key(Key::Char('i')), vec![Effect::SetGpioDirections(0b0100_0000)]);
    // A pin this app never changed: no write.
    a.on_key(Key::Char('3'));
    assert!(a.on_key(Key::Char('i')).is_empty());
}

#[test]
fn already_output_pin_does_not_ask_again() {
    let mut a = app();
    a.on_key(Key::F(2));
    a.on_key(Key::Char('o'));
    a.on_key(Key::Enter);
    assert!(a.on_key(Key::Char('o')).is_empty());
    assert!(a.confirm.is_none());
}

#[test]
fn uart_mux_needs_confirmation_and_is_restored() {
    let mut a = app();
    a.on_key(Key::F(3));
    assert!(a.on_key(Key::Char('k')).is_empty());
    assert_eq!(a.confirm, Some(Confirm::Mux(Mux::Kernel)));
    assert_eq!(a.mux, None);
    assert!(a.on_key(Key::F(4)).is_empty()); // F4 cancels the dialog, it does not leave
    assert_eq!(a.confirm, None);
    assert_eq!(a.mux, None);
    a.on_key(Key::Char('k'));
    assert_eq!(a.on_key(Key::Enter), vec![Effect::SetUartMux(Mux::Kernel)]);
    assert_eq!(a.mux, Some(Mux::Kernel));
    // Leaving restores Log (re-enabling WFI) before it leaves.
    assert_eq!(a.on_key(Key::F(4)), vec![Effect::SetUartMux(Mux::Log), Effect::Leave]);
    assert_eq!(a.mux, Some(Mux::Log));
    // And a second restore has nothing left to do.
    assert!(a.restore().is_empty());
}

#[test]
fn uart_application_mux_also_restored_on_background() {
    let mut a = app();
    a.on_key(Key::F(3));
    a.on_key(Key::Char('a'));
    a.on_key(Key::Enter);
    assert_eq!(a.on_background(), vec![Effect::SetUartMux(Mux::Log)]);
}

#[test]
fn choosing_log_is_a_confirmed_write_but_not_restored() {
    // Selecting Log re-enables WFI (upstream warns it can be unsafe), so it is confirmed too.
    let mut a = app();
    a.on_key(Key::F(3));
    a.on_key(Key::Char('l'));
    assert!(a.confirm_lines().join(" ").contains("SPI NOR"));
    assert_eq!(a.on_key(Key::Enter), vec![Effect::SetUartMux(Mux::Log)]);
    assert!(a.restore().is_empty());
    // Asking for what is already set doesn't ask.
    a.on_key(Key::Char('l'));
    assert!(a.confirm.is_none());
}

#[test]
fn confirm_text_names_the_consequence() {
    let mut a = app();
    a.on_key(Key::F(3));
    a.on_key(Key::Char('k'));
    let t = a.confirm_lines().join(" ");
    assert!(t.contains("WFI") && t.contains("battery") && t.contains("debug connector"));
    a.on_key(Key::Backspace);
    a.on_key(Key::F(2));
    a.on_key(Key::Char('o'));
    let t = a.confirm_lines().join(" ");
    assert!(t.contains("OUTPUT") && t.contains("never sets the output level") && t.contains("go back to input"));
}

#[test]
fn background_cancels_a_pending_confirmation() {
    let mut a = app();
    a.on_key(Key::F(2));
    a.on_key(Key::Char('o'));
    assert!(a.confirm.is_some());
    assert!(a.on_background().is_empty());
    assert!(a.confirm.is_none());
    // Coming back, Enter does not resurrect the request.
    assert!(a.on_key(Key::Enter).is_empty());
}

#[test]
fn other_keys_do_not_confirm() {
    let mut a = app();
    a.on_key(Key::F(2));
    a.on_key(Key::Char('o'));
    for k in [Key::Char('y'), Key::Char(' '), Key::Up, Key::Right, Key::F(1)] {
        assert!(a.on_key(k).is_empty());
        assert!(a.confirm.is_some());
    }
    assert_eq!(a.out_mask, 0);
}

#[test]
fn leaving_resets_gpio_and_mux_together() {
    let mut a = app();
    a.on_key(Key::F(2));
    a.on_key(Key::Char('0'));
    a.on_key(Key::Char('o'));
    a.on_key(Key::Enter);
    a.on_key(Key::F(3));
    a.on_key(Key::Char('k'));
    a.on_key(Key::Enter);
    let fx = a.on_key(Key::Char('q'));
    assert_eq!(fx, vec![Effect::SetGpioDirections(0), Effect::SetUartMux(Mux::Log), Effect::Leave]);
}

// ----------------------------------------------------------------- quit and settings

#[test]
fn quit_keys_leave() {
    // Audit: `q` only broke out of the key loop and left the app running with a dead pump.
    for k in [Key::F(4), Key::Backspace, Key::Char('q'), Key::Char('Q')] {
        let mut a = app();
        assert_eq!(a.on_key(k), vec![Effect::Leave], "{k:?}");
    }
    // From every tab.
    for t in [Key::F(1), Key::F(2), Key::F(3)] {
        let mut a = app();
        a.on_key(t);
        assert_eq!(a.on_key(Key::F(4)).last(), Some(&Effect::Leave));
    }
}

#[test]
fn tabs_switch_with_f_keys_and_arrows() {
    let mut a = app();
    a.on_key(Key::F(3));
    assert_eq!(a.tab, Tab::Uart);
    a.on_key(Key::Right);
    assert_eq!(a.tab, Tab::System);
    a.on_key(Key::Left);
    assert_eq!(a.tab, Tab::Uart);
    a.on_key(Key::Left);
    assert_eq!(a.tab, Tab::Gpio);
    a.on_key(Key::F(1));
    assert_eq!(a.tab, Tab::System);
}

#[test]
fn settings_save_only_when_dirty() {
    // Audit: save ran unconditionally on quit, and load never matched what save wrote.
    let mut a = app();
    assert_eq!(a.take_save(), None);
    a.on_key(Key::F(2));
    assert_eq!(a.take_save(), Some(Settings { version: SETTINGS_VERSION, last_tab: 1 }));
    assert_eq!(a.take_save(), None, "saved once");
    a.on_key(Key::F(2)); // same tab: not dirty
    assert_eq!(a.take_save(), None);
    // Moving around the GPIO tab or toggling the DNA display is not a saved setting.
    a.on_key(Key::Down);
    a.on_key(Key::F(1));
    a.on_key(Key::Char('d'));
    assert_eq!(a.take_save(), Some(Settings { version: SETTINGS_VERSION, last_tab: 0 }));
}

#[test]
fn read_only_blocks_saving() {
    let mut a = app();
    a.read_only = true;
    a.on_key(Key::F(3));
    assert_eq!(a.take_save(), None);
}

#[test]
fn settings_roundtrip_and_restore_last_tab() {
    let s = Settings { version: SETTINGS_VERSION, last_tab: 2 };
    let json = serde_json::to_string(&s).unwrap();
    let back: Settings = serde_json::from_str(&json).unwrap();
    assert_eq!(back, s);
    assert_eq!(HwApp::new(back).tab, Tab::Uart);
    // A bad tab number falls back to System.
    assert_eq!(HwApp::new(Settings { version: 1, last_tab: 99 }).tab, Tab::System);
    assert!(Settings { version: SETTINGS_VERSION + 1, last_tab: 0 }.is_newer());
    assert!(!Settings::default().is_newer());
}

#[test]
fn saved_settings_never_carry_hardware_state() {
    // GPIO directions and the mux are not in the stored record at all.
    let json = serde_json::to_string(&Settings::default()).unwrap();
    assert!(!json.contains("gpio") && !json.contains("mux") && !json.contains("uart"));
}

#[test]
fn system_tab_keys() {
    let mut a = app();
    assert_eq!(a.on_key(Key::Char('r')), vec![Effect::Refresh]);
    assert_eq!(a.on_key(Key::Enter), vec![Effect::Refresh]);
    assert!(!a.reveal_dna);
    a.on_key(Key::Char('d'));
    assert!(a.reveal_dna);
}

// ----------------------------------------------------------------- conversions

#[test]
fn gpio_threshold_matches_the_displayed_voltage() {
    // Audit: the comment said 1.5 V = raw 1200, but the display's own conversion put 1200 at 0.97 V.
    assert_eq!(gpio_mv(1200), 966);
    assert!(!gpio_level(1200));
    let t = gpio_threshold_raw();
    assert!(gpio_mv(t) >= GPIO_THRESHOLD_MV, "{t} -> {} mV", gpio_mv(t));
    assert!(gpio_mv(t - 1) < GPIO_THRESHOLD_MV);
    assert!(gpio_level(t) && !gpio_level(t - 1));
    assert!(gpio_level(4095));
    assert!(!gpio_level(0));
}

#[test]
fn conversions() {
    assert_eq!(vbus_mv(1000), 5030);
    // 0.12304 * raw - 273.15, rounded: 22.146, 31.74 (used to read 31), -0.05, -273.15.
    assert_eq!(temp_c(2400), 22);
    assert_eq!(temp_c(2478), 32);
    assert_eq!(temp_c(2219), 0);
    assert_eq!(temp_c(0), -273);
    assert_eq!(rail_mv(4095), 2999);
    assert_eq!(rail_mv(0), 0);
    assert_eq!(volts(3987), "3.98 V");
    assert_eq!(volts(5030), "5.03 V");
    assert_eq!(volts(0), "0.00 V");
    assert_eq!(volts(12), "0.01 V");
}

#[test]
fn percent_is_clamped() {
    // Audit: a gas-gauge reading above 100 drew the fill outside the bar.
    assert_eq!(percent(250), 100);
    assert_eq!(percent(40), 40);
    assert_eq!(bar_fill(250, 116), 116);
    assert_eq!(bar_fill(50, 116), 58);
    assert_eq!(bar_fill(0, 116), 0);
    assert_eq!(bar_fill(100, 116), 116);
}

#[test]
fn durations() {
    assert_eq!(duration_hms(0), "0s");
    assert_eq!(duration_hms(59_999), "59s");
    assert_eq!(duration_hms(61_000), "1m 1s");
    assert_eq!(duration_hms(3_661_000), "1h 1m 1s");
    assert_eq!(duration_hms(90_061_000), "25h 1m 1s");
}

#[test]
fn dna_is_masked_by_default() {
    // Audit: the unique device identifier was shown in full (shared screenshots leak it).
    let dna = 0x0123_4567_89ab_cdef;
    assert_eq!(dna_text(dna, false), "************cdef");
    assert_eq!(dna_text(dna, true), "0123456789abcdef");
    assert!(!dna_text(dna, false).contains("0123"));
    assert_eq!(dna_text(0xab, false), "************00ab");
}

fn rows(s: &Snapshot, reveal: bool) -> Vec<(String, String)> {
    system_sections(s, reveal).into_iter().flat_map(|sec| sec.rows.into_iter().map(|(l, v)| (l.to_string(), v))).collect()
}

fn find(r: &[(String, String)], label: &str) -> String { r.iter().find(|(l, _)| l == label).unwrap().1.clone() }

#[test]
fn empty_snapshot_shows_na() {
    let r = rows(&Snapshot::default(), false);
    assert_eq!(r.len(), 14);
    assert!(r.iter().all(|(_, v)| v == "N/A"));
}

#[test]
fn full_snapshot_text() {
    let s = Snapshot {
        batt_voltage_mv: Some(3987),
        batt_soc: Some(87),
        batt_current_ma: Some(120),
        batt_remaining_mah: Some(850),
        charging: Some(true),
        ec_uptime_ms: Some(3_661_000),
        ec_git: Some((0xdead_beef, true)),
        ec_fw: Some((0, 9, 14)),
        soc_rev: Some((0, 9, 12, Some(0x1234_abcd))),
        dna: Some(0x0123_4567_89ab_cdef),
        vbus_raw: Some(1000),
        temp_raw: Some(2400),
        vccint_raw: Some(1365),
        vccaux_raw: Some(2000),
        gyro: Some((-3, 4, 1000)),
        gpio2_raw: None,
        gpio5_raw: None,
    };
    let r = rows(&s, false);
    assert_eq!(find(&r, "Voltage"), "3.98 V");
    assert_eq!(find(&r, "Charge"), "87%");
    assert_eq!(find(&r, "Current"), "+120 mA (charging)");
    assert_eq!(find(&r, "Remaining"), "850 mAh");
    assert_eq!(find(&r, "EC uptime"), "1h 1m 1s");
    assert_eq!(find(&r, "EC git"), "deadbeef dirty");
    assert_eq!(find(&r, "EC fw"), "v0.9.14");
    assert_eq!(find(&r, "SoC"), "v0.9.12 (1234abcd)");
    assert_eq!(find(&r, "DNA"), "************cdef");
    assert_eq!(find(&r, "VBUS"), "5.03 V");
    assert_eq!(find(&r, "Accel"), "-3 4 1000");
    assert_eq!(find(&rows(&s, true), "DNA"), "0123456789abcdef");
}

#[test]
fn current_signs() {
    let mk = |c, ch| Snapshot { batt_current_ma: Some(c), charging: ch, ..Default::default() };
    assert_eq!(find(&rows(&mk(-85, Some(false)), false), "Current"), "-85 mA (discharging)");
    assert_eq!(find(&rows(&mk(-85, None), false), "Current"), "-85 mA (discharging)");
    assert_eq!(find(&rows(&mk(0, Some(false)), false), "Current"), "+0 mA");
    assert_eq!(find(&rows(&mk(40, Some(false)), false), "Current"), "+40 mA");
}

#[test]
fn charge_over_100_is_shown_as_100() {
    let s = Snapshot { batt_soc: Some(180), ..Default::default() };
    assert_eq!(find(&rows(&s, false), "Charge"), "100%");
}
