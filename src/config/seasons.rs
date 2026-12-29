//! `config/seasons.toml`: времена года и погода.

use anyhow::{Result, ensure};
use serde::Deserialize;

use super::{Section, check_positive};
use crate::world::Season;

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SeasonsConfig {
    pub season_days: u32,
    pub start_season: Season,
    pub start_day: u32,
    pub temperature: TemperatureConfig,
    pub snow: SnowConfig,
    pub leaves: LeavesConfig,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TemperatureConfig {
    pub spring: f32,
    pub summer: f32,
    pub autumn: f32,
    pub winter: f32,
    pub swing: f32,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SnowConfig {
    pub cover_hours: f32,
    pub melt_hours: f32,
}

/// Сроки в процентах времени года: начало и конец.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LeavesConfig {
    pub bud: [u32; 2],
    pub turn: [u32; 2],
    pub fall: [u32; 2],
}

impl TemperatureConfig {
    /// Средняя температура в середине времени года.
    pub fn of(&self, season: Season) -> f32 {
        match season {
            Season::Spring => self.spring,
            Season::Summer => self.summer,
            Season::Autumn => self.autumn,
            Season::Winter => self.winter,
        }
    }
}

impl Section for SeasonsConfig {
    const FILE: &'static str = "seasons.toml";
    const DEFAULTS: &'static str = include_str!("../../config/seasons.toml");

    fn check(&self) -> Result<()> {
        ensure!(
            (1..=100).contains(&self.season_days),
            "season_days: от 1 до 100"
        );
        ensure!(
            (1..=self.season_days).contains(&self.start_day),
            "start_day: от 1 до {}",
            self.season_days
        );
        let temperature = &self.temperature;
        for (name, value) in [
            ("spring", temperature.spring),
            ("summer", temperature.summer),
            ("autumn", temperature.autumn),
            ("winter", temperature.winter),
            ("swing", temperature.swing),
        ] {
            ensure!(value.abs() <= 100.0, "temperature.{name}: от -100 до 100");
        }
        let leaves = &self.leaves;
        for (name, [from, to]) in [
            ("bud", leaves.bud),
            ("turn", leaves.turn),
            ("fall", leaves.fall),
        ] {
            ensure!(
                from < to && to <= 100,
                "leaves.{name}: два числа от 0 до 100, второе больше"
            );
        }
        check_positive("snow.cover_hours", self.snow.cover_hours)?;
        check_positive("snow.melt_hours", self.snow.melt_hours)
    }
}
