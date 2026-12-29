//! Игровое время суток.

use serde::{Deserialize, Serialize};

pub const HOURS_IN_DAY: f32 = 24.0;

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct DayTime {
    /// Сколько полных суток прошло с начала игры.
    day: u32,
    hours: f32,
}

impl DayTime {
    /// `hours`: от 0 до 24.
    pub fn new(hours: f32) -> Self {
        Self {
            day: 0,
            hours: hours.rem_euclid(HOURS_IN_DAY),
        }
    }

    pub fn day(self) -> u32 {
        self.day
    }

    pub fn hours(self) -> f32 {
        self.hours
    }

    /// Сейчас между этими часами? Промежуток может идти через полночь.
    pub fn is_between(self, from: f32, to: f32) -> bool {
        if from <= to {
            (from..to).contains(&self.hours)
        } else {
            self.hours >= from || self.hours < to
        }
    }

    /// Сдвигает время вперёд на `seconds` реальных секунд. После полуночи снова 0.
    /// `day_seconds`: сколько таких секунд в сутках.
    pub fn advance(&mut self, seconds: f32, day_seconds: f32) {
        let hours = self.hours + seconds * HOURS_IN_DAY / day_seconds;
        self.day += (hours / HOURS_IN_DAY) as u32;
        self.hours = hours.rem_euclid(HOURS_IN_DAY);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn day_wraps_around_midnight() {
        let mut time = DayTime::new(23.0);
        time.advance(25.0, 300.0); // два игровых часа
        assert_eq!(time.day(), 1);
        assert!((time.hours() - 1.0).abs() < 1e-3);
    }

    #[test]
    fn night_goes_through_midnight() {
        let is_night = |hour| DayTime::new(hour).is_between(21.0, 6.0);
        assert!(is_night(21.0) && is_night(23.9) && is_night(0.0) && is_night(5.9));
        assert!(!is_night(6.0) && !is_night(12.0) && !is_night(20.9));
        assert!(DayTime::new(13.0).is_between(12.0, 14.0));
        assert!(!DayTime::new(15.0).is_between(12.0, 14.0));
    }
}
