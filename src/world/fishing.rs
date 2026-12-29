//! Где ловят рыбу: зона на воде и клетки, куда рыба ещё не вернулась.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::{
    area::{Area, SIDES, TilePos, offset},
    scene::{Mark, Object, Scene},
};

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Fishery {
    /// Где игрок велел рыбачить.
    zone: BTreeSet<TilePos>,
    /// Через сколько игровых часов рыба вернётся. Хранится отдельно от зоны:
    /// иначе её можно было бы вернуть, разметив зону заново.
    #[serde(with = "crate::save::pairs")]
    empty: BTreeMap<TilePos, f32>,
}

impl Fishery {
    pub fn contains(&self, tile: TilePos) -> bool {
        self.zone.contains(&tile)
    }

    /// Есть ли здесь сейчас рыба.
    pub fn has_fish(&self, tile: TilePos) -> bool {
        !self.empty.contains_key(&tile)
    }

    /// Через сколько игровых часов рыба вернётся. 0: она здесь.
    pub fn returns_in(&self, tile: TilePos) -> f32 {
        self.empty.get(&tile).copied().unwrap_or(0.0)
    }

    pub(super) fn add(&mut self, tile: TilePos) {
        self.zone.insert(tile);
    }

    pub(super) fn catch(&mut self, tile: TilePos, return_hours: f32) {
        self.empty.insert(tile, return_hours);
    }

    pub(super) fn wait(&mut self, hours: f32) {
        self.empty.retain(|_, left| {
            *left -= hours;
            *left > 0.0
        });
    }
}

impl Scene {
    pub fn fishery(&self) -> &Fishery {
        &self.fishery
    }

    /// Можно ли забросить сюда удочку: здесь глубоко, моста сверху нет, а рядом
    /// есть где стоять.
    pub(super) fn is_fishable(&self, tile: TilePos) -> bool {
        let ground = self.map.get(tile.0, tile.1);
        ground.is_some_and(|ground| ground.kind.is_water())
            && self.structures().bridge(tile).is_none()
            && SIDES.iter().any(|&side| {
                let near = offset(tile, side);
                self.walk_cost(near, near).is_some()
            })
    }

    /// Места, где можно порыбачить прямо сейчас. Мост могли разобрать или
    /// построить уже после того, как зону разметили.
    pub(super) fn fishing_spots(&self) -> impl Iterator<Item = TilePos> {
        let zone = self.fishery.zone.iter().copied();
        zone.filter(|&tile| self.fishery.has_fish(tile) && self.is_fishable(tile))
    }

    /// Клетки, которые станут зоной, а если вся область уже зона, то которые
    /// перестанут ею быть.
    pub(super) fn fishing_changes(&self, area: Area) -> Vec<TilePos> {
        let is_zone = |tile: &TilePos| self.fishery.contains(*tile);
        let new: Vec<TilePos> = area
            .tiles()
            .filter(|tile| self.is_fishable(*tile) && !is_zone(tile))
            .collect();
        if new.is_empty() {
            area.tiles().filter(is_zone).collect()
        } else {
            new
        }
    }

    pub(super) fn toggle_fishing(&mut self, area: Area) -> usize {
        let changes = self.fishing_changes(area);
        for &tile in &changes {
            if !self.fishery.zone.remove(&tile) {
                self.fishery.zone.insert(tile);
            }
        }
        changes.len()
    }

    pub(super) fn fishing_marks(&self) -> impl Iterator<Item = (Object, Mark)> {
        let tiles = self.fishery.zone.iter();
        tiles.map(|&tile| (self.tile_highlight(tile), Mark::Fish))
    }
}
