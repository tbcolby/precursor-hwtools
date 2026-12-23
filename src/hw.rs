//! The only file that touches `com` and `llio`. Reads fill a `Snapshot`; the two
//! writes (GPIO direction, UART mux) are separate methods that `app.rs` calls only
//! for effects the core produced after a confirmation.

use com::Com;
use hwtools_core::{Mux, Snapshot};
use llio::{Llio, UartType};

pub struct Hw {
    com: Com,
    llio: Llio,
}

impl Hw {
    pub fn new(xns: &xous_names::XousNames) -> Self {
        Self { com: Com::new(xns).expect("can't connect to COM"), llio: Llio::new(xns) }
    }

    /// Values that never change while the app runs. Read once, and again on an explicit refresh.
    pub fn read_static(&mut self, s: &mut Snapshot) {
        s.ec_git = self.com.get_ec_git_rev().ok();
        s.ec_fw = self.com.get_ec_sw_tag().ok().map(|t| (t.maj as u32, t.min as u32, t.rev as u32));
        s.soc_rev = self.llio.soc_gitrev().ok().map(|t| (t.maj as u32, t.min as u32, t.rev as u32, t.commit));
        s.dna = self.llio.soc_dna().ok();
    }

    /// Battery, EC uptime, ADC rails and the accelerometer: what the System tab refreshes.
    pub fn read_system(&mut self, s: &mut Snapshot) {
        let stats = self.com.get_batt_stats_blocking().ok();
        s.batt_voltage_mv = stats.map(|b| b.voltage as u32);
        s.batt_soc = stats.map(|b| b.soc as u32);
        s.batt_current_ma = stats.map(|b| b.current as i32);
        s.batt_remaining_mah = stats.map(|b| b.remaining_capacity as u32);
        s.charging = self.com.is_charging().ok();
        s.ec_uptime_ms = self.com.get_ec_uptime().ok();
        s.vbus_raw = self.llio.adc_vbus().ok();
        s.temp_raw = self.llio.adc_temperature().ok();
        s.vccint_raw = self.llio.adc_vccint().ok();
        s.vccaux_raw = self.llio.adc_vccaux().ok();
        // Called "gyro" upstream; the part is an accelerometer.
        s.gyro = self.com.gyro_read_blocking().ok().map(|(x, y, z, _id)| (x as i16, y as i16, z as i16));
    }

    /// The two ADC-capable GPIO pins (read-only).
    pub fn read_gpio(&mut self, s: &mut Snapshot) {
        s.gpio2_raw = self.llio.adc_gpio2().ok();
        s.gpio5_raw = self.llio.adc_gpio5().ok();
    }

    /// WRITE: GPIO direction mask (bit set = output).
    pub fn write_gpio_directions(&mut self, mask: u8) {
        log::info!("GPIO direction mask -> {mask:08b}");
        self.llio.gpio_data_direction(mask).ok();
    }

    /// WRITE: UART mux. Kernel and Application disable WFI; Log re-enables it.
    pub fn write_uart_mux(&mut self, mux: Mux) {
        log::info!("UART mux -> {}", mux.label());
        let t = match mux {
            Mux::Kernel => UartType::Kernel,
            Mux::Log => UartType::Log,
            Mux::Application => UartType::Application,
        };
        self.llio.set_uart_mux(t).ok();
    }
}
