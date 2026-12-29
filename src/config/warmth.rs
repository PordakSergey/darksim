//! `config/warmth.toml`: холод, комнаты и очаги.

use anyhow::{Result, ensure};
use serde::Deserialize;

use super::{Section, check_percent, check_positive};
use crate::world::Material;

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WarmthConfig {
    pub comfortable: f32,
    pub freeze_hours: f32,
    pub warm_hours: f32,
    pub cold_below: u32,
    pub freezing_speed: u32,
    pub room: RoomConfig,
    pub hearth: HearthConfig,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoomConfig {
    pub shelter: f32,
    pub shade: f32,
    pub limit: f32,
    pub wood: f32,
    pub stone: f32,
    pub rock: f32,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HearthConfig {
    pub wood: f32,
    pub stone: f32,
    pub open_fire: f32,
    pub capacity: u32,
    pub refill_below: u32,
    pub burn_hours: f32,
}

impl HearthConfig {
    /// Сколько тепла даёт очаг из этого материала.
    pub fn heat(&self, material: Material) -> f32 {
        match material {
            Material::Wood => self.wood,
            Material::Stone => self.stone,
        }
    }
}

impl Section for WarmthConfig {
    const FILE: &'static str = "warmth.toml";
    const DEFAULTS: &'static str = include_str!("../../config/warmth.toml");

    fn check(&self) -> Result<()> {
        ensure!(
            self.comfortable.abs() <= 100.0,
            "comfortable: от -100 до 100"
        );
        check_positive("freeze_hours", self.freeze_hours)?;
        check_positive("warm_hours", self.warm_hours)?;
        // Согревшись до 95 %, поселенец уходит от огня: он не должен тут же
        // захотеть обратно.
        ensure!(self.cold_below <= 90, "cold_below: не больше 90");
        check_percent("freezing_speed", self.freezing_speed)?;
        ensure!(self.freezing_speed > 0, "freezing_speed: больше нуля");
        for (name, value) in [
            ("room.limit", self.room.limit),
            ("room.wood", self.room.wood),
            ("room.stone", self.room.stone),
            ("room.rock", self.room.rock),
            ("hearth.wood", self.hearth.wood),
            ("hearth.stone", self.hearth.stone),
            ("hearth.open_fire", self.hearth.open_fire),
            ("hearth.burn_hours", self.hearth.burn_hours),
        ] {
            check_positive(name, value)?;
        }
        ensure!(self.room.shelter >= 0.0, "room.shelter: не меньше нуля");
        let hearth = &self.hearth;
        ensure!(
            (1..=1000).contains(&hearth.capacity),
            "hearth.capacity: от 1 до 1000"
        );
        ensure!(
            (1..=hearth.capacity).contains(&hearth.refill_below),
            "hearth.refill_below: от 1 до {}",
            hearth.capacity
        );
        Ok(())
    }
}
