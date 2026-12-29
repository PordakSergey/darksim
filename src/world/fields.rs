//! Грядки: зона, где сеют и собирают репу.

use std::collections::BTreeMap;

use glam::{Mat4, Vec3};

use serde::{Deserialize, Serialize};

use super::{
    area::{Area, TilePos},
    map::{TileKind, tile_center},
    scene::{Mark, MeshKind, Object, Scene},
};

/// До какой доли роста видны только ростки.
const SPROUTS_UNTIL: f32 = 0.3;

/// Что сейчас на грядке.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub enum Crop {
    /// Только размечено. Доля вскопанного, от 0 до 1.
    Untilled(f32),
    /// Вскопано, но не засеяно.
    Empty,
    /// Растёт: от 0 до 1.
    Growing(f32),
    Ripe,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Fields {
    #[serde(with = "crate::save::pairs")]
    plots: BTreeMap<TilePos, Crop>,
}

impl Fields {
    pub fn get(&self, tile: TilePos) -> Option<Crop> {
        self.plots.get(&tile).copied()
    }

    /// Клетки, где на грядке именно это.
    pub fn with(&self, crop: Crop) -> impl Iterator<Item = TilePos> {
        let plots = self.plots.iter().filter(move |(_, now)| **now == crop);
        plots.map(|(&tile, _)| tile)
    }

    /// Размеченные клетки, которые ещё не вскопали.
    pub fn untilled(&self) -> impl Iterator<Item = TilePos> {
        let is_untilled = |crop: &Crop| matches!(crop, Crop::Untilled(_));
        let plots = self.plots.iter().filter(move |(_, crop)| is_untilled(crop));
        plots.map(|(&tile, _)| tile)
    }

    /// Вскопанные клетки: травы на них нет.
    pub fn tilled(&self) -> impl Iterator<Item = TilePos> {
        let is_tilled = |crop: &Crop| !matches!(crop, Crop::Untilled(_));
        let plots = self.plots.iter().filter(move |(_, crop)| is_tilled(crop));
        plots.map(|(&tile, _)| tile)
    }

    /// Меняет то, что на грядке. Если её уже убрали, ничего не делает.
    pub fn set(&mut self, tile: TilePos, crop: Crop) {
        if let Some(plot) = self.plots.get_mut(&tile) {
            *plot = crop;
        }
    }

    /// На этом месте что-то построили.
    pub fn remove(&mut self, tile: TilePos) {
        self.plots.remove(&tile);
    }
}

impl Scene {
    pub fn fields(&self) -> &Fields {
        &self.fields
    }

    /// Клетки, которые станут грядками, а если вся область уже грядки, то
    /// которые перестанут ими быть.
    pub(super) fn field_changes(&self, area: Area) -> Vec<TilePos> {
        let is_field = |tile: &TilePos| self.fields.get(*tile).is_some();
        let new: Vec<TilePos> = area
            .tiles()
            .filter(|tile| !is_field(tile) && self.is_arable(*tile))
            .collect();
        if new.is_empty() {
            area.tiles().filter(is_field).collect()
        } else {
            new
        }
    }

    /// Можно ли здесь вскопать: нужна земля, а не песок и не камень.
    fn is_arable(&self, tile: TilePos) -> bool {
        let ground = self.map.get(tile.0, tile.1);
        let is_soil =
            ground.is_some_and(|ground| matches!(ground.kind, TileKind::Grass | TileKind::Forest));
        is_soil
            && self.is_buildable(tile)
            && self.bushes.get(tile).is_none()
            && self.structures().standing(tile).is_none()
            && !self.structures().has_floor(tile)
            && self.blueprints().standing(tile).is_none()
            && self.blueprints().floor(tile).is_none()
            && !self.stockpile().contains(tile)
    }

    pub(super) fn toggle_fields(&mut self, area: Area) -> usize {
        let changes = self.field_changes(area);
        for &tile in &changes {
            if self.fields.plots.remove(&tile).is_none() {
                self.fields.plots.insert(tile, Crop::Untilled(0.0));
                // Брошенное здесь мешало бы работать.
                self.push_items_out(tile);
            }
        }
        // Убрали вскопанную: на ней снова видно траву.
        self.has_cover_changes |= !changes.is_empty();
        changes.len()
    }

    /// Ещё немного вскапывает. Возвращает `true`, когда клетка готова.
    pub(super) fn till(&mut self, tile: TilePos, share: f32) -> bool {
        let Some(Crop::Untilled(done)) = self.fields.get(tile) else {
            return true;
        };
        let done = done + share;
        if done < 1.0 {
            self.fields.set(tile, Crop::Untilled(done));
            return false;
        }
        self.fields.set(tile, Crop::Empty);
        self.has_cover_changes = true;
        true
    }

    /// Разметка: где ещё предстоит копать.
    pub(super) fn field_marks(&self) -> impl Iterator<Item = (Object, Mark)> {
        let tiles = self.fields.untilled();
        tiles.map(|tile| (self.tile_highlight(tile), Mark::Field))
    }

