# HW Tools

**A stethoscope for an open-source heart.** Hardware readouts for the [Precursor](https://precursor.dev) handheld: battery, embedded controller (EC), SoC, ADC rails, the two readable GPIO pins, and the UART mux.

Precursor is open hardware, so you can audit the schematic. Reading what it is doing right now is the runtime half of that: this app shows measurements, not intentions.

**It reads by default and writes only when you say so.** The System tab and the GPIO tab only read. The two things that can change hardware (GPIO pin direction, UART routing) each ask first, say what the consequence is, and are set to the safe default (pins to input, UART to Log) when you leave the app or switch to another one. Nothing is written when the app starts, on a timer, or from stored settings.

Version 0.3. Not tested on a real device. It was run on Xous in an emulator, where the readings are placeholders; the app is only meaningful on real hardware.

## Tabs

### System (read-only)

Refreshed every 2 seconds while the app is in front (nothing ticks in the background).

| Section | Shows |
|---|---|
| Battery | voltage, charge % with a bar (clamped to 100), current (signed, charging/discharging), remaining mAh |
| System | EC uptime, EC git revision, EC firmware version, SoC version, SoC DNA |
| ADC / sensors | VBUS, die temperature, VccInt, VccAux, accelerometer X Y Z |

The SoC DNA is a unique device identifier, so it is masked (`************cdef`) until you press `d`. EC and SoC version values and the DNA do not change while the app runs: they are read once and again on `r`, not every 2 seconds.

Temperature uses the same scale as the `sensors` command of `shellchat`; the accelerometer row (`Accel`) shows raw counts. Neither is calibrated.

### Trends (read-only)

Battery current, battery voltage and chip temperature over the last five minutes that the app was in front, one reading every 2 seconds, with the lowest and highest. A gap means the app was in the background. Each graph fits its own readings but never magnifies less than 40 mA, 40 mV or 6 C, so jitter in the last digit stays small.

After 20 seconds it also says how long the battery lasts at the average draw of those readings: the charge the gauge reports divided by the current. It is an estimate, and the draw changes with what the device is doing. Nothing is stored.

### GPIO (read-only until you confirm)

Shows the 8 battery-compartment GPIO pins. Only pins 2 and 5 can be read (ADC); their level is inferred at 1.5 V from the same conversion shown next to it. **The voltage scale (3.3 V full scale) is not verified against the board's dividers.** The other pins cannot be read through the current `llio` API, and the output level cannot be set at all (`llio` has no wrapper for the data-out register), so the old Out column and toggle keys are gone.

The one thing you can do is switch a pin to output:

1. Select a pin (`0`-`7` or Up/Down). This only moves the cursor.
2. Press `o`. A confirmation says what will happen: the pin drives whatever level the SoC has latched (low after reset), and anything wired to it that drives high will fight it.
3. Press Enter to write the direction. Backspace cancels.

`i` returns a pin this app made an output back to input at once (no confirmation: it is the safe direction). When you leave the app or it goes to the background, every pin goes back to input. Directions are never saved or restored.

### UART mux (read-only until you confirm)

The old "UART monitor" captured nothing (its log held one placeholder line and its TX box only wrote to the app log), so it is now just what it always really was: a selector for where the serial port is routed. It does not capture or send serial data.

`k` Kernel, `l` Log, `a` Application, each with a confirmation. The `llio` service ties this to the CPU's idle: Kernel and Application **disable WFI** so the console works (the battery drains faster and the console goes to the debug connector); Log **re-enables WFI**, which upstream warns is unsafe if timing-critical work such as SPI NOR flashing is under way. The app does not know which mux is current until you set one, and says so. When you leave or switch away, Kernel/Application is set back to Log. The mux is never saved or restored from storage.

## Keys

The `∴` menu key belongs to the OS and is not used.

| Key | Action |
|---|---|
| F1 / F2 / F3 | System / GPIO / UART mux tab |
| Left / Right | previous / next tab |
| Backspace, F4 or `q` | quit (sets pins to input and UART to Log first, if this app changed them); on a confirmation, Backspace or F4 cancels instead |
| System: `r` or Enter | refresh everything |
| System: `d` | show or mask the SoC DNA |
| GPIO: `0`-`7`, Up/Down | select a pin (never changes it) |
| GPIO: `o` / `i` | request output (confirmation) / back to input |
| UART: `k` / `l` / `a` | request Kernel / Log / Application (confirmation) |
| Confirmation: Enter | do it; any other key is ignored, Backspace or F4 cancels |

## Storage

Dictionary `hwtools`, key `settings`: a versioned JSON record `{ "version": 1, "last_tab": n }`. It is written only when you changed tab, when the app goes to the background or you leave, by replacing the key in its own basis, and is reloaded when the set of open PDDB bases changes. A record that can't be read or is from a newer version is left alone. The 0.1 binary `hwtools.settings` record (which never loaded correctly) is ignored, and no hardware state is stored.

## What changed from 0.1

- Quit left the app running with a dead refresh thread; it now leaves through the OS, saves and restores the hardware.
- Settings never loaded (9 bytes written, 10 required) and the 0.1 save didn't compile; now a versioned record, dirty-only.
- The UART mux was written at launch (clearing the WFI override) and the GPIO direction was rewritten every 2 seconds, and both were restored from storage; both now need a confirmation and are reverted.
- Digits `1`/`2`/`3` switched tabs instead of selecting pins; tabs are F1-F3 and arrows.
- The screen only redrew on the next 2-second tick after a key; it now redraws after every key.
- Static values are no longer re-read every refresh (about 12 IPC calls each time before).
- The fake UART monitor and the output toggle that wrote nothing are removed. The DNA is masked, the GPIO threshold matches the displayed voltage, and percent is clamped.
- Chat registration (which reserves an input line) is now a framebuffer app.

## Layout

- `core/` (`hwtools-core`): `app.rs` (keys to hardware-write effects, confirmations, restore), `convert.rs` (readout text), `history.rs` (trends), `settings.rs`. No Xous dependencies; 33 host tests, including that no key sequence writes without a confirmation.
- `src/hw.rs`: the only file that calls `com` and `llio`; `src/app.rs` performs effects and draws; `src/main.rs` routes messages and runs the refresh pump (stopped in the background).
- `manifest-fragment.json`: the `hwtools` entry for `apps/manifest.json`. `capture.py`: Renode sequence (unrun; it cancels every confirmation).

## Not yet possible

GPIO output levels and reading the other six pins (need `llio` wrappers for the data registers), serial capture and TX (needs kernel support).

## Build

```bash
xous-dev-toolkit/bin/integrate --xous-root ~/xous-core --grade precursor-hwtools
cd precursor-hwtools/core && cargo test
```

## Author

Made by Tyler Colby, [Colby's Data Movers, LLC](https://colbysdatamovers.com). Licensed under the Apache License 2.0; see [LICENSE](LICENSE).
