//! Воздух: туман у земли, дымка вдали и тени облаков. Рисует их
//! `shaders/air.glsl`, а здесь решается, сколько чего сейчас.
//!
//! Всё вычисляется из часов и погоды, поэтому в сохранении ничего нет.

use super::{random::random, scene::Scene, time::DayTime};

/// Всё от 0 до 1.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Air {
    /// Насколько густ туман у земли.
    pub mist: f32,
    /// Насколько ближе обычного даль скрывается в дымке.
    pub haze: f32,
    /// 0: туман лежит клочьями, 1: сплошь и высоко, как в туманную погоду.
    pub even: f32,
    /// Насколько темны тени облаков.
    pub cloud_shadows: f32,
}

/// Туман копится всю ночь, гуще всего перед рассветом, и тает к девяти.
fn night_mist(time: DayTime) -> f32 {
    let hours = time.hours();
    let rise = smooth((hours - 19.0) / 5.0);
    let melt = 1.0 - smooth((hours - 6.0) / 3.5);
    if hours < 12.0 { melt } else { rise }
}

impl Scene {
    pub fn air(&self) -> Air {
        let weather = &self.weather;
        // Ночь длится через полночь, а число у неё одно.
        let night = self.time.day() + u32::from(self.time.hours() >= 12.0);
        // Одни ночи почти ясные, другие туманные.
        let share = 0.35 + 0.65 * random(77, night as usize, 0, 0);
        // После дождя сыро, а ливень и жара туман разгоняют.
        let damp = 1.0 + 0.4 * weather.wet;
        let blown = (1.0 - 0.7 * weather.rain) * (1.0 - 0.7 * weather.heat);
        let night_mist = night_mist(self.time);
        let mist = (night_mist * share * damp * blown).max(weather.fog);
        Air {
            mist: mist.min(1.0),
            haze: (0.45 * night_mist).max(weather.fog),
            even: weather.fog,
            // Под сплошными тучами тень ровная, отдельных облаков не видно.
            cloud_shadows: 0.42 * (1.0 - weather.clouds) * (1.0 - 0.5 * weather.heat),
        }
    }
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{Conditions, construction::winter_meadow};

    #[test]
    fn mist_lies_at_night_and_is_gone_by_noon() {
        let mut scene = winter_meadow();
        scene.set_weather(Conditions::Clear);
        let mut at = |hours| {
            scene.time = DayTime::new(hours);
            scene.air()
        };
        assert_eq!((at(12.5).mist, at(12.5).haze), (0.0, 0.0));
        assert!(at(5.0).mist > 0.3);
        assert!(at(5.0).mist > at(8.0).mist && at(23.5).mist > at(20.0).mist);
        assert!(at(12.5).cloud_shadows > 0.0);
        scene.set_weather(Conditions::Fog);
        scene.time = DayTime::new(12.5);
        let air = scene.air();
        assert_eq!((air.mist, air.even), (1.0, 1.0));
    }

    /// Две недели без рывков: и в полночь, когда меняется число, тоже.
    #[test]
    fn air_changes_smoothly() {
        let mut scene = winter_meadow();
        scene.set_weather(Conditions::Clear);
        let mut before = scene.air();
        for minute in 0..14 * 24 * 60 {
            scene.time.advance(1.0, 24.0 * 60.0);
            let now = scene.air();
            assert!((now.mist - before.mist).abs() < 0.02, "{minute}");
            assert!((now.haze - before.haze).abs() < 0.02, "{minute}");
            before = now;
        }
    }
}