    /// Репа растёт по температуре в самой клетке, поэтому в доме с очагом она
    /// вырастет и зимой.
    pub(super) fn grow_fields(&mut self, hours: f32) {
        let config = self.config.clone();
        let farming = &config.farming;
        let growing = self.fields.plots.iter();
        let growing = growing.filter(|(_, crop)| matches!(crop, Crop::Growing(_) | Crop::Ripe));
        let temperatures: Vec<(TilePos, f32, f32)> = growing
            .map(|(&tile, _)| {
                let temperature = self.temperature_at(tile);
                let is_open = self.structures().roof(tile).is_none();
                (tile, temperature, self.growth(temperature, is_open))
            })
            .collect();
        for (tile, temperature, growth) in temperatures {
            let Some(crop) = self.fields.plots.get_mut(&tile) else {
                continue;
            };
            if temperature < farming.frost_below {
                *crop = Crop::Empty;
            } else if let Crop::Growing(grown) = *crop
                && temperature > farming.grow_above
            {
                let grown = grown + growth * hours / farming.grow_hours;
                *crop = if grown < 1.0 {
                    Crop::Growing(grown)
                } else {
                    Crop::Ripe
                };
            }
        }
    }

    pub(super) fn field_objects(&self) -> impl Iterator<Item = Object> {
        self.fields.plots.iter().flat_map(|(&(x, z), &crop)| {
            let place = tile_center(x, z).with_y(self.tile_height((x, z)));
            let part = |mesh, tall| Object {
                mesh,
                transform: Mat4::from_translation(place)
                    * Mat4::from_scale(Vec3::new(1.0, tall, 1.0)),
                color: Vec3::ONE,
                selectable: false,
                lit: false,
            };
            if let Crop::Untilled(done) = crop {
                // Вскопанная полоса растёт от края клетки к другому.
                let shift = Vec3::X * (done - 1.0) / 2.0;
                let strip = Mat4::from_translation(place + shift)
                    * Mat4::from_scale(Vec3::new(done, 1.0, 1.0));
                let strip = Object {
                    transform: strip,
                    ..part(MeshKind::CropPlot, 1.0)
                };
                return if done > 0.0 { vec![strip] } else { Vec::new() };
            }
            let mut parts = vec![part(MeshKind::CropPlot, 1.0)];
            match crop {
                Crop::Untilled(_) => {}
                Crop::Empty => {}
                Crop::Growing(grown) if grown < SPROUTS_UNTIL => {
                    parts.push(part(MeshKind::CropSprouts, 1.0));
                }
                Crop::Growing(grown) => {
                    parts.push(part(MeshKind::CropLeaves, 0.45 + 0.55 * grown));
                }
                Crop::Ripe => {
                    parts.push(part(MeshKind::CropLeaves, 1.0));
                    parts.push(part(MeshKind::CropRoots, 1.0));
                }
            }
            parts
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{Plan, Structure, construction::winter_meadow, items::Item};

    #[test]
    fn fields_give_way_to_buildings_and_keep_off_the_stock() {
        let mut scene = winter_meadow();
        let area = Area::between((60, 60), (63, 61));
        scene.drop_items((60, 60), Item::Logs, 3);
        scene.execute(Plan::Stock(Area::between((63, 60), (63, 61))));
        assert_eq!(scene.execute(Plan::Farm(area)), 6);
        assert_eq!(scene.fields.untilled().count(), 6, "пока только разметка");
        assert_eq!(scene.fields.tilled().count(), 0);
        assert!(!scene.till((60, 61), 0.6));
        assert!(scene.till((60, 61), 0.6));
        assert_eq!(scene.fields.get((60, 61)), Some(Crop::Empty));
        assert!(scene.take_cover_changes(), "трава исчезла");
        assert!(scene.piles().get((60, 60)).is_none(), "брёвна отодвинули");
        assert_eq!(scene.piles().count(Item::Logs), 3);
        let only_field = Area::between((60, 60), (62, 61));
        assert_eq!(scene.execute(Plan::Stock(only_field)), 0, "занято");

        scene.build_now(Plan::floor(Area::between((60, 60), (60, 60))));
        assert_eq!(scene.fields.get((60, 60)), None);
        assert_eq!(scene.execute(Plan::Farm(area)), 5, "теперь убрали");
        assert!(scene.fields.plots.is_empty());
    }

    /// На улице репа замёрзнет, а в доме с очагом созреет и зимой.
    #[test]
    fn heated_house_is_a_greenhouse() {
        let mut scene = winter_meadow();
        let (indoors, outdoors) = ((62, 62), (50, 50));
        for tile in [indoors, outdoors] {
            scene.execute(Plan::Farm(Area::between(tile, tile)));
            scene.fields.set(tile, Crop::Growing(0.5));
        }
        scene.build_now(Plan::walls(Area::between((60, 60), (64, 64))));
        scene.build_now(Plan::roof(Area::between((60, 60), (64, 64))));
        scene.build_now(Plan::single(Structure::Hearth, (61, 61)));
        scene.hearths.refuel((61, 61), 8);
        scene.grow_fields(10.0);
        assert_eq!(scene.fields.get(outdoors), Some(Crop::Empty));
        let grown = match scene.fields.get(indoors) {
            Some(Crop::Growing(grown)) => grown,
            other => panic!("{other:?}"),
        };
        assert!(grown > 0.6, "{grown}");
        scene.grow_fields(40.0);
        assert_eq!(scene.fields.get(indoors), Some(Crop::Ripe));
    }
}
