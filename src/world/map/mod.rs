//! Карта: квадратная сетка клеток (тайлов).

mod generator;
mod grid;
mod ores;
mod relief;
mod rivers;
mod rocks;
mod shore;
mod size;
mod waters;

use std::{collections::BTreeMap, sync::OnceLock};

use glam::{Vec2, Vec3};

use serde::{Deserialize, Serialize};

use super::{
    area::TilePos,
    picking::{Aabb, Ray},
};

pub use generator::generate;
pub use grid::Grid;
pub use ores::Ore;
pub use relief::{CHANGE_RADIUS, DETAIL, Relief};
pub use shore::shore_distance;
pub use size::MapSize;
pub use waters::{WaterInfo, Waters};

/// Сторона карты в тестах, в клетках. В игре размер у каждой карты свой.
#[cfg(test)]
pub const MAP_SIZE: usize = 192;
/// Сторона клетки, метры. Угол карты в точке (0, 0), поэтому целая часть
/// координаты это номер клетки, какого бы размера ни была карта.
pub const TILE_SIZE: f32 = 1.0;

/// Высота поверхности воды.
pub const WATER_LEVEL: f32 = 0.0;
/// Высота равнины: песка, травы и леса. Скалы поднимаются над ней.
pub const PLAIN_HEIGHT: f32 = 0.3;
/// Клетка это столбик. Его низ спрятан под водой.
const TILE_BOTTOM: f32 = -0.5;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum TileKind {
    Water,
    Sand,
    Grass,
    Forest,
    Rock,
    /// Каменный пол на месте выкопанной скалы.
    Stone,
    /// Река: вода с течением.
    River,
    /// Брод: мелкое место реки, где её переходят.
    Ford,
}

impl TileKind {
    /// Глубокая вода: не пройти и не построить.
    pub fn is_water(self) -> bool {
        matches!(self, Self::Water | Self::River)
    }

    /// Всё, где есть вода, вместе с бродами.
    pub fn is_wet(self) -> bool {
        self.is_water() || self == Self::Ford
    }

