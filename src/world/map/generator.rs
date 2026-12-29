//! Генерация карты из шума.
//!
//! Шум: функция, которая каждой точке даёт «случайное» число, причём у соседних
//! точек числа близкие. Поэтому получаются плавные холмы, а не рябь.
//! Берём два независимых шума, высоту и влажность, и по ним решаем,
//! что на клетке: вода, песок, трава, лес или скала. Озёра и реки добавляет
//! `rivers.rs`, руду `ores.rs`.

use fastnoise_lite::{FastNoiseLite, FractalType, NoiseType};
use glam::Vec2;

use super::{
    Grid, Map, MapSize, PLAIN_HEIGHT, Tile, TileKind, WATER_LEVEL,
    rivers::{plain, shape_waters},
};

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

/// Создаёт карту. Одни и те же `seed` и размер всегда дают одну и ту же карту.
pub fn generate(seed: i32, size: MapSize) -> Map {
    let height_noise = noise(seed, HEIGHT_FREQUENCY);
    // Другой seed, иначе влажность повторяла бы высоту.
    let moisture_noise = noise(seed ^ 0x5EED, MOISTURE_FREQUENCY);

    let grid = Grid::new(size.side());
    let places = (0..grid.len()).map(|index| grid.place(index));
    let mut tiles = Vec::new();
    // Чем станет клетка, если воду на ней засыпать.
    let mut land = Vec::new();
    for place in places {
        let (nx, nz) = (place.x, place.y);
        // Шум примерно от -1 до 1. Сдвиг вверх добавляет суши.
        let height = height_noise.get_noise_2d(nx, nz) + 0.35 - edge_falloff(place, grid);
        let moisture = moisture_noise.get_noise_2d(nx, nz);
        tiles.push(classify(height, moisture));
        land.push(plain(growth(moisture)));
    }
    shape_waters(grid, &mut tiles, seed, &moisture_noise, &land);
    let mut map = Map::from_tiles(tiles);
    map.place_ores(seed);
    map
}

/// Лес там, где влажно, а где суше, трава.
fn growth(moisture: f32) -> TileKind {
    if moisture > FOREST_MOISTURE {
        TileKind::Forest
    } else {
        TileKind::Grass
    }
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
fn edge_falloff(place: Vec2, grid: Grid) -> f32 {
    let last = (grid.side() - 1) as f32;
    // От -1 до 1 по каждой оси.
    let position = place / last * 2.0 - 1.0;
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
        (growth(moisture), PLAIN_HEIGHT)
    } else {
        let steps = 1.0 + ((height - MOUNTAIN) / 0.12).floor().min(4.0);
        (TileKind::Rock, PLAIN_HEIGHT + steps * ROCK_STEP)
    };
    Tile { kind, height }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Карты с первыми номерами, каждая всех размеров.
    fn worlds(count: i32) -> impl Iterator<Item = (i32, MapSize)> {
        (1..=count).flat_map(|seed| MapSize::ALL.map(|size| (seed, size)))
    }

    fn share(map: &Map, kind: TileKind) -> f32 {
        let count = map.tiles().filter(|(.., tile)| tile.kind == kind).count();
        count as f32 / map.grid().len() as f32
    }

    #[test]
    fn seed_defines_the_map() {
        let tiles = |seed| {
            generate(seed, Default::default())
                .tiles()
                .collect::<Vec<_>>()
        };
        assert_eq!(tiles(5), tiles(5));
        assert_ne!(tiles(5), tiles(6));
    }

    #[test]
    fn edges_are_water() {
        for (seed, size) in worlds(20) {
            for (x, z, tile) in generate(seed, size).tiles() {
                let on_edge = [x, z].iter().any(|&i| i == 0 || i == size.side() - 1);
                assert!(!on_edge || tile.kind == TileKind::Water, "seed {seed}");
            }
        }
    }

    /// Рисует карты в файл: удобно смотреть, что получается.
    /// cargo test draw_maps -- --ignored
    #[test]
    #[ignore = "только по просьбе: пишет картинку на диск"]
    fn draw_maps() {
        const COLUMNS: usize = 6;
        const SCALE: usize = 2;
        // Ряд карт каждого размера, поле под каждой как под самую большую.
        let side = MapSize::Large.side() * SCALE + 6;
        let (width, height) = (side * COLUMNS, side * MapSize::ALL.len());
        let mut pixels = vec![0u8; width * height * 3];
        for number in 0..COLUMNS * MapSize::ALL.len() {
            let size = MapSize::ALL[number / COLUMNS];
            let map = generate((number % COLUMNS) as i32 + 1, size);
            for (x, z, tile) in map.tiles() {
                let ore = map.ore((x as i32, z as i32));
                let color = match tile.kind {
                    // Ярче, чем в игре: на мелкой карте иначе не разглядеть.
                    TileKind::Rock if ore.is_some() => ore
                        .unwrap()
                        .color()
                        .to_array()
                        .map(|c| (c.powf(0.4) * 330.0) as u8),
                    TileKind::Water if map.waters().is_sea(x as i32, z as i32) => [25, 50, 80],
                    TileKind::Water => [60, 130, 150],
                    TileKind::River => [90, 170, 220],
                    TileKind::Ford => [230, 200, 120],
                    TileKind::Sand => [190, 175, 130],
                    TileKind::Grass => [90, 120, 60],
                    TileKind::Forest => [45, 75, 40],
                    TileKind::Rock | TileKind::Stone => [110, 110, 120],
                };
                for (dx, dz) in (0..SCALE * SCALE).map(|i| (i % SCALE, i / SCALE)) {
                    let column = number % COLUMNS * side + x * SCALE + dx;
                    let row = number / COLUMNS * side + z * SCALE + dz;
                    let start = (row * width + column) * 3;
                    pixels[start..start + 3].copy_from_slice(&color);
                }
            }
        }
        let mut file = format!("P6 {width} {height} 255\n").into_bytes();
        file.extend(pixels);
        std::fs::write(std::env::temp_dir().join("simrust_maps.ppm"), file).unwrap();
    }

    /// На любой карте должно быть где строить и что добывать.
    #[test]
    fn every_map_is_playable() {
        for (seed, size) in worlds(50) {
            let map = generate(seed, size);
            let shares = [
                TileKind::Water,
                TileKind::Sand,
                TileKind::Grass,
                TileKind::Forest,
                TileKind::Rock,
            ]
            .map(|kind| share(&map, kind));
            println!("{size:?} {seed}: {shares:.2?}");
            let [water, sand, grass, forest, rock] = shares;
            assert!(water < 0.7, "seed {seed}: слишком много воды");
            assert!(sand > 0.01, "seed {seed}: нет песка");
            assert!(grass > 0.08, "seed {seed}: негде строить");
            assert!(forest > 0.03, "seed {seed}: нет леса");
            assert!(rock > 0.005, "seed {seed}: нет скал");
        }
    }
}
