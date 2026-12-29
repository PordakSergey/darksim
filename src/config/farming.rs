//! `config/farming.toml`: грядки.

use anyhow::{Result, ensure};
use serde::Deserialize;

use super::{Section, check_percent, check_positive};

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FarmingConfig {
    pub dig_seconds: f32,
    pub sow_seconds: f32,
    pub harvest_seconds: f32,
    pub grow_hours: f32,
    pub grow_above: f32,
    pub sow_above: f32,
    pub frost_below: f32,
    /// `yield` в Rust служебное слово, поэтому в коде поле зовётся иначе.
    #[serde(rename = "yield")]
    pub harvest: u32,
    pub food_percent: u32,
}

impl Section for FarmingConfig {
    const FILE: &'static str = "farming.toml";
    const DEFAULTS: &'static str = include_str!("../../config/farming.toml");

    fn check(&self) -> Result<()> {
        check_positive("dig_seconds", self.dig_seconds)?;
        check_positive("sow_seconds", self.sow_seconds)?;
        check_positive("harvest_seconds", self.harvest_seconds)?;
        check_positive("grow_hours", self.grow_hours)?;
        for (name, value) in [
            ("grow_above", self.grow_above),
            ("sow_above", self.sow_above),
            ("frost_below", self.frost_below),
        ] {
            ensure!(value.abs() <= 100.0, "{name}: от -100 до 100");
        }
        ensure!(
            self.frost_below <= self.grow_above,
            "frost_below не может быть выше grow_above"
        );
        ensure!((1..=1000).contains(&self.harvest), "yield: от 1 до 1000");
        check_percent("food_percent", self.food_percent)?;
        ensure!(self.food_percent > 0, "food_percent: больше нуля");
        Ok(())
    }
}
