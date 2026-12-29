//! Ягодные кусты на лугах. Съеденные ягоды со временем отрастают.

use std::{collections::BTreeMap, f32::consts::TAU};

use glam::{Mat4, Quat, Vec3};

use serde::{Deserialize, Serialize};

use super::{
    area::{Area, TilePos},
    map::{Map, TileKind, tile_center},
    random::random,
    scene::{Mark, MeshKind, Object, Scene},
};

#[derive(Serialize, Deserialize)]
pub struct Bush {
    transform: Mat4,
    /// Оттенок листвы: у каждого куста немного свой.
    shade: f32,
    /// Через сколько игровых часов созреют ягоды. 0: уже спелые.
    ripens_in: f32,
    /// Игрок велел собирать отсюда ягоды каждый раз, когда созреют.
    is_marked: bool,
}

impl Bush {
    /// Через сколько игровых часов созреют ягоды. 0: уже спелые.
    pub fn ripens_in(&self) -> f32 {
        self.ripens_in
    }

    /// Велено ли собирать отсюда ягоды.
    pub fn is_marked(&self) -> bool {
        self.is_marked
    }

    fn part(&self, mesh: MeshKind, color: Vec3) -> Object {
        Object {
            mesh,
            transform: self.transform,
            color,
            selectable: false,
            lit: false,
        }
    }

