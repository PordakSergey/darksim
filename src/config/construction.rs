//! `config/construction.toml`: цены и время построек.

use anyhow::{Result, ensure};
use serde::Deserialize;

use super::{Section, check_percent, check_positive};
use crate::world::{Design, Material, Pile, Structure};

/// `deny_unknown_fields`: опечатка в имени это ошибка, а не молчание.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConstructionConfig {
    pub refund_percent: u32,
    pub wall: StructureConfig,
    pub door: StructureConfig,
    pub window: StructureConfig,
    pub floor: StructureConfig,
    pub bridge: StructureConfig,
    pub torch: StructureConfig,
    pub wall_torch: StructureConfig,
    pub bed: StructureConfig,
    pub hearth: StructureConfig,
    pub roof: StructureConfig,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StructureConfig {
    pub wood: Price,
    pub stone: Price,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Price {
    /// Сколько материала нужно.
    pub amount: u32,
    pub seconds: f32,
}

impl ConstructionConfig {
    pub fn price(&self, design: Design) -> &Price {
        let structure = match design.structure {
            Structure::Wall => &self.wall,
            Structure::Door => &self.door,
            Structure::Window => &self.window,
            Structure::Floor => &self.floor,
            Structure::Bridge => &self.bridge,
            Structure::Torch => &self.torch,
            Structure::WallTorch => &self.wall_torch,
            Structure::Bed => &self.bed,
            Structure::Hearth => &self.hearth,
            Structure::Roof => &self.roof,
        };
        match design.material {
            Material::Wood => &structure.wood,
            Material::Stone => &structure.stone,
        }
    }

    /// Из чего и сколько стоит построить.
    pub fn cost(&self, design: Design) -> Pile {
        Pile {
            item: design.material.item(),
            count: self.price(design).amount,
        }
    }

    /// Что останется после сноса.
    pub fn refund(&self, design: Design) -> Pile {
        let Pile { item, count } = self.cost(design);
        let count = count * self.refund_percent / 100;
        Pile { item, count }
    }
}

impl Section for ConstructionConfig {
    const FILE: &'static str = "construction.toml";
    const DEFAULTS: &'static str = include_str!("../../config/construction.toml");

    fn check(&self) -> Result<()> {
        check_percent("refund_percent", self.refund_percent)?;
        for (name, structure) in [
            ("wall", &self.wall),
            ("door", &self.door),
            ("window", &self.window),
            ("floor", &self.floor),
            ("bridge", &self.bridge),
            ("torch", &self.torch),
            ("wall_torch", &self.wall_torch),
            ("bed", &self.bed),
            ("hearth", &self.hearth),
            ("roof", &self.roof),
        ] {
            for (material, price) in [("wood", &structure.wood), ("stone", &structure.stone)] {
                let name = format!("{name}.{material}");
                check_positive(&format!("{name}.seconds"), price.seconds)?;
                ensure!(price.amount <= 1000, "{name}.amount: слишком дорого");
            }
        }
        Ok(())
    }
}
