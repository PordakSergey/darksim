//! `config/settlers.toml`: ходьба и прогулки.

use anyhow::{Result, ensure};
use serde::Deserialize;

use super::{Section, check_positive};
use crate::world::NAMES;

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SettlersConfig {
    pub count: usize,
    pub speed: f32,
    pub slowness: Slowness,
    pub wander: Wander,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Slowness {
    pub forest: f32,
    pub tree: f32,
    pub bush: f32,
    pub bed: f32,
    pub snow: f32,
    pub door: f32,
    pub ford: f32,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wander {
    pub radius: u32,
    pub rest_seconds: f32,
    pub rest_after_order_seconds: f32,
}

impl Section for SettlersConfig {
    const FILE: &'static str = "settlers.toml";
    const DEFAULTS: &'static str = include_str!("../../config/settlers.toml");

    fn check(&self) -> Result<()> {
        ensure!(
            (1..=NAMES.len()).contains(&self.count),
            "count = {}, а нужно от 1 до {}",
            self.count,
            NAMES.len()
        );
        check_positive("speed", self.speed)?;
        for (name, value) in [
            ("forest", self.slowness.forest),
            ("tree", self.slowness.tree),
            ("bush", self.slowness.bush),
            ("bed", self.slowness.bed),
            ("snow", self.slowness.snow),
            ("door", self.slowness.door),
            ("ford", self.slowness.ford),
        ] {
            // Поиск пути считает обычную клетку самой быстрой.
            ensure!(
                value.is_finite() && value >= 1.0,
                "slowness.{name} = {value}, а меньше 1 нельзя"
            );
        }
        ensure!(self.wander.radius <= 50, "wander.radius: не больше 50");
        check_positive("wander.rest_seconds", self.wander.rest_seconds)?;
        check_positive(
            "wander.rest_after_order_seconds",
            self.wander.rest_after_order_seconds,
        )
    }
}
