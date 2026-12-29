//! `config/sleep.toml`: усталость и сон.

use anyhow::{Result, ensure};
use serde::Deserialize;

use super::{Section, check_hour, check_percent, check_positive};

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SleepConfig {
    pub hours_awake: f32,
    pub bed_hours: f32,
    pub ground_hours: f32,
    pub night_start: f32,
    pub night_end: f32,
    pub sleepy_below: u32,
    pub exhausted_below: u32,
    pub exhausted_speed: u32,
}

impl Section for SleepConfig {
    const FILE: &'static str = "sleep.toml";
    const DEFAULTS: &'static str = include_str!("../../config/sleep.toml");

    fn check(&self) -> Result<()> {
        check_positive("hours_awake", self.hours_awake)?;
        check_positive("bed_hours", self.bed_hours)?;
        check_positive("ground_hours", self.ground_hours)?;
        check_hour("night_start", self.night_start)?;
        check_hour("night_end", self.night_end)?;
        check_percent("sleepy_below", self.sleepy_below)?;
        check_percent("exhausted_below", self.exhausted_below)?;
        // Выспавшийся поселенец не должен тут же засыпать снова.
        ensure!(self.exhausted_below < 100, "exhausted_below: меньше 100");
        check_percent("exhausted_speed", self.exhausted_speed)?;
        ensure!(self.exhausted_speed > 0, "exhausted_speed: больше нуля");
        Ok(())
    }
}
