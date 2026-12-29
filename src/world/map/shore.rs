//! Расстояние от воды до берега. По нему вода решает, где мелко и где пена.

use super::{
    MAP_SIZE, TILE_SIZE, WATER_LEVEL,
    relief::{DETAIL, Relief, spread_distance},
};

/// Сторона всей карты расстояний: по точке на каждый шаг рельефа.
pub const SHORE_SIZE: usize = MAP_SIZE * DETAIL;
/// Дальше этого расстояния (метры) всё считается открытым морем.
/// Совпадает с SHORE_RANGE в `shaders/water.frag`.
pub const SHORE_RANGE: f32 = 8.0;

/// Строка за строкой: 0 у берега и на суше, 255 на расстоянии `SHORE_RANGE`.
pub fn shore_distance(relief: &Relief) -> Vec<u8> {
    let step = TILE_SIZE / DETAIL as f32;
    let mut distance: Vec<f32> = (0..SHORE_SIZE * SHORE_SIZE)
        .map(|index| {
            let (x, z) = (index % SHORE_SIZE, index / SHORE_SIZE);
            // Середина между четырьмя точками рельефа.
            let height = [(0, 0), (1, 0), (0, 1), (1, 1)]
                .map(|(dx, dz)| relief.height(x + dx, z + dz))
                .iter()
                .sum::<f32>()
                / 4.0;
            if height > WATER_LEVEL {
                0.0
            } else {
                SHORE_RANGE
            }
        })
        .collect();
    spread_distance(&mut distance, SHORE_SIZE, step);
    distance
        .into_iter()
        .map(|meters| (meters / SHORE_RANGE * 255.0).round() as u8)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::map::{Map, Tile, TileKind};

    #[test]
    fn distance_grows_away_from_the_island() {
        // Остров 5×5 клеток с серединой в (60, 60).
        let map = Map::from_fn(|x, z| {
            let inside = x.abs_diff(60) <= 2 && z.abs_diff(60) <= 2;
            Tile {
                kind: if inside {
                    TileKind::Sand
                } else {
                    TileKind::Water
                },
                height: if inside { 0.3 } else { 0.0 },
            }
        });
        let shore = shore_distance(&Relief::new(&map));
        let meters = |x: usize, z: usize| {
            let point = shore[(z * DETAIL + 2) * SHORE_SIZE + x * DETAIL + 2];
            f32::from(point) / 255.0 * SHORE_RANGE
        };
        assert_eq!(meters(60, 60), 0.0);
        // Одинаково во все стороны, с поправкой на извилистость берега.
        for (x, z) in [(66, 60), (54, 60), (60, 66), (60, 54)] {
            assert!(
                (meters(x, z) - 3.1).abs() < 0.8,
                "{x} {z}: {}",
                meters(x, z)
            );
        }
        assert_eq!(meters(90, 60), SHORE_RANGE);
    }
}
