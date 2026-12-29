//! Генерация карты из шума.
//!
//! Шум: функция, которая каждой точке даёт «случайное» число, причём у соседних
//! точек числа близкие. Поэтому получаются плавные холмы, а не рябь.
//! Берём два независимых шума, высоту и влажность, и по ним решаем,
//! что на клетке: вода, песок, трава, лес или скала.

use fastnoise_lite::{FastNoiseLite, FractalType, NoiseType};
use glam::Vec2;

use super::{MAP_SIZE, Map, PLAIN_HEIGHT, Tile, TileKind, WATER_LEVEL};

/// Чем больше частота, тем мельче острова и холмы.
const HEIGHT_FREQUENCY: f32 = 0.022;
const MOISTURE_FREQUENCY: f32 = 0.035;

// Границы высоты. Выше значение: больше предыдущего типа местности.
const SEA: f32 = 0.0;
const BEACH: f32 = 0.07;
const MOUNTAIN: f32 = 0.52;
/// С какой влажности трава становится лесом.
const FOREST_MOISTURE: f32 = 0.08;

/// Скалы поднимаются ступенями.
const ROCK_STEP: f32 = 0.5;

/// Создаёт карту. Один и тот же `seed` всегда даёт одну и ту же карту.
pub fn generate(seed: i32) -> Map {
    let height_noise = noise(seed, HEIGHT_FREQUENCY);
    // Другой seed, иначе влажность повторяла бы высоту.
    let moisture_noise = noise(seed ^ 0x5EED, MOISTURE_FREQUENCY);

    Map::from_fn(|x, z| {
        let (nx, nz) = (x as f32, z as f32);
        // Шум примерно от -1 до 1. Сдвиг вверх добавляет суши.
        let height = height_noise.get_noise_2d(nx, nz) + 0.35 - edge_falloff(x, z);
        let moisture = moisture_noise.get_noise_2d(nx, nz);
        classify(height, moisture)
    })
}

fn noise(seed: i32, frequency: f32) -> FastNoiseLite {
    let mut noise = FastNoiseLite::with_seed(seed);
    noise.set_noise_type(Some(NoiseType::OpenSimplex2));
    noise.set_frequency(Some(frequency));
    // Складываем 4 слоя: крупный задаёт форму, мелкие добавляют неровностей.
    noise.set_fractal_type(Some(FractalType::FBm));
    noise.set_fractal_octaves(Some(4));
    noise
}

/// Насколько опустить клетку, чтобы карта стала островом:
/// 0 в центре и больше 1.35 (то есть всегда вода) на самом краю.
fn edge_falloff(x: usize, z: usize) -> f32 {
    let last = (MAP_SIZE - 1) as f32;
    // От -1 до 1 по каждой оси.
    let position = Vec2::new(x as f32, z as f32) / last * 2.0 - 1.0;
    // Четвёртая степень: почти 0 в середине и резкий рост у края.
    1.4 * position.abs().max_element().powi(4)
}

fn classify(height: f32, moisture: f32) -> Tile {
    let (kind, height) = if height < SEA {
        (TileKind::Water, WATER_LEVEL)
    } else if height < BEACH {
        (TileKind::Sand, PLAIN_HEIGHT)
    } else if height < MOUNTAIN {
        // Равнина плоская, и песок с ней вровень: на границе удобно строить.
        let kind = if moisture > FOREST_MOISTURE {
            TileKind::Forest
        } else {
            TileKind::Grass
        };
        (kind, PLAIN_HEIGHT)
    } else {
        let steps = 1.0 + ((height - MOUNTAIN) / 0.12).floor().min(4.0);
        (TileKind::Rock, PLAIN_HEIGHT + steps * ROCK_STEP)
    };
    Tile { kind, height }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn share(map: &Map, kind: TileKind) -> f32 {
        let count = map.tiles().filter(|(.., tile)| tile.kind == kind).count();
        count as f32 / (MAP_SIZE * MAP_SIZE) as f32
    }

    #[test]
    fn seed_defines_the_map() {
        let tiles = |seed| generate(seed).tiles().collect::<Vec<_>>();
        assert_eq!(tiles(5), tiles(5));
        assert_ne!(tiles(5), tiles(6));
    }

    #[test]
    fn edges_are_water() {
        for seed in 1..=20 {
            for (x, z, tile) in generate(seed).tiles() {
                let on_edge = [x, z].iter().any(|&i| i == 0 || i == MAP_SIZE - 1);
                assert!(!on_edge || tile.kind == TileKind::Water, "seed {seed}");
            }
        }
    }

    /// На любой карте должно быть где строить и что добывать.
    #[test]
    fn every_map_is_playable() {
        for seed in 1..=50 {
            let map = generate(seed);
            let shares = [
                TileKind::Water,
                TileKind::Sand,
                TileKind::Grass,
                TileKind::Forest,
                TileKind::Rock,
            ]
            .map(|kind| share(&map, kind));
            println!("seed {seed}: {shares:.2?}");
            let [water, sand, grass, forest, rock] = shares;
            assert!(water < 0.7, "seed {seed}: слишком много воды");
            assert!(sand > 0.01, "seed {seed}: нет песка");
            assert!(grass > 0.08, "seed {seed}: негде строить");
            assert!(forest > 0.03, "seed {seed}: нет леса");
            assert!(rock > 0.005, "seed {seed}: нет скал");
        }
    }
}
