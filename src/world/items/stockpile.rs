//! Склад: зона, куда поселенцы сносят всё, что лежит вокруг.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::Item;
use crate::world::{
    area::{Area, TilePos},
    scene::{Mark, Object, Scene},
};

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Stockpile {
    tiles: BTreeSet<TilePos>,
}

impl Stockpile {
    pub fn contains(&self, tile: TilePos) -> bool {
        self.tiles.contains(&tile)
    }

    pub fn tiles(&self) -> impl Iterator<Item = TilePos> {
        self.tiles.iter().copied()
    }

    /// На этом месте что-то построили.
    pub fn remove(&mut self, tile: TilePos) {
        self.tiles.remove(&tile);
    }
}

impl Scene {
    pub fn stockpile(&self) -> &Stockpile {
        &self.stockpile
    }

    /// Клетки, которые станут складом, а если вся область уже склад, то
    /// которые перестанут им быть.
    pub(in crate::world) fn stock_changes(&self, area: Area) -> Vec<TilePos> {
        let fits = |&tile: &TilePos| {
            let planned = self.blueprints().standing(tile);
            self.is_buildable(tile) && self.can_hold_items(tile) && planned.is_none()
        };
        let is_stock = |tile: &TilePos| self.stockpile.contains(*tile);
        let new: Vec<TilePos> = area
            .tiles()
            .filter(|tile| fits(tile) && !is_stock(tile))
            .collect();
        if new.is_empty() {
            area.tiles().filter(is_stock).collect()
        } else {
            new
        }
    }

    pub(in crate::world) fn toggle_stock(&mut self, area: Area) -> usize {
        let changes = self.stock_changes(area);
        for &tile in &changes {
            if !self.stockpile.tiles.remove(&tile) {
                self.stockpile.tiles.insert(tile);
            }
        }
        changes.len()
    }

    /// Сколько предметов ещё поместится в эту клетку склада.
    pub(in crate::world) fn stock_space(&self, tile: TilePos, item: Item) -> u32 {
        if !self.stockpile.contains(tile) || !self.can_hold_items(tile) {
            return 0;
        }
        self.piles.space(tile, item, self.config.work.stack_limit)
    }

    /// Кладёт на склад. Возвращает, сколько поместилось.
    pub(in crate::world) fn put_in_stock(&mut self, tile: TilePos, item: Item, count: u32) -> u32 {
        let count = count.min(self.stock_space(tile, item));
        if count > 0 {
            self.piles.put(tile, item, count);
        }
        count
    }

    pub(in crate::world) fn stock_objects(&self) -> impl Iterator<Item = (Object, Mark)> {
        let tiles = self.stockpile.tiles();
        tiles.map(|tile| (self.tile_highlight(tile), Mark::Stock))
    }
}
