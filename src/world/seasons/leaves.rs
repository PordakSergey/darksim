//! Листва лиственных деревьев и кустов по временам года: весной распускается,
//! осенью желтеет и облетает. Ели и сосны зелёные всегда.

use super::{Season, days_since_spring};
use crate::{
    config::SeasonsConfig,
    world::{scene::Scene, time::DayTime},
};

/// Какая сейчас листва. Это среднее по лесу: у каждого дерева срок чуть свой,
/// его добавляет шейдер (`shaders/foliage.glsl`).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Leaves {
    /// Сколько листьев на ветках: 0 ни одного, 1 все.
    pub amount: f32,
    /// Насколько пожелтели, от 0 до 1.
    pub autumn: f32,
    /// Насколько молодые и светлые, от 0 до 1.
    pub young: f32,
}

/// Вычисляется по календарю, поэтому в сохранении её нет.
pub fn leaves(time: DayTime, config: &SeasonsConfig) -> Leaves {
    let year = (days_since_spring(time, config) / config.season_days as f32).rem_euclid(4.0);
    // Какая часть этого времени года уже прошла, в процентах.
    let passed = year.fract() * 100.0;
    let share = |[from, to]: [u32; 2]| {
        let (from, to) = (from as f32, to as f32);
        ((passed - from) / (to - from)).clamp(0.0, 1.0)
    };
    let periods = &config.leaves;
    let (amount, autumn, young) = match Season::from_number(year as i32) {
        Season::Spring => (share(periods.bud), 0.0, 1.0 - share([periods.bud[0], 100])),
        Season::Summer => (1.0, 0.0, 0.0),
        Season::Autumn => (1.0 - share(periods.fall), share(periods.turn), 0.0),
        Season::Winter => (0.0, 1.0, 0.0),
    };
    Leaves {
        amount,
        autumn,
        young,
    }
}

impl Scene {
    pub fn leaves(&self) -> Leaves {
        leaves(self.time, &self.config.seasons)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;

    #[test]
    fn leaves_grow_turn_yellow_and_fall() {
        let mut config = Config::default().seasons;
        let mut at = |season, day, hour| {
            config.start_season = season;
            config.start_day = day;
            leaves(DayTime::new(hour), &config)
        };
        let budding = at(Season::Spring, 1, 14.0);
        assert!((0.1..0.9).contains(&budding.amount) && budding.young > 0.5);
        let summer = at(Season::Summer, 2, 12.0);
        assert_eq!(
            (summer.amount, summer.autumn, summer.young),
            (1.0, 0.0, 0.0)
        );
        let yellow = at(Season::Autumn, 2, 9.0);
        assert!(yellow.amount > 0.7 && yellow.autumn > 0.5, "{yellow:?}");
        let falling = at(Season::Autumn, 3, 6.0);
        assert!((0.1..0.7).contains(&falling.amount), "{falling:?}");
        assert_eq!(at(Season::Winter, 2, 12.0).amount, 0.0);
    }

    /// За час лес не меняется рывком, в том числе на границах времён года.
    #[test]
    fn leaves_change_smoothly() {
        let config = Config::default().seasons;
        let mut time = DayTime::new(0.0);
        let mut previous = leaves(time, &config);
        for _ in 0..2 * 12 * 24 {
            time.advance(1.0, 24.0);
            let now = leaves(time, &config);
            assert!((now.amount - previous.amount).abs() < 0.06, "{now:?}");
            // Цвет сбрасывается, когда листьев нет и этого не видно.
            if now.amount > 0.0 && previous.amount > 0.0 {
                assert!((now.autumn - previous.autumn).abs() < 0.06, "{now:?}");
                assert!((now.young - previous.young).abs() < 0.06, "{now:?}");
            }
            previous = now;
        }
    }
}
