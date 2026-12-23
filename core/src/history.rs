//! The last few minutes of readings, kept in memory only.

use crate::convert::{temp_c, Snapshot};
use std::collections::VecDeque;

/// Five minutes at one reading every two seconds.
pub const KEEP: usize = 150;
/// Readings needed before guessing how long the battery lasts (20 seconds).
const ENOUGH: usize = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trace {
    Current,
    Voltage,
    Temperature,
}

impl Trace {
    pub const ALL: [Trace; 3] = [Trace::Current, Trace::Voltage, Trace::Temperature];

    pub fn label(self) -> &'static str {
        match self {
            Trace::Current => "Battery current",
            Trace::Voltage => "Battery voltage",
            Trace::Temperature => "Chip temperature",
        }
    }

    pub fn unit(self) -> &'static str {
        match self {
            Trace::Current => "mA",
            Trace::Voltage => "mV",
            Trace::Temperature => "C",
        }
    }

    /// The least a graph spans, so that the last digit's jitter doesn't look like news.
    fn least_span(self) -> i32 {
        match self {
            Trace::Current | Trace::Voltage => 40,
            Trace::Temperature => 6,
        }
    }

    fn read(self, s: &Snapshot) -> Option<i32> {
        match self {
            Trace::Current => s.batt_current_ma,
            Trace::Voltage => s.batt_voltage_mv.map(|v| v as i32),
            Trace::Temperature => s.temp_raw.map(temp_c),
        }
    }
}

/// One reading of every trace; all `None` marks a pause (the app was in the background).
type Sample = [Option<i32>; 3];

#[derive(Default)]
pub struct History {
    samples: VecDeque<Sample>,
}

impl History {
    fn add(&mut self, s: Sample) {
        if self.samples.len() == KEEP {
            self.samples.pop_front();
        }
        self.samples.push_back(s);
    }

    pub fn push(&mut self, s: &Snapshot) { self.add(Trace::ALL.map(|t| t.read(s))); }

    /// Leave a gap: time passed without readings.
    pub fn pause(&mut self) {
        if self.samples.back().is_some_and(|s| s.iter().any(Option::is_some)) {
            self.add([None; 3]);
        }
    }

    /// Oldest first.
    pub fn trace(&self, t: Trace) -> impl Iterator<Item = Option<i32>> + '_ { self.samples.iter().map(move |s| s[t as usize]) }

    /// Least and greatest reading kept.
    pub fn range(&self, t: Trace) -> Option<(i32, i32)> {
        let seen = || self.trace(t).flatten();
        Some((seen().min()?, seen().max()?))
    }

    /// The trace as line segments in a box `w` by `h`, the newest reading at the right edge.
    pub fn segments(&self, t: Trace, w: i32, h: i32) -> Vec<((i32, i32), (i32, i32))> {
        let Some((lo, hi)) = self.range(t) else { return Vec::new() };
        let span = (hi as i64 - lo as i64).max(t.least_span() as i64);
        let base = (lo as i64 + hi as i64 - span).div_euclid(2);
        let from = KEEP - self.samples.len();
        let at = |i: usize, v: i32| {
            let x = (from + i) as i32 * w / (KEEP as i32 - 1);
            (x, h - ((v as i64 - base) * h as i64 / span).clamp(0, h as i64) as i32)
        };
        let v: Vec<Option<i32>> = self.trace(t).collect();
        (1..v.len()).filter_map(|i| Some((at(i - 1, v[i - 1]?), at(i, v[i]?)))).collect()
    }

    /// How long the battery lasts at the average draw of the readings kept, in words.
    pub fn time_left(&self, s: &Snapshot) -> String {
        if s.charging == Some(true) || s.batt_current_ma.is_some_and(|c| c > 0) {
            return "Charging.".into();
        }
        let draws: Vec<i64> = self.trace(Trace::Current).flatten().filter(|c| *c < 0).map(|c| -(c as i64)).collect();
        let Some(mah) = s.batt_remaining_mah else { return "The battery gauge gives no reading.".into() };
        if draws.len() < ENOUGH {
            return "Watching the draw to work out the time left.".into();
        }
        let minutes = mah as i64 * 60 * draws.len() as i64 / draws.iter().sum::<i64>();
        format!("At this draw the battery lasts about {} h {} min.", minutes / 60, minutes % 60 / 10 * 10)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snap(ma: i32) -> Snapshot {
        Snapshot { batt_current_ma: Some(ma), batt_remaining_mah: Some(957), batt_voltage_mv: Some(3950), ..Default::default() }
    }

    #[test]
    fn time_left_is_charge_over_average_draw() {
        let mut h = History::default();
        assert!(h.time_left(&snap(-110)).starts_with("Watching"));
        for i in 0..20 {
            h.push(&snap(if i % 2 == 0 { -100 } else { -120 }));
        }
        // 957 / 110 = 8.7 h = 8 h 42 min, given to ten minutes.
        assert_eq!(h.time_left(&snap(-120)), "At this draw the battery lasts about 8 h 40 min.");
        assert_eq!(h.time_left(&snap(300)), "Charging.");
        assert!(h.time_left(&Snapshot::default()).contains("no reading"));
    }

    #[test]
    fn keeps_five_minutes_and_shows_gaps() {
        let mut h = History::default();
        h.pause();
        assert_eq!(h.trace(Trace::Current).count(), 0);
        for i in 0..400 {
            h.push(&snap(-i));
        }
        assert_eq!(h.trace(Trace::Current).count(), KEEP);
        assert_eq!(h.range(Trace::Current), Some((-399, -250)));
        assert_eq!(h.range(Trace::Temperature), None);
        assert!(h.segments(Trace::Temperature, 300, 60).is_empty());
        assert_eq!(h.segments(Trace::Current, 300, 60).len(), KEEP - 1);
        h.pause();
        h.pause();
        h.push(&snap(-5));
        h.push(&snap(-6));
        // One gap: the segments into and out of it are missing.
        assert_eq!(h.segments(Trace::Current, 300, 60).len(), KEEP - 3);
    }

    #[test]
    fn a_graph_stays_in_its_box() {
        let mut h = History::default();
        for v in [i32::MIN, i32::MAX, 0, -1, 7] {
            h.push(&snap(v));
        }
        for (a, b) in h.segments(Trace::Current, 300, 60) {
            for (x, y) in [a, b] {
                assert!((0..=300).contains(&x) && (0..=60).contains(&y), "{x} {y}");
            }
        }
        // A steady reading is a level line through the middle.
        let mut h = History::default();
        h.push(&snap(-110));
        h.push(&snap(-110));
        let (a, b) = h.segments(Trace::Current, 298, 60)[0];
        assert_eq!((a.1, b), (30, (298, 30)));
        assert!(h.time_left(&snap(-1)).starts_with("Watching"));
    }
}
