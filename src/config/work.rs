//! `config/work.toml`: рубка, копание и переноска.

use anyhow::{Result, ensure};
use serde::Deserialize;

use super::{Section, check_positive};
use crate::world::MeshKind;

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkConfig {
    pub carry_limit: u32,
    pub stack_limit: u32,
    pub spruce: TreeConfig,
    pub dead_tree: TreeConfig,
    pub cursed_tree: TreeConfig,
    pub rock: RockConfig,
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

impl WorkConfig {
    pub fn tree(&self, kind: MeshKind) -> &TreeConfig {
        match kind {
            MeshKind::DeadTree => &self.dead_tree,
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
            ("dead_tree", &self.dead_tree),
            ("cursed_tree", &self.cursed_tree),
        ] {
            check_positive(&format!("{name}.seconds"), tree.seconds)?;
            ensure!(tree.logs <= 1000, "{name}.logs: слишком много");
        }
        check_positive("rock.seconds", self.rock.seconds)?;
        ensure!(self.rock.stones <= 1000, "rock.stones: слишком много");
        Ok(())
    }
}
