//! Времена года: какой сейчас день, сколько градусов и лежит ли снег.

mod leaves;
mod snowfall;

use std::f32::consts::{PI, TAU};

use serde::{Deserialize, Serialize};

use super::{
    scene::Scene,
    time::{DayTime, HOURS_IN_DAY},
};
use crate::config::SeasonsConfig;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Season {
    Spring,
    Summer,
    Autumn,
    Winter,
}

impl Season {
    const ALL: [Self; 4] = [Self::Spring, Self::Summer, Self::Autumn, Self::Winter];

    /// Время года по счёту: после зимы снова весна.
    fn from_number(number: i32) -> Self {
        Self::ALL[number.rem_euclid(4) as usize]
    }
}

/// Число в календаре.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Date {
    pub season: Season,
    /// День этого времени года, считая с 1.
    pub day: u32,
}

/// Снег. Накапливается в мороз и тает в тепло, поэтому его нельзя просто
/// вычислить по часам, как положение солнца.
#[derive(Clone, Copy, Default, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Snow {
    /// Сколько лежит: 0 нисколько, 1 сплошь.
    pub cover: f32,
    /// Насколько сильно идёт, от 0 до 1.
    pub falling: f32,
}

/// Сколько дней прошло от начала весны первого года.
fn days_since_spring(time: DayTime, config: &SeasonsConfig) -> f32 {
    let before = config.start_season as u32 * config.season_days + config.start_day - 1;
    (before + time.day()) as f32 + time.hours() / HOURS_IN_DAY
}

pub fn date(time: DayTime, config: &SeasonsConfig) -> Date {
    let day = days_since_spring(time, config) as u32;
    Date {
        season: Season::from_number((day / config.season_days) as i32),
        day: day % config.season_days + 1,
    }
}

/// Температура на улице, градусы.
pub fn temperature(time: DayTime, config: &SeasonsConfig) -> f32 {
    // Отсчёт от середины весны: от середины до середины температура плавно
    // меняется от одного среднего к другому.
    let position = days_since_spring(time, config) / config.season_days as f32 - 0.5;
    let number = position.floor();
    let average = |number: f32| {
        let season = Season::from_number(number as i32);
        config.temperature.of(season)
    };
    let share = (1.0 - ((position - number) * PI).cos()) / 2.0;
    let base = average(number) + (average(number + 1.0) - average(number)) * share;
    // Теплее всего в три часа дня.
    base + config.temperature.swing * ((time.hours() - 15.0) / HOURS_IN_DAY * TAU).cos()
}

impl Scene {
    pub fn date(&self) -> Date {
        date(self.time, &self.config.seasons)
    }

    pub fn outdoor_temperature(&self) -> f32 {
        temperature(self.time, &self.config.seasons)
    }

    /// Снег, ягоды, рыба, грядки и огонь в очагах. `hours`: сколько прошло игровых часов.
    pub(super) fn update_weather(&mut self, hours: f32) {
        let config = self.config.clone();
        let outdoors = self.outdoor_temperature();
        let is_frost = outdoors < 0.0;
        let change = if is_frost {
            hours / config.seasons.snow.cover_hours
        } else {
            -hours / config.seasons.snow.melt_hours
        };
        self.snow.cover = (self.snow.cover + change).clamp(0.0, 1.0);
        // Пока снег не лёг, он валит. Потом лишь немного сыплет.
        let falling = match is_frost {
            true if self.snow.cover < 1.0 => 1.0,
            true => 0.3,
            false => 0.0,
        };
        let step = hours * 2.0; // начинается и стихает за полчаса
        self.snow.falling += (falling - self.snow.falling).clamp(-step, step);

        let berries = &config.hunger.berries;
        if self.snow.cover > 0.5 {
            self.bushes.freeze(berries.regrow_hours);
        } else if outdoors > berries.grow_above {
            self.bushes.grow(hours);
        }
        let share = if is_frost {
            config.fishing.frost_percent as f32 / 100.0
        } else {
            1.0
        };
        self.fishery.wait(hours * share);
        self.burn_hearths(hours);
        self.grow_fields(hours);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        config::Config,
        world::map::{Map, Tile, TileKind},
    };

    /// Полдень через столько дней от начала игры.
    fn noon(days: u32) -> DayTime {
        let mut time = DayTime::new(12.0);
        for _ in 0..days {
            time.advance(1.0, 1.0);
        }
        time
    }

    #[test]
    fn year_goes_round() {
        let config = Config::default().seasons;
        let dates: Vec<Date> = (0..13).map(|day| date(noon(day), &config)).collect();
        assert_eq!((dates[0].season, dates[0].day), (Season::Spring, 2));
        assert_eq!((dates[2].season, dates[2].day), (Season::Summer, 1));
        assert_eq!((dates[8].season, dates[8].day), (Season::Winter, 1));
        assert_eq!(dates[12], dates[0], "через год то же самое");
    }

    #[test]
    fn temperature_is_smooth_and_follows_the_seasons() {
        let config = Config::default().seasons;
        let mut time = DayTime::new(0.0);
        let mut previous = temperature(time, &config);
        let (mut low, mut high) = (previous, previous);
        for _ in 0..12 * 24 {
            time.advance(1.0, 24.0); // час
            let now = temperature(time, &config);
            assert!((now - previous).abs() < 3.0, "{previous} {now}");
            (low, high) = (low.min(now), high.max(now));
            previous = now;
        }
        assert!(low < -14.0 && high > 24.0, "{low} {high}");
        assert!(temperature(noon(0), &config) > config.temperature.winter + 15.0);
    }

    #[test]
    fn snow_covers_the_ground_in_winter_and_melts_in_spring() {
        let tile = Tile {
            kind: TileKind::Grass,
            height: 0.3,
        };
        let mut scene = Scene::empty(Map::from_fn(|_, _| tile));
        let mut run = |days: u32| {
            for _ in 0..days * 24 {
                scene.time.advance(1.0, 24.0);
                scene.update_weather(1.0);
            }
            (scene.date().season, scene.snow.cover)
        };
        assert_eq!(run(4), (Season::Summer, 0.0));
        let (season, cover) = run(6);
        assert_eq!(season, Season::Winter);
        assert!(cover > 0.95, "{cover}");
        let (season, cover) = run(3);
        assert_eq!(season, Season::Spring);
        assert!(cover < 0.05, "{cover}");
    }
}
