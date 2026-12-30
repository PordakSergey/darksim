//! Сумрак под крышами: сколько дневного света не доходит до каждого места.
//!
//! Под крышей темно, свет неба попадает туда только сбоку: через открытый край
//! навеса или через окно, и быстро слабеет вглубь. Двери света не пропускают.
//! Огни сюда не входят, их шейдер считает отдельно.
//!
//! Картинка той же подробности, что и `light_mask`: у стены в доме одна сторона
//! тёмная, а другая освещена.

use std::collections::BTreeMap;

use super::{MASK_DETAIL, Structure, Structures};
use crate::world::area::{Area, SIDES, TilePos, offset};

/// Какая доля света остаётся через клетку от света.
const DEEPER: f32 = 0.70;
/// Сколько света пропускает окно.
const WINDOW: f32 = 0.65;
/// Слабее этого света уже не видно.
const FAINTEST: f32 = 0.01;

impl Structures {
    /// Задерживает ли клетка свет неба: стена, окно, дверь или скала.
    fn is_solid(&self, tile: TilePos) -> bool {
        self.standing(tile).is_some_and(Structure::is_barrier) || self.rocks.contains(&tile)
    }

    /// Доля дневного света в каждой клетке под крышей.
    fn daylight(&self) -> BTreeMap<TilePos, f32> {
        let inside = self.roofed().filter(|&tile| !self.is_solid(tile));
        let mut levels: BTreeMap<TilePos, f32> = inside.map(|tile| (tile, 0.0)).collect();
        // Свет расходится по клетке за проход, пока что-то ещё меняется.
        loop {
            let mut brighter = Vec::new();
            for (&tile, &level) in &levels {
                let light_at = |tile| levels.get(&tile).copied().unwrap_or(1.0);
                let from = |side: (i32, i32)| {
                    let next = offset(tile, side);
                    if self.standing(next) == Some(Structure::Window) {
                        let beyond = offset(next, side);
                        let is_open = !self.is_solid(beyond);
                        return if is_open {
                            light_at(beyond) * WINDOW
                        } else {
                            0.0
                        };
                    }
                    if self.is_solid(next) {
                        0.0
                    } else {
                        light_at(next) * DEEPER
                    }
                };
                let best = SIDES.into_iter().map(from).fold(0.0, f32::max);
                if best > level + FAINTEST {
                    brighter.push((tile, best));
                }
            }
            if brighter.is_empty() {
                return levels;
            }
            levels.extend(brighter);
        }
    }

    /// Строка за строкой, по байту на часть клетки: 0 светло как на улице,
    /// 255 дневного света нет совсем.
    pub fn gloom(&self) -> Vec<u8> {
        let side = self.grid.side();
        let size = side * MASK_DETAIL;
        let mut mask = vec![0; size * size];
        let levels = self.daylight();
        // Клетка и соседи: внутренняя сторона стен тоже тёмная.
        let near = |&(x, z): &TilePos| Area::between((x - 1, z - 1), (x + 1, z + 1)).tiles();
        let tiles: std::collections::BTreeSet<TilePos> = levels.keys().flat_map(near).collect();
        let light_at = |tile| {
            let level = levels.get(&tile).copied().unwrap_or(1.0);
            (!self.is_solid(tile)).then_some(level)
        };
        for tile in tiles {
            let (Ok(left), Ok(top)) = (usize::try_from(tile.0), usize::try_from(tile.1)) else {
                continue;
            };
            if left >= side || top >= side || (!levels.contains_key(&tile) && !self.is_solid(tile))
            {
                continue; // на улице светло до самого края навеса
            }
            for part in 0..MASK_DETAIL * MASK_DETAIL {
                let (px, pz) = (part % MASK_DETAIL, part / MASK_DETAIL);
                // Плавно смешиваем с соседями, к которым эта часть ближе. Стены
                // пропускаем: так каждая их половина берёт свет своей стороны.
                let split = |part: usize| {
                    let away = (part as f32 + 0.5) / MASK_DETAIL as f32 - 0.5;
                    (if away < 0.0 { -1 } else { 1 }, away.abs())
                };
                let ((dx, wx), (dz, wz)) = (split(px), split(pz));
                let (beside, behind) = (offset(tile, (dx, 0)), offset(tile, (0, dz)));
                let mut parts = vec![
                    (tile, (1.0 - wx) * (1.0 - wz)),
                    (beside, wx * (1.0 - wz)),
                    (behind, (1.0 - wx) * wz),
                ];
                // Наискосок между двумя стенами свет не протекает.
                let is_corner = self.is_solid(beside) && self.is_solid(behind);
                if !is_corner || self.is_solid(tile) {
                    parts.push((offset(tile, (dx, dz)), wx * wz));
                }
                let (mut sum, mut weight) = (0.0, 0.0);
                for (light, share) in parts
                    .into_iter()
                    .filter_map(|(tile, share)| Some((light_at(tile)?, share)))
                {
                    sum += light * share;
                    weight += share;
                }
                if weight > 0.0 {
                    let index = (top * MASK_DETAIL + pz) * size + left * MASK_DETAIL + px;
                    mask[index] = ((1.0 - sum / weight) * 255.0).round() as u8;
                }
            }
        }
        mask
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::Material;

    /// Дом 7×7 со стенами по краю, левый верхний угол в (10, 10).
    fn house(has_roof: bool) -> Structures {
        let mut structures = Structures::default();
        for tile in Area::between((10, 10), (16, 16)).tiles() {
            let is_edge = [10, 16].contains(&tile.0) || [10, 16].contains(&tile.1);
            if is_edge {
                structures.set(tile, Structure::Wall);
            }
            if has_roof {
                structures.roofs.insert(tile, Material::Wood);
            }
        }
        structures
    }

    /// Значение посередине части клетки.
    fn at(structures: &Structures, (x, z): (usize, usize), (px, pz): (usize, usize)) -> u8 {
        let size = structures.grid.side() * MASK_DETAIL;
        structures.gloom()[(z * MASK_DETAIL + pz) * size + x * MASK_DETAIL + px]
    }

    #[test]
    fn closed_house_is_dark_inside_and_light_outside() {
        let house = house(true);
        assert_eq!(at(&house, (13, 13), (1, 1)), 255);
        assert_eq!(at(&house, (11, 11), (0, 0)), 255, "и в углу");
        // Стена слева: снаружи светло, изнутри темно.
        assert_eq!(at(&house, (10, 13), (0, 1)), 0);
        assert_eq!(at(&house, (10, 13), (3, 1)), 255);
        assert_eq!(at(&house, (9, 13), (3, 1)), 0, "снаружи у стены");
        assert!(super::tests::house(false).gloom().iter().all(|&v| v == 0));
    }

    #[test]
    fn window_lights_the_room_but_door_does_not() {
        let mut house = house(true);
        house.set((10, 13), Structure::Door);
        assert_eq!(at(&house, (11, 13), (2, 2)), 255);
        house.set((10, 13), Structure::Window);
        let near = at(&house, (11, 13), (1, 1));
        let far = at(&house, (14, 13), (1, 1));
        assert!(near < 140 && far > near + 30, "{near} {far}");
    }

    #[test]
    fn open_side_lets_the_light_in() {
        let mut house = house(true);
        for z in 11..16 {
            house.standing.remove(&(10, z));
        }
        let steps = [10, 12, 14].map(|x| at(&house, (x, 13), (1, 1)));
        assert!(steps[0] < 100 && steps.is_sorted(), "{steps:?}");
    }
}
