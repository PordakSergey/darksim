//! `config/hunger.toml`: голод и ягодные кусты.

use anyhow::{Result, ensure};
use serde::Deserialize;

use super::{Section, check_percent, check_positive};

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HungerConfig {
    pub hours_full: f32,
    pub hungry_below: u32,
    pub starving_speed: u32,
    pub berries: BerriesConfig,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BerriesConfig {
    pub bush_percent: f32,
    pub bush_yield: u32,
    pub food_percent: u32,
    pub eat_seconds: f32,
    pub gather_seconds: f32,
    pub regrow_hours: f32,
    pub grow_above: f32,
}

impl Section for HungerConfig {
    const FILE: &'static str = "hunger.toml";
    const DEFAULTS: &'static str = include_str!("../../config/hunger.toml");

    fn check(&self) -> Result<()> {
        check_positive("hours_full", self.hours_full)?;
        check_percent("hungry_below", self.hungry_below)?;
        check_percent("starving_speed", self.starving_speed)?;
        ensure!(self.starving_speed > 0, "starving_speed: больше нуля");

        let berries = &self.berries;
        ensure!(
            (0.0..=100.0).contains(&berries.bush_percent),
            "berries.bush_percent = {}, а нужно от 0 до 100",
            berries.bush_percent
        );
        ensure!(
            (1..=1000).contains(&berries.bush_yield),
            "berries.bush_yield: от 1 до 1000"
        );
        check_percent("berries.food_percent", berries.food_percent)?;
        ensure!(
            berries.food_percent > 0,
            "berries.food_percent: больше нуля"
        );
        check_positive("berries.eat_seconds", berries.eat_seconds)?;
        check_positive("berries.gather_seconds", berries.gather_seconds)?;
        ensure!(
            berries.grow_above.abs() <= 100.0,
            "berries.grow_above: от -100 до 100"
        );
        check_positive("berries.regrow_hours", berries.regrow_hours)
    }
}
