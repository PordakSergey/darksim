//! `config/fishing.toml`: рыбалка.

use anyhow::{Result, ensure};
use serde::Deserialize;

use super::{Section, check_percent, check_positive};

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FishingConfig {
    pub catch_seconds: f32,
    pub catch: u32,
    pub basket: u32,
    pub food_percent: u32,
    pub return_hours: f32,
    pub frost_percent: u32,
}

impl Section for FishingConfig {
    const FILE: &'static str = "fishing.toml";
    const DEFAULTS: &'static str = include_str!("../../config/fishing.toml");

    fn check(&self) -> Result<()> {
        check_positive("catch_seconds", self.catch_seconds)?;
        check_positive("return_hours", self.return_hours)?;
        ensure!((1..=1000).contains(&self.catch), "catch: от 1 до 1000");
        ensure!((1..=1000).contains(&self.basket), "basket: от 1 до 1000");
        check_percent("food_percent", self.food_percent)?;
        ensure!(self.food_percent > 0, "food_percent: больше нуля");
        check_percent("frost_percent", self.frost_percent)
    }
}
