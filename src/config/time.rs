//! `config/time.toml`: длина суток и ускорение.

use anyhow::{Result, ensure};
use serde::Deserialize;

use super::{Section, check_hour, check_positive};

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TimeConfig {
    pub day_seconds: f32,
    pub start_hour: f32,
    pub fast_speed: f32,
}

impl Section for TimeConfig {
    const FILE: &'static str = "time.toml";
    const DEFAULTS: &'static str = include_str!("../../config/time.toml");

    fn check(&self) -> Result<()> {
        check_positive("day_seconds", self.day_seconds)?;
        check_positive("fast_speed", self.fast_speed)?;
        // Каждый кадр мир просчитывается мелкими шагами, и при огромном
        // ускорении их стало бы слишком много.
        ensure!(self.fast_speed <= 100.0, "fast_speed: не больше 100");
        check_hour("start_hour", self.start_hour)
    }
}