    pub fn is_ripe(&self) -> bool {
        self.ripens_in <= 0.0
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Bushes {
    #[serde(with = "crate::save::pairs")]
    bushes: BTreeMap<TilePos, Bush>,
}

impl Bushes {
    /// Сажает кусты на травяных клетках. `percent`: на скольких из ста.
    pub fn plant(map: &Map, seed: i32, percent: f32) -> Self {
        // Числа 20 и дальше: чтобы не повторять «случайность» деревьев и травы.
        let value = |x: usize, z: usize, salt: u32| random(seed, x, z, 20 + salt);
        let grows = |x, z| value(x, z, 0) * 100.0 < percent;
        let bushes = map
            .tiles()
            .filter(|&(x, z, tile)| tile.kind == TileKind::Grass && grows(x, z))
            .map(|(x, z, tile)| {
                let size = 0.85 + 0.35 * value(x, z, 1);
                let place = (x as i32, z as i32);
                let bush = Bush {
                    transform: Mat4::from_scale_rotation_translation(
                        Vec3::splat(size),
                        Quat::from_rotation_y(value(x, z, 2) * TAU),
                        tile_center(place.0, place.1).with_y(tile.height),
                    ),
                    shade: 0.8 + 0.4 * value(x, z, 3),
                    ripens_in: 0.0,
                    is_marked: false,
                };
                (place, bush)
            })
            .collect();
        Self { bushes }
    }

    pub(super) fn shift(&mut self, shift: Mat4) {
        for bush in self.bushes.values_mut() {
            bush.transform = shift * bush.transform;
        }
    }

    pub fn get(&self, tile: TilePos) -> Option<&Bush> {
        self.bushes.get(&tile)
    }

    /// Клетки со спелыми ягодами.
    pub fn ripe(&self) -> impl Iterator<Item = TilePos> {
        let ripe = self.bushes.iter().filter(|(_, bush)| bush.is_ripe());
        ripe.map(|(&tile, _)| tile)
    }

    /// Помеченные кусты со спелыми ягодами.
    pub fn to_gather(&self) -> impl Iterator<Item = TilePos> {
        let is_wanted = |bush: &Bush| bush.is_marked && bush.is_ripe();
        let bushes = self.bushes.iter().filter(move |(_, bush)| is_wanted(bush));
        bushes.map(|(&tile, _)| tile)
    }

    /// Кусты в области, пометка которых изменится: непомеченные, а если
    /// помечены все, то все. Так же, как у деревьев (`Work::affected_by`).
    pub fn affected_by(&self, area: Area) -> Vec<TilePos> {
        let bushes = |is_marked: bool| {
            let inside = area.tiles().filter(move |&tile| {
                let bush = self.get(tile);
                bush.is_some_and(|bush| bush.is_marked == is_marked)
            });
            inside.collect::<Vec<TilePos>>()
        };
        let new = bushes(false);
        if new.is_empty() { bushes(true) } else { new }
    }

    pub fn toggle_marks(&mut self, area: Area) -> usize {
        let affected = self.affected_by(area);
        for tile in &affected {
            if let Some(bush) = self.bushes.get_mut(tile) {
                bush.is_marked = !bush.is_marked;
            }
        }
        affected.len()
    }

    /// Ягоды съели или собрали.
    pub fn pick(&mut self, tile: TilePos, regrow_hours: f32) {
        if let Some(bush) = self.bushes.get_mut(&tile) {
            bush.ripens_in = regrow_hours;
        }
    }

    /// Мороз погубил все ягоды: им придётся расти заново.
    pub fn freeze(&mut self, regrow_hours: f32) {
        for bush in self.bushes.values_mut() {
            bush.ripens_in = regrow_hours;
        }
    }

    /// Куст выкорчевали: на его месте что-то построили.
    pub fn remove(&mut self, tile: TilePos) {
        self.bushes.remove(&tile);
    }

    pub fn grow(&mut self, hours: f32) {
        for bush in self.bushes.values_mut() {
            bush.ripens_in = (bush.ripens_in - hours).max(0.0);
        }
    }

    /// Только листва: по ней кусты выбирают мышью.
    pub fn leaves(&self) -> impl Iterator<Item = (TilePos, Object)> {
        let bushes = self.bushes.iter();
        bushes.map(|(&tile, bush)| (tile, bush.part(MeshKind::BerryBush, Vec3::ONE)))
    }

    /// Кусты и чем их выделить. `planned`: область, которую сейчас протягивают.
    pub fn objects(&self, planned: Option<Area>) -> impl Iterator<Item = (Object, Mark)> {
        let planned = planned.map(|area| self.affected_by(area));
        self.bushes.iter().flat_map(move |(tile, bush)| {
            let mark = match &planned {
                Some(tiles) if bush.is_marked != tiles.contains(tile) => Mark::Work,
                // Собранный куст не выделяем: сейчас там нечего делать.
                None if bush.is_marked && bush.is_ripe() => Mark::Work,
                _ => Mark::None,
            };
            let berries = bush
                .is_ripe()
                .then(|| bush.part(MeshKind::Berries, Vec3::ONE));
            let leaves = bush.part(MeshKind::BerryBush, Vec3::splat(bush.shade));
            let parts = std::iter::once(leaves).chain(berries);
            parts.map(move |part| (part, mark))
        })
    }
}

impl Scene {
    pub fn bushes(&self) -> &Bushes {
        &self.bushes
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::map::generate;

    #[test]
    fn bushes_grow_on_meadows_as_often_as_asked() {
        let map = generate(1, Default::default());
        let meadow = map
            .tiles()
            .filter(|(.., tile)| tile.kind == TileKind::Grass);
        let meadow = meadow.count() as f32;
        let bushes = Bushes::plant(&map, 1, 10.0);
        let share = bushes.bushes.len() as f32 / meadow;
        assert!((share - 0.1).abs() < 0.03, "{share}");
        for &(x, z) in bushes.bushes.keys() {
            assert_eq!(map.get(x, z).unwrap().kind, TileKind::Grass);
        }
        assert_eq!(Bushes::plant(&map, 1, 0.0).bushes.len(), 0);
    }

    #[test]
    fn berries_grow_back() {
        let mut bushes = Bushes::plant(&generate(1, Default::default()), 1, 5.0);
        let tile = bushes.ripe().next().unwrap();
        let (all, drawn) = (bushes.ripe().count(), bushes.objects(None).count());
        bushes.pick(tile, 10.0);
        assert_eq!(bushes.ripe().count(), all - 1);
        assert_eq!(bushes.objects(None).count(), drawn - 1, "ягод не видно");
        bushes.grow(9.0);
        assert!(!bushes.get(tile).unwrap().is_ripe());
        bushes.grow(1.5);
        assert!(bushes.get(tile).unwrap().is_ripe());
    }
}
