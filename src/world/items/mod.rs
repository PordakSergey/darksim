//! Предметы, которые лежат на земле кучами: брёвна, камень, руда и еда.

mod stockpile;

use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    f32::consts::TAU,
};

use glam::{Mat4, Vec3};

use serde::{Deserialize, Serialize};

use super::{
    area::{SIDES, TilePos, offset},
    map::{Ore, tile_center},
    random::random,
    scene::{MeshKind, Object, Scene},
};

use crate::config::Config;

pub use stockpile::Stockpile;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Item {
    Logs,
    /// Порции ягод.
    Berries,
    Turnips,
    Fish,
    /// Колотый камень из скалы.
    Stone,
    Ore(Ore),
}

impl Item {
    pub const ALL: [Self; 10] = [
        Self::Logs,
        Self::Stone,
        Self::Berries,
        Self::Turnips,
        Self::Fish,
        Self::Ore(Ore::Coal),
        Self::Ore(Ore::Iron),
        Self::Ore(Ore::Copper),
        Self::Ore(Ore::Silver),
        Self::Ore(Ore::Gold),
    ];

    /// Сколько сытости даёт одна штука, в процентах. `None`, если это не еда.
    pub fn food_percent(self, config: &Config) -> Option<u32> {
        match self {
            Self::Berries => Some(config.hunger.berries.food_percent),
            Self::Turnips => Some(config.farming.food_percent),
            Self::Fish => Some(config.fishing.food_percent),
            Self::Logs | Self::Stone | Self::Ore(_) => None,
        }
    }

    pub fn mesh(self) -> MeshKind {
        match self {
            Self::Logs => MeshKind::LogPile,
            Self::Berries => MeshKind::BerryBasket,
            Self::Turnips => MeshKind::TurnipCrate,
            Self::Fish => MeshKind::FishTray,
            Self::Stone => MeshKind::StonePile,
            Self::Ore(Ore::Coal) => MeshKind::CoalPile,
            Self::Ore(Ore::Iron) => MeshKind::IronPile,
            Self::Ore(Ore::Copper) => MeshKind::CopperPile,
            Self::Ore(Ore::Silver) => MeshKind::SilverPile,
            Self::Ore(Ore::Gold) => MeshKind::GoldPile,
        }
    }
}

/// Сколько-то одинаковых предметов: куча на земле или охапка в руках.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Pile {
    pub item: Item,
    pub count: u32,
}

/// Кучи на карте. В одной клетке лежит только что-то одно.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Piles {
    #[serde(with = "crate::save::pairs")]
    piles: BTreeMap<TilePos, Pile>,
}

impl Piles {
    pub fn get(&self, tile: TilePos) -> Option<Pile> {
        self.piles.get(&tile).copied()
    }

    pub fn iter(&self) -> impl Iterator<Item = (TilePos, Pile)> {
        self.piles.iter().map(|(&tile, &pile)| (tile, pile))
    }

    /// Клетки, где лежит этот предмет.
    pub fn of(&self, item: Item) -> impl Iterator<Item = TilePos> {
        let piles = self.iter().filter(move |(_, pile)| pile.item == item);
        piles.map(|(tile, _)| tile)
    }

    /// Сколько всего таких предметов лежит на карте.
    pub fn count(&self, item: Item) -> u32 {
        let piles = self.piles.values().filter(|pile| pile.item == item);
        piles.map(|pile| pile.count).sum()
    }

    /// Сколько ещё поместится в клетку. 0, если там лежит другое.
    fn space(&self, tile: TilePos, item: Item, limit: u32) -> u32 {
        match self.get(tile) {
            None => limit,
            Some(pile) if pile.item == item => limit.saturating_sub(pile.count),
            Some(_) => 0,
        }
    }

    fn put(&mut self, tile: TilePos, item: Item, count: u32) {
        let empty = Pile { item, count: 0 };
        self.piles.entry(tile).or_insert(empty).count += count;
    }

    /// Забирает не больше `wanted` предметов этого вида. Возвращает, сколько взял.
    pub fn take(&mut self, tile: TilePos, item: Item, wanted: u32) -> u32 {
        let Some(pile) = self.piles.get_mut(&tile).filter(|pile| pile.item == item) else {
            return 0;
        };
        let taken = wanted.min(pile.count);
        pile.count -= taken;
        if pile.count == 0 {
            self.piles.remove(&tile);
        }
        taken
    }
}

impl Scene {
    pub fn piles(&self) -> &Piles {
        &self.piles
    }

    /// Кладёт предметы в клетку или в ближайшую, где есть место.
    pub fn drop_items(&mut self, tile: TilePos, item: Item, count: u32) {
        if count == 0 {
            return;
        }
        if let Some(place) = self.place_for(tile, item, count) {
            self.piles.put(place, item, count);
        } else {
            log::warn!("Некуда положить {item:?} у {tile:?}");
        }
    }

    /// Освобождает клетку, в которой что-то построили.
    pub(super) fn push_items_out(&mut self, tile: TilePos) {
        if let Some(pile) = self.piles.piles.remove(&tile) {
            self.drop_items(tile, pile.item, pile.count);
        }
    }

    /// Ищет во все стороны, начиная с самой клетки.
    fn place_for(&self, start: TilePos, item: Item, count: u32) -> Option<TilePos> {
        let limit = self.config.work.stack_limit;
        let mut seen = BTreeSet::from([start]);
        let mut queue = VecDeque::from([start]);
        while let Some(tile) = queue.pop_front() {
            // В пустую клетку кладём сколько угодно: иначе охапка больше предела
            // не поместилась бы нигде и пропала.
            let has_room =
                self.piles.get(tile).is_none() || self.piles.space(tile, item, limit) >= count;
            if has_room && self.can_hold_items(tile) {
                return Some(tile);
            }
            for side in SIDES {
                let next = offset(tile, side);
                if self.map.get(next.0, next.1).is_some() && seen.insert(next) {
                    queue.push_back(next);
                }
            }
        }
        None
    }

    /// Можно ли что-то положить в клетку: она свободна, и до неё можно дойти.
    fn can_hold_items(&self, tile: TilePos) -> bool {
        self.structures().standing(tile).is_none()
            && !self.work.has_tree(tile)
            && self.bushes.get(tile).is_none()
            && self.fields.get(tile).is_none()
            && !self.is_over_water(tile)
            && self.walk_cost(tile, tile).is_some()
    }

    pub(super) fn pile_objects(&self) -> impl Iterator<Item = (TilePos, Object)> {
        self.piles.iter().map(|((x, z), pile)| {
            // Каждая куча повёрнута по-своему.
            let turn = random(55, x.unsigned_abs() as usize, z.unsigned_abs() as usize, 0);
            let place = tile_center(x, z).with_y(self.floor_height((x, z)));
            let object = Object {
                mesh: pile.item.mesh(),
                transform: Mat4::from_translation(place) * Mat4::from_rotation_y(turn * TAU),
                color: Vec3::ONE,
                selectable: false,
                lit: false,
            };
            ((x, z), object)
        })
    }
}