    /// Цвет RGB в линейном пространстве, 0..1.
    /// Палитра мрачная: тёмные, почти без насыщенности цвета.
    pub fn color(self) -> Vec3 {
        match self {
            // Воду рисует свой шейдер (`shaders/water.frag`), цвет задан там.
            Self::Water | Self::River => Vec3::ZERO,
            Self::Sand => Vec3::new(0.150, 0.130, 0.100),
            Self::Grass => Vec3::new(0.070, 0.088, 0.042),
            Self::Forest => Vec3::new(0.045, 0.055, 0.034),
            Self::Rock => Vec3::new(0.085, 0.085, 0.095),
            Self::Stone => Vec3::new(0.062, 0.060, 0.060),
            Self::Ford => Vec3::new(0.105, 0.100, 0.088),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Tile {
    pub kind: TileKind,
    /// Высота верхней грани.
    pub height: f32,
}

#[derive(Serialize, Deserialize)]
#[serde(from = "MapFile")]
pub struct Map {
    /// Клетки подряд, строка за строкой (см. `Grid`).
    /// Один сплошной массив быстрее, чем массив массивов.
    tiles: Vec<Tile>,
    #[serde(skip)]
    grid: Grid,
    /// Считается по клеткам при первом вопросе (см. `waters`).
    #[serde(skip)]
    waters: OnceLock<Waters>,
    /// Клетки скал, в которых есть руда (см. `ores`).
    #[serde(with = "crate::save::pairs")]
    ores: BTreeMap<TilePos, Ore>,
}

/// Карта в сохранении: размер в нём не записан, он виден по числу клеток.
#[derive(Deserialize)]
struct MapFile {
    tiles: Vec<Tile>,
    #[serde(default, with = "crate::save::pairs")]
    ores: BTreeMap<TilePos, Ore>,
}

impl From<MapFile> for Map {
    fn from(file: MapFile) -> Self {
        Self {
            ores: file.ores,
            ..Self::from_tiles(file.tiles)
        }
    }
}

impl Map {
    /// Создаёт карту, спрашивая у функции каждую клетку.
    #[cfg(test)]
    pub fn from_fn(tile: impl Fn(usize, usize) -> Tile) -> Self {
        let tiles = (0..MAP_SIZE * MAP_SIZE)
            .map(|index| tile(index % MAP_SIZE, index / MAP_SIZE))
            .collect();
        Self::from_tiles(tiles)
    }

    fn from_tiles(tiles: Vec<Tile>) -> Self {
        Self {
            grid: Grid::new(tiles.len().isqrt()),
            tiles,
            waters: OnceLock::new(),
            ores: BTreeMap::new(),
        }
    }

    pub fn grid(&self) -> Grid {
        self.grid
    }

    /// Клеток вдоль стороны карты.
    pub fn side(&self) -> usize {
        self.grid.side()
    }

    /// Длина стороны карты, метры.
    pub fn length(&self) -> f32 {
        self.side() as f32 * TILE_SIZE
    }

    /// Где море, где озеро, а где река.
    pub fn waters(&self) -> &Waters {
        self.waters.get_or_init(|| Waters::new(self))
    }

    /// Все клетки вместе с координатами (x, z).
    pub fn tiles(&self) -> impl Iterator<Item = (usize, usize, Tile)> {
        let side = self.side();
        let tiles = self.tiles.iter().enumerate();
        tiles.map(move |(index, &tile)| (index % side, index / side, tile))
    }

    /// То же, но только там, где можно стоять: суша и броды. Воду рисует одна общая плоскость.
    pub fn land(&self) -> impl Iterator<Item = (usize, usize, Tile)> {
        self.tiles().filter(|(.., tile)| !tile.kind.is_water())
    }

    /// Клетка по координатам. `None` за краем карты.
    pub fn get(&self, x: i32, z: i32) -> Option<Tile> {
        self.grid.index((x, z)).map(|index| self.tiles[index])
    }

    /// Квадратная ли карта и разумного ли размера. Другой она бывает только в
    /// испорченном файле.
    pub fn is_complete(&self) -> bool {
        self.tiles.len() == self.grid.len() && size::SIDES.contains(&self.side())
    }

    /// Меняет клетку. За краем карты ничего не делает.
    pub fn set(&mut self, (x, z): TilePos, tile: Tile) {
        if let Some(index) = self.grid.index((x, z)) {
            let old = self.tiles[index];
            if old.kind.is_wet() || tile.kind.is_wet() {
                self.waters = OnceLock::new();
            }
            self.tiles[index] = tile;
            if tile.kind != TileKind::Rock {
                self.ores.remove(&(x, z));
            }
        }
    }

    /// Расстояние вдоль луча до поверхности суши.
    ///
    /// Идёт по клеткам, над которыми проходит луч, от ближней к дальней. Это
    /// нужно каждый кадр, а перебирать все клетки большой карты слишком долго.
    pub fn raycast(&self, ray: Ray) -> Option<f32> {
        /// Дальше этого не ищем: так далеко не бывает и края карты.
        const FURTHEST: f32 = 2000.0;
        let end = if ray.direction.y < 0.0 {
            ((TILE_BOTTOM - ray.origin.y) / ray.direction.y).min(FURTHEST)
        } else {
            FURTHEST
        };
        let origin = to_tile_space(ray.origin);
        let direction = to_tile_space(ray.direction);
        let mut tile = origin.floor();
        let step = Vec2::new(direction.x.signum(), direction.y.signum());
        // Сколько пройти вдоль луча, чтобы пересечь одну клетку по каждой оси, и
        // где он выйдет из нынешней. Вдоль оси может не двигаться вовсе: тогда
        // это бесконечность.
        let across = direction.abs().recip();
        let edge = tile + step.max(Vec2::ZERO);
        let leave = |edge: f32, origin: f32, direction: f32| {
            if direction == 0.0 {
                f32::INFINITY
            } else {
                (edge - origin) / direction
            }
        };
        let mut next = Vec2::new(
            leave(edge.x, origin.x, direction.x),
            leave(edge.y, origin.y, direction.y),
        );
        loop {
            let (x, z) = (tile.x as i32, tile.y as i32);
            let land = self.get(x, z).filter(|tile| !tile.kind.is_water());
            let hit = land.and_then(|tile| ray.hit_aabb(tile_box(x as usize, z as usize, tile)));
            if hit.is_some() {
                return hit;
            }
            if next.min_element() > end {
                return None;
            }
            if next.x < next.y {
                tile.x += step.x;
                next.x += across.x;
            } else {
                tile.y += step.y;
                next.y += across.y;
            }
        }
    }

    /// Точка земли или воды, в которую попал луч.
    pub fn surface_point(&self, ray: Ray) -> Option<Vec3> {
        let to_water = (WATER_LEVEL - ray.origin.y) / ray.direction.y;
        let distance = self
            .raycast(ray)
            .or((to_water.is_finite() && to_water > 0.0).then_some(to_water))?;
        Some(ray.origin + ray.direction * distance)
    }
}

/// Угол клетки с наименьшими координатами в мире, на высоте 0.
pub fn tile_corner(x: i32, z: i32) -> Vec3 {
    Vec3::new(x as f32, 0.0, z as f32) * TILE_SIZE
}

/// Середина клетки в мире, на высоте 0.
pub fn tile_center(x: i32, z: i32) -> Vec3 {
    tile_corner(x, z) + Vec3::new(0.5, 0.0, 0.5) * TILE_SIZE
}

/// Обратный перевод: точка мира в координатах клеток. Целая часть: номер клетки.
pub fn to_tile_space(point: Vec3) -> Vec2 {
    Vec2::new(point.x, point.z) / TILE_SIZE
}

/// Место клетки в мире: прямоугольный столбик.
pub fn tile_box(x: usize, z: usize, tile: Tile) -> Aabb {
    let corner = tile_corner(x as i32, z as i32);
    Aabb {
        min: corner.with_y(TILE_BOTTOM),
        max: (corner + Vec3::splat(TILE_SIZE)).with_y(tile.height),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiles_cover_the_map() {
        let tile = Tile {
            kind: TileKind::Grass,
            height: 0.3,
        };
        let length = MAP_SIZE as f32 * TILE_SIZE;
        assert_eq!(tile_box(0, 0, tile).min, Vec3::new(0.0, TILE_BOTTOM, 0.0));
        let last = tile_box(MAP_SIZE - 1, MAP_SIZE - 1, tile);
        assert_eq!(last.max, Vec3::new(length, 0.3, length));
    }

    #[test]
    fn raycast_finds_land_but_not_water() {
        // Левая половина карты: вода, правая: суша.
        let map = Map::from_fn(|x, _| Tile {
            kind: if x < MAP_SIZE / 2 {
                TileKind::Water
            } else {
                TileKind::Grass
            },
            height: 1.0,
        });
        let down = |x| Ray {
            origin: Vec3::new(MAP_SIZE as f32 / 2.0 + x, 11.0, 0.5),
            direction: Vec3::NEG_Y,
        };
        assert_eq!(map.raycast(down(5.5)), Some(10.0));
        assert_eq!(map.raycast(down(-5.5)), None);
        assert_eq!(map.surface_point(down(5.5)).unwrap().y, 1.0);
        assert_eq!(map.surface_point(down(-5.5)).unwrap().y, WATER_LEVEL);
    }

    /// Короткий путь по клеткам находит то же, что и перебор всей карты.
    #[test]
    fn raycast_agrees_with_checking_every_tile() {
        let map = generate(1, MapSize::Small);
        let mut hits = 0;
        for number in 0..400 {
            let chance = |salt| crate::world::random(5, number, 0, salt);
            // И с самой карты, и из-за её края.
            let origin = Vec3::new(chance(0) * 240.0 - 56.0, 2.0 + chance(1) * 90.0, 0.0);
            let origin = origin.with_z(chance(2) * 240.0 - 56.0);
            let target = Vec3::new(chance(3) * 128.0, 0.0, chance(4) * 128.0);
            let direction = (target - origin).normalize();
            let ray = Ray { origin, direction };
            let slow = map
                .land()
                .filter_map(|(x, z, tile)| ray.hit_aabb(tile_box(x, z, tile)))
                .min_by(f32::total_cmp);
            match (map.raycast(ray), slow) {
                (Some(quick), Some(slow)) => {
                    assert!((quick - slow).abs() < 0.01, "{ray:?}: {quick} {slow}");
                    hits += 1;
                }
                (quick, slow) => assert_eq!(quick, slow, "{ray:?}"),
            }
        }
        assert!(hits > 100, "{hits}");
        // Вверх и вдоль земли тоже должно закончиться.
        for direction in [Vec3::Y, Vec3::X, Vec3::NEG_Z] {
            let origin = Vec3::new(64.0, 50.0, 64.0);
            assert_eq!(map.raycast(Ray { origin, direction }), None);
        }
    }
}
