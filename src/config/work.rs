//! `config/work.toml`: рубка, копание и переноска.

use anyhow::{Result, ensure};
use serde::Deserialize;

use super::{Section, check_positive};
use crate::world::{MeshKind, Ore};

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkConfig {
    pub carry_limit: u32,
    pub stack_limit: u32,
    pub spruce: TreeConfig,
    pub spruce_young: TreeConfig,
    pub pine: TreeConfig,
    pub oak: TreeConfig,
    pub birch: TreeConfig,
    pub dead_tree: TreeConfig,
    pub broken_tree: TreeConfig,
    pub cursed_tree: TreeConfig,
    pub rock: RockConfig,
    pub coal: OreConfig,
    pub iron: OreConfig,
    pub copper: OreConfig,
    pub silver: OreConfig,
    pub gold: OreConfig,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TreeConfig {
    pub seconds: f32,
    pub logs: u32,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RockConfig {
    pub seconds: f32,
    pub stones: u32,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OreConfig {
    pub seconds: f32,
    pub pieces: u32,
}

impl WorkConfig {
    pub fn ore(&self, ore: Ore) -> &OreConfig {
        match ore {
            Ore::Coal => &self.coal,
            Ore::Iron => &self.iron,
            Ore::Copper => &self.copper,
            Ore::Silver => &self.silver,
            Ore::Gold => &self.gold,
        }
    }

    /// Сколько секунд копать клетку скалы, пустую или с рудой.
    pub fn mine_seconds(&self, ore: Option<Ore>) -> f32 {
        ore.map_or(self.rock.seconds, |ore| self.ore(ore).seconds)
    }

    pub fn tree(&self, kind: MeshKind) -> &TreeConfig {
        match kind {
            MeshKind::SpruceYoung => &self.spruce_young,
            MeshKind::Pine => &self.pine,
            MeshKind::Oak => &self.oak,
            MeshKind::Birch => &self.birch,
            MeshKind::DeadTree | MeshKind::DeadTreeTall => &self.dead_tree,
            MeshKind::BrokenTree => &self.broken_tree,
            MeshKind::CursedTree => &self.cursed_tree,
            _ => &self.spruce,
        }
    }
}

impl Section for WorkConfig {
    const FILE: &'static str = "work.toml";
    const DEFAULTS: &'static str = include_str!("../../config/work.toml");

    fn check(&self) -> Result<()> {
        ensure!(self.carry_limit > 0, "carry_limit должен быть больше нуля");
        ensure!(self.stack_limit > 0, "stack_limit должен быть больше нуля");
        for (name, tree) in [
            ("spruce", &self.spruce),
            ("spruce_young", &self.spruce_young),
            ("pine", &self.pine),
            ("oak", &self.oak),
            ("birch", &self.birch),
            ("dead_tree", &self.dead_tree),
            ("broken_tree", &self.broken_tree),
            ("cursed_tree", &self.cursed_tree),
        ] {
            check_positive(&format!("{name}.seconds"), tree.seconds)?;
            ensure!(tree.logs <= 1000, "{name}.logs: слишком много");
        }
        check_positive("rock.seconds", self.rock.seconds)?;
        ensure!(self.rock.stones <= 1000, "rock.stones: слишком много");
        for ore in Ore::ALL {
            let config = self.ore(ore);
            let name = format!("{ore:?}").to_lowercase();
            check_positive(&format!("{name}.seconds"), config.seconds)?;
            ensure!(config.pieces <= 1000, "{name}.pieces: слишком много");
        }
        Ok(())
    }
}
