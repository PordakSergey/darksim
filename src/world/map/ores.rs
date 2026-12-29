//! Руда в скалах: какая бывает и где лежит.
//!
//! Лежит жилами по несколько клеток. Уголь и железо встречаются часто и у
//! самого края, а серебро и золото редки и прячутся там, где скалы выше: до них
//! нужно докопаться.

use std::collections::BTreeMap;

use glam::Vec3;
use serde::{Deserialize, Serialize};

use super::{Map, TileKind};
use crate::world::{
    area::{SIDES, TilePos, offset},
    random::random,
};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize)]
pub enum Ore {
    Coal,
    Iron,
    Copper,
    Silver,
    Gold,
}

/// Как часто встречается руда.
struct Vein {
    /// На сколько клеток скал приходится одна жила.
    rocks: usize,
    /// Сколько в ней клеток, от и до.
    size: (usize, usize),
    /// Из скольких случайных мест выбираем то, где скала выше.
    choice: u32,
}

impl Ore {
    pub const ALL: [Self; 5] = [
        Self::Coal,
        Self::Iron,
        Self::Copper,
        Self::Silver,
        Self::Gold,
    ];

    fn vein(self) -> Vein {
        let (rocks, size, choice) = match self {
            Self::Coal => (150, (5, 10), 1),
            Self::Iron => (150, (5, 9), 1),
            Self::Copper => (210, (4, 7), 2),
            Self::Silver => (400, (3, 5), 5),
            Self::Gold => (620, (2, 4), 10),
        };
        Vein {
            rocks,
            size,
            choice,
        }
    }

    /// Цвет RGB в линейном пространстве. Медь зелёная: так она выглядит на
    /// воздухе, а рыжей её было бы не отличить от железа.
    pub fn color(self) -> Vec3 {
        match self {
            Self::Coal => Vec3::new(0.010, 0.010, 0.013),
            Self::Iron => Vec3::new(0.135, 0.056, 0.038),
            Self::Copper => Vec3::new(0.052, 0.130, 0.100),
            Self::Silver => Vec3::new(0.310, 0.325, 0.350),
            Self::Gold => Vec3::new(0.370, 0.235, 0.062),
        }
    }
}

impl Map {
    /// Руда в этой клетке скалы.
    pub fn ore(&self, tile: TilePos) -> Option<Ore> {
        self.ores.get(&tile).copied()
    }

    /// Раскладывает руду по скалам заново. Одни и те же скалы и `seed` всегда
    /// дают одни и те же жилы.
    pub fn place_ores(&mut self, seed: i32) {
        let is_rock = |(.., tile): &(usize, usize, super::Tile)| tile.kind == TileKind::Rock;
        let rocks: Vec<TilePos> = self
            .tiles()
            .filter(is_rock)
            .map(|(x, z, _)| (x as i32, z as i32))
            .collect();
        let mut ores = BTreeMap::new();
        if rocks.is_empty() {
            self.ores = ores;
            return;
        }
        // Редкое кладём первым, иначе лучшие места были бы уже заняты.
        for ore in Ore::ALL.into_iter().rev() {
            let vein = ore.vein();
            // Хотя бы одна жила каждой руды есть на любой карте.
            let count = (rocks.len() / vein.rocks).max(1);
            for number in 0..count {
                let chance = |step, salt| random(seed ^ 0x04E5, number, step, salt);
                let salt = ore as u32 * 1000;
                let pick = |try_: u32| {
                    let index = chance(0, salt + try_) * rocks.len() as f32;
                    rocks[(index as usize).min(rocks.len() - 1)]
                };
                let height = |tile: &TilePos| self.get(tile.0, tile.1).map_or(0.0, |t| t.height);
                let free = (0..vein.choice + 20)
                    .map(pick)
                    .filter(|tile| !ores.contains_key(tile))
                    .take(vein.choice as usize);
                let Some(start) = free.max_by(|a, b| height(a).total_cmp(&height(b))) else {
                    continue;
                };
                let (least, most) = vein.size;
                let size = least + (chance(1, salt) * (most - least + 1) as f32) as usize;
                self.grow_vein(&mut ores, ore, start, size.min(most), |step| {
                    [chance(step, salt + 1), chance(step, salt + 2)]
                });
            }
        }
        self.ores = ores;
    }

    /// Каждый раз добавляет клетку скалы рядом с уже занятыми.
    fn grow_vein(
        &self,
        ores: &mut BTreeMap<TilePos, Ore>,
        ore: Ore,
        start: TilePos,
        size: usize,
        chances: impl Fn(usize) -> [f32; 2],
    ) {
        let mut tiles = vec![start];
        ores.insert(start, ore);
        // Попыток с запасом: часть попадёт в занятое или мимо скалы.
        for step in 0..size * 8 {
            if tiles.len() >= size {
                break;
            }
            let [from, side] = chances(step + 2);
            let from = tiles[((from * tiles.len() as f32) as usize).min(tiles.len() - 1)];
            let next = offset(from, SIDES[((side * 4.0) as usize).min(3)]);
            let is_rock = self
                .get(next.0, next.1)
                .is_some_and(|tile| tile.kind == TileKind::Rock);
            if is_rock && !ores.contains_key(&next) {
                ores.insert(next, ore);
                tiles.push(next);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::map::{MapSize, generate};

    #[test]
    fn every_map_has_every_ore_and_only_in_rocks() {
        for size in MapSize::ALL {
            for seed in 1..=30 {
                let map = generate(seed, size);
                let count = |ore| map.ores.values().filter(|&&found| found == ore).count();
                let counts = Ore::ALL.map(count);
                let rocks = map.tiles().filter(|(.., t)| t.kind == TileKind::Rock);
                let share = map.ores.len() as f32 / rocks.count() as f32;
                println!("{size:?} {seed}: {counts:?}, {share:.2} скал");
                assert!(counts.iter().all(|&count| count > 0), "{size:?} {seed}");
                assert!(share < 0.4, "{size:?} {seed}: {share}");
                for &(x, z) in map.ores.keys() {
                    assert_eq!(map.get(x, z).unwrap().kind, TileKind::Rock);
                }
            }
        }
    }

    #[test]
    fn gold_is_rarer_and_deeper_than_coal() {
        let (mut gold, mut coal) = (Vec::new(), Vec::new());
        for seed in 1..=20 {
            let map = generate(seed, MapSize::Medium);
            for (&(x, z), &ore) in &map.ores {
                let height = map.get(x, z).unwrap().height;
                match ore {
                    Ore::Gold => gold.push(height),
                    Ore::Coal => coal.push(height),
                    _ => {}
                }
            }
        }
        let average = |heights: &[f32]| heights.iter().sum::<f32>() / heights.len() as f32;
        assert!(gold.len() * 5 < coal.len());
        assert!(average(&gold) > average(&coal) + 0.2);
    }

    #[test]
    fn dug_tile_has_no_ore() {
        let mut map = generate(1, MapSize::Small);
        let again = map.ores.clone();
        map.place_ores(1);
        assert_eq!(map.ores, again, "повторяемо");
        let (&tile, _) = map.ores.first_key_value().unwrap();
        let mut floor = map.get(tile.0, tile.1).unwrap();
        floor.kind = TileKind::Stone;
        map.set(tile, floor);
        assert_eq!(map.ore(tile), None);
    }
}
