//! Карта: квадратная сетка клеток (тайлов).

mod generator;
mod relief;
mod rivers;
mod rocks;
mod shore;
mod waters;

use std::sync::OnceLock;

use glam::{Vec2, Vec3};

use serde::{Deserialize, Serialize};

use super::{
    area::TilePos,
    picking::{Aabb, Ray},
};

pub use generator::generate;
pub use relief::{CHANGE_RADIUS, DETAIL, Relief};
pub use shore::{SHORE_SIZE, shore_distance};
pub use waters::{WaterInfo, Waters};

/// Сколько клеток вдоль стороны карты.
pub const MAP_SIZE: usize = 128;
/// Сторона клетки, метры.
pub const TILE_SIZE: f32 = 1.0;
/// Длина стороны карты, метры. Центр карты в точке (0, 0).
pub const MAP_LENGTH: f32 = MAP_SIZE as f32 * TILE_SIZE;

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
pub struct Map {
    /// Клетки подряд, строка за строкой: номер клетки (x, z) равен z * MAP_SIZE + x.
    /// Один сплошной массив быстрее, чем массив массивов.
    tiles: Vec<Tile>,
    /// Считается по клеткам при первом вопросе (см. `waters`).
    #[serde(skip)]
    waters: OnceLock<Waters>,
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
            tiles,
            waters: OnceLock::new(),
        }
    }

    /// Где море, где озеро, а где река.
    pub fn waters(&self) -> &Waters {
        self.waters.get_or_init(|| Waters::new(self))
    }

    /// Все клетки вместе с координатами (x, z).
    pub fn tiles(&self) -> impl Iterator<Item = (usize, usize, Tile)> {
        self.tiles
            .iter()
            .enumerate()
            .map(|(index, &tile)| (index % MAP_SIZE, index / MAP_SIZE, tile))
    }

    /// То же, но только там, где можно стоять: суша и броды. Воду рисует одна общая плоскость.
    pub fn land(&self) -> impl Iterator<Item = (usize, usize, Tile)> {
        self.tiles().filter(|(.., tile)| !tile.kind.is_water())
    }

    /// Клетка по координатам. `None` за краем карты.
    pub fn get(&self, x: i32, z: i32) -> Option<Tile> {
        let size = MAP_SIZE as i32;
        let inside = (0..size).contains(&x) && (0..size).contains(&z);
        inside.then(|| self.tiles[(z * size + x) as usize])
    }

    /// Все ли клетки на месте. Неполной карта бывает только в чужом файле.
    pub fn is_complete(&self) -> bool {
        self.tiles.len() == MAP_SIZE * MAP_SIZE
    }

    /// Меняет клетку. За краем карты ничего не делает.
    pub fn set(&mut self, (x, z): TilePos, tile: Tile) {
        if let Some(old) = self.get(x, z) {
            if old.kind.is_wet() || tile.kind.is_wet() {
                self.waters = OnceLock::new();
            }
            self.tiles[z as usize * MAP_SIZE + x as usize] = tile;
        }
    }

    /// Расстояние вдоль луча до поверхности суши.
    pub fn raycast(&self, ray: Ray) -> Option<f32> {
        self.land()
            .filter_map(|(x, z, tile)| ray.hit_aabb(tile_box(x, z, tile)))
            .min_by(f32::total_cmp)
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
    Vec3::new(x as f32, 0.0, z as f32) * TILE_SIZE - Vec3::new(MAP_LENGTH, 0.0, MAP_LENGTH) / 2.0
}

/// Середина клетки в мире, на высоте 0.
pub fn tile_center(x: i32, z: i32) -> Vec3 {
    tile_corner(x, z) + Vec3::new(0.5, 0.0, 0.5) * TILE_SIZE
}

/// Обратный перевод: точка мира в координатах клеток. Целая часть: номер клетки.
pub fn to_tile_space(point: Vec3) -> Vec2 {
    (Vec2::new(point.x, point.z) + MAP_LENGTH / 2.0) / TILE_SIZE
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
        let half = MAP_LENGTH / 2.0;
        assert_eq!(
            tile_box(0, 0, tile).min,
            Vec3::new(-half, TILE_BOTTOM, -half)
        );
        let last = tile_box(MAP_SIZE - 1, MAP_SIZE - 1, tile);
        assert_eq!(last.max, Vec3::new(half, 0.3, half));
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
            origin: Vec3::new(x, 11.0, 0.5),
            direction: Vec3::NEG_Y,
        };
        assert_eq!(map.raycast(down(5.5)), Some(10.0));
        assert_eq!(map.raycast(down(-5.5)), None);
        assert_eq!(map.surface_point(down(5.5)).unwrap().y, 1.0);
        assert_eq!(map.surface_point(down(-5.5)).unwrap().y, WATER_LEVEL);
    }
}
