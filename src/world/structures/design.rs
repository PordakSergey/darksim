//! Что строим и из чего. Это две независимые вещи: любую постройку можно
//! сделать из любого материала.

use serde::{Deserialize, Serialize};

use crate::world::{
    area::{Area, TilePos},
    items::Item,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Structure {
    Wall,
    /// Стена с окном: держит комнату, но пропускает часть света.
    Window,
    Door,
    Torch,
    /// Висит на стене соседней клетки, а под ним можно ходить и ставить мебель.
    WallTorch,
    Bed,
    /// Греет, пока в нём горят дрова. Деревянный: костёр в кольце камней.
    Hearth,
    Floor,
    /// Настил на сваях над водой: по нему ходят, как по земле.
    Bridge,
    /// Держится на стенах и скалах, закрывает комнату от снега и холода.
    Roof,
}

impl Structure {
    /// Стоит ли это поперёк дороги: отделяет ли комнату от улицы.
    pub fn is_barrier(self) -> bool {
        matches!(self, Self::Wall | Self::Window | Self::Door)
    }

    pub fn is_torch(self) -> bool {
        matches!(self, Self::Torch | Self::WallTorch)
    }

    /// Лежит ли под ногами. Пол и мост в одной клетке не встречаются: пол
    /// бывает только на земле, мост только над водой.
    pub fn is_underfoot(self) -> bool {
        matches!(self, Self::Floor | Self::Bridge)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Serialize, Deserialize)]
pub enum Material {
    #[default]
    Wood,
    Stone,
}

impl Material {
    pub const ALL: [Self; 2] = [Self::Wood, Self::Stone];

    /// Из каких предметов строят.
    pub fn item(self) -> Item {
        match self {
            Self::Wood => Item::Logs,
            Self::Stone => Item::Stone,
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Wood => Self::Stone,
            Self::Stone => Self::Wood,
        }
    }
}

/// Постройка вместе с материалом: «стена из камня».
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Design {
    pub structure: Structure,
    pub material: Material,
}

impl Design {
    /// Какие клетки займёт, если протянуть по области. Стены идут по краю, пол
    /// заполняет всё, остальное ставят по одному.
    pub fn tiles(self, area: Area) -> Vec<TilePos> {
        match self.structure {
            Structure::Wall => area.outline().collect(),
            _ => area.tiles().collect(),
        }
    }
}

/// В тестах материал обычно не важен: пусть будет дерево.
#[cfg(test)]
impl From<Structure> for Design {
    fn from(structure: Structure) -> Self {
        Self {
            structure,
            material: Material::Wood,
        }
    }
}
