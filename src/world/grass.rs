//! Трава: где растут пучки, какие они и какого цвета.

use std::f32::consts::TAU;

use fastnoise_lite::{FastNoiseLite, NoiseType};
use glam::{Mat4, Quat, Vec2, Vec3};

use super::{
    map::{DETAIL, Map, Relief, TILE_SIZE, TileKind, tile_corner},
    random::random,
    scene::MeshKind,
};

/// Клетка делится на SLOTS × SLOTS мест, в каждом не больше одного пучка.
/// Так трава растёт равномерно, без комков и дыр.
const SLOTS: u32 = 4;
const SEED: i32 = 404;

/// Выгоревшая трава: в неё уходит часть пучков.
const DRY: Vec3 = Vec3::new(0.135, 0.120, 0.062);

/// Пучок травы, камыш или кувшинка.
pub struct Tuft {
    pub mesh: MeshKind,
    pub transform: Mat4,
    pub color: Vec3,
}

impl Tuft {
    pub const KINDS: [MeshKind; 4] = [
        MeshKind::GrassShort,
        MeshKind::GrassTall,
        MeshKind::Reed,
        MeshKind::Lily,
    ];
}

/// Выращивает траву на всей карте. Под постройками её прячет
/// шейдер. Пучки идут вперемешку: если нарисовать только первую половину,
/// трава станет вдвое реже, а не исчезнет с половины карты.
pub fn grow(map: &Map, relief: &Relief) -> Vec<Tuft> {
    let mut meadow = FastNoiseLite::with_seed(SEED);
    meadow.set_noise_type(Some(NoiseType::OpenSimplex2));
    meadow.set_frequency(Some(1.0));

    let mut tufts: Vec<(f32, Tuft)> = Vec::new();
    for (x, z, tile) in map.land() {
        // Доля занятых мест и доля высоких сухих пучков.
        let (cover, tall) = match tile.kind {
            TileKind::Grass => (0.98, 0.06),
            TileKind::Forest => (0.55, 0.16),
            // На песке лишь редкие кустики.
            TileKind::Sand => (0.06, 0.60),
            TileKind::Rock | TileKind::Stone => continue,
            TileKind::Water | TileKind::River | TileKind::Ford => continue,
        };
        for slot in 0..SLOTS * SLOTS {
            let chance = |salt: u32| random(SEED, x, z, slot * 16 + salt);
            let cell = Vec2::new((slot % SLOTS) as f32, (slot / SLOTS) as f32);
            let shift = Vec2::new(chance(0), chance(1));
            // Место внутри клетки, от 0 до 1.
            let inside = (cell + shift) / SLOTS as f32;
            let corner = tile_corner(x as i32, z as i32);
            let place = Vec2::new(corner.x, corner.z) + inside * TILE_SIZE;

            // Луг растёт пятнами: где густо, где почти голая земля.
            let patch = meadow.get_noise_2d(place.x * 0.16, place.y * 0.16)
                + 0.5 * meadow.get_noise_2d(place.x * 0.55, place.y * 0.55);
            if chance(2) > cover * (0.80 + 0.45 * patch) {
                continue;
            }

            let is_tall = chance(3) < tall;
            let size = 0.75 + 0.55 * chance(4) + 0.20 * patch;
            let node = (inside * DETAIL as f32).round();
            let (nx, nz) = (x * DETAIL + node.x as usize, z * DETAIL + node.y as usize);
            let dryness = 0.30 * chance(5) * chance(5) + if is_tall { 0.40 } else { 0.0 };
            // Модель темнее своего цвета, поэтому берём с запасом.
            let color = relief.color(nx, nz).lerp(DRY, dryness) * (1.15 + 0.45 * chance(6));

            let tuft = Tuft {
                mesh: if is_tall {
                    MeshKind::GrassTall
                } else {
                    MeshKind::GrassShort
                },
                transform: Mat4::from_scale_rotation_translation(
                    Vec3::new(size, size * (0.8 + 0.4 * chance(7)), size),
                    Quat::from_rotation_y(chance(8) * TAU),
                    Vec3::new(place.x, relief.height(nx, nz), place.y),
                ),
                color,
            };
            tufts.push((chance(9), tuft));
        }
    }
    tufts.sort_by(|(a, _), (b, _)| a.total_cmp(b));
    tufts.into_iter().map(|(_, tuft)| tuft).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::map::{MAP_SIZE, generate, to_tile_space};

    #[test]
    fn grass_covers_meadows_evenly() {
        let map = generate(1, Default::default());
        let relief = Relief::new(&map);
        let all = grow(&map, &relief);
        let meadows = map.tiles().filter(|(.., t)| t.kind == TileKind::Grass);
        assert!(all.len() > meadows.count() * 4, "{}", all.len());
        assert!(all.len() < 170_000, "{}", all.len());

        for tuft in &all {
            let place = tuft.transform.w_axis.truncate();
            let tile = to_tile_space(place).floor();
            let kind = map.get(tile.x as i32, tile.y as i32).unwrap().kind;
            assert!(kind != TileKind::Rock && !kind.is_wet());
        }
        // Первая половина списка покрывает всю карту, а не её часть.
        let first = &all[..all.len() / 2];
        let east = first
            .iter()
            .filter(|t| t.transform.w_axis.x > MAP_SIZE as f32 / 2.0)
            .count();
        assert!(east > first.len() / 5 && east < first.len() * 4 / 5);
        assert!(
            first
                .iter()
                .all(|t| t.transform.w_axis.x.abs() < MAP_SIZE as f32)
        );
    }
}
