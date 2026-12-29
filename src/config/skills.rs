//! `config/skills.toml`: умения и черты характера.

use anyhow::{Result, ensure};
use serde::Deserialize;

use super::{Section, check_positive};
use crate::world::Trait;

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SkillsConfig {
    pub novice_speed: u32,
    pub master_speed: u32,
    pub practice_seconds: f32,
    pub traits: TraitsConfig,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TraitsConfig {
    pub hard_worker: u32,
    pub lazy: u32,
    pub swift: u32,
    pub slow: u32,
    pub glutton: u32,
    pub light_eater: u32,
    pub sleepyhead: u32,
    pub tireless: u32,
    pub chilly: u32,
    pub hardy: u32,
    pub strong: u32,
}

impl TraitsConfig {
    pub fn percent(&self, name: Trait) -> u32 {
        match name {
            Trait::HardWorker => self.hard_worker,
            Trait::Lazy => self.lazy,
            Trait::Swift => self.swift,
            Trait::Slow => self.slow,
            Trait::Glutton => self.glutton,
            Trait::LightEater => self.light_eater,
            Trait::Sleepyhead => self.sleepyhead,
            Trait::Tireless => self.tireless,
            Trait::Chilly => self.chilly,
            Trait::Hardy => self.hardy,
            Trait::Strong => self.strong,
        }
    }
}

impl Section for SkillsConfig {
    const FILE: &'static str = "skills.toml";
    const DEFAULTS: &'static str = include_str!("../../config/skills.toml");

    fn check(&self) -> Result<()> {
        check_positive("practice_seconds", self.practice_seconds)?;
        ensure!(
            (10..=1000).contains(&self.novice_speed),
            "novice_speed: от 10 до 1000"
        );
        ensure!(
            (self.novice_speed..=1000).contains(&self.master_speed),
            "master_speed: от {} до 1000",
            self.novice_speed
        );
        for name in Trait::ALL {
            let percent = self.traits.percent(name);
            ensure!(
                (10..=1000).contains(&percent),
                "traits: {percent}, а нужно от 10 до 1000"
            );
        }
        Ok(())
    }
}
