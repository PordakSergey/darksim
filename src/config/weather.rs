//! `config/weather.toml`: дождь, снегопады, туман и жара.

use anyhow::{Result, ensure};
use serde::Deserialize;

use super::{Section, check_percent, check_positive};
use crate::world::Season;

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WeatherConfig {
    pub hours: [f32; 2],
    pub spring: ChancesConfig,
    pub summer: ChancesConfig,
    pub autumn: ChancesConfig,
    pub winter: ChancesConfig,
    pub rain: RainConfig,
    pub heat: HeatConfig,
}

/// Как часто бывает каждая погода. Важно только, во сколько раз одно число
/// больше другого.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChancesConfig {
    pub clear: u32,
    pub overcast: u32,
    pub rain: u32,
    pub heat: u32,
    pub fog: u32,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RainConfig {
    pub cooler: f32,
    pub chill: f32,
    pub growth: u32,
    pub dry_hours: f32,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HeatConfig {
    pub warmer: f32,
    pub hard_above: f32,
    pub speed: u32,
    pub tiring: u32,
    pub wither_above: f32,
}

impl WeatherConfig {
    pub fn chances(&self, season: Season) -> &ChancesConfig {
        match season {
            Season::Spring => &self.spring,
            Season::Summer => &self.summer,
            Season::Autumn => &self.autumn,
            Season::Winter => &self.winter,
        }
    }
}

impl Section for WeatherConfig {
    const FILE: &'static str = "weather.toml";
    const DEFAULTS: &'static str = include_str!("../../config/weather.toml");

    fn check(&self) -> Result<()> {
        let [from, to] = self.hours;
        check_positive("hours", from)?;
        ensure!(
            from <= to && to <= 1000.0,
            "hours: второе число не меньше первого"
        );
        for (name, chances) in [
            ("spring", &self.spring),
            ("summer", &self.summer),
            ("autumn", &self.autumn),
            ("winter", &self.winter),
        ] {
            let all = [
                chances.clear,
                chances.overcast,
                chances.rain,
                chances.heat,
                chances.fog,
            ];
            ensure!(all.iter().all(|&one| one <= 1000), "{name}: не больше 1000");
            ensure!(
                all.iter().any(|&one| one > 0),
                "{name}: нужна хоть одна погода"
            );
        }
        for (name, value) in [
            ("rain.cooler", self.rain.cooler),
            ("rain.chill", self.rain.chill),
            ("heat.warmer", self.heat.warmer),
        ] {
            ensure!((0.0..=100.0).contains(&value), "{name}: от 0 до 100");
        }
        for (name, value) in [
            ("rain.growth", self.rain.growth),
            ("heat.tiring", self.heat.tiring),
        ] {
            ensure!((1..=1000).contains(&value), "{name}: от 1 до 1000");
        }
        check_percent("heat.speed", self.heat.speed)?;
        ensure!(self.heat.speed > 0, "heat.speed: больше нуля");
        for (name, value) in [
            ("heat.hard_above", self.heat.hard_above),
            ("heat.wither_above", self.heat.wither_above),
        ] {
            ensure!(value.abs() <= 100.0, "{name}: от -100 до 100");
        }
        check_positive("rain.dry_hours", self.rain.dry_hours)
    }
}
