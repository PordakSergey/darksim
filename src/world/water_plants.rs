//! Камыш и кувшинки: по ним озеро видно издалека. Рисуются вместе с травой.

use std::f32::consts::TAU;

use fastnoise_lite::{FastNoiseLite, NoiseType};
use glam::{Mat4, Quat, Vec2, Vec3};

use super::{
    grass::Tuft,
    map::{DETAIL, Map, Relief, TILE_SIZE, TileKind, WATER_LEVEL, tile_corner},
    random::random,
    scene::MeshKind,
};

/// Клетка делится на SLOTS × SLOTS мест, как у травы.
const SLOTS: u32 = 3;
const SEED: i32 = 505;

/// Камыш стоит у самого берега: дно от и до.
const REED_DEPTH: (f32, f32) = (-0.42, 0.05);
/// Кувшинки дальше, но не на середине озера.
const LILY_DEPTH: (f32, f32) = (-1.75, -0.50);

/// Растения идут вперемешку, как и трава: см. `grass::grow`.
pub fn grow(map: &Map, relief: &Relief) -> Vec<Tuft> {
    let mut thickets = FastNoiseLite::with_seed(SEED);
    thickets.set_noise_type(Some(NoiseType::OpenSimplex2));
    thickets.set_frequency(Some(0.11));

    let mut plants: Vec<(f32, Tuft)> = Vec::new();
    for (x, z, tile) in map.tiles() {
        let is_lake = tile.kind == TileKind::Water && !map.waters().is_sea(x as i32, z as i32);
        if !is_lake && tile.kind != TileKind::River {
            continue;
        }
        for slot in 0..SLOTS * SLOTS {
            let chance = |salt: u32| random(SEED, x, z, slot * 16 + salt);
            let cell = Vec2::new((slot % SLOTS) as f32, (slot / SLOTS) as f32);
            let inside = (cell + Vec2::new(chance(0), chance(1))) / SLOTS as f32;
            let corner = tile_corner(x as i32, z as i32);
            let place = Vec2::new(corner.x, corner.z) + inside * TILE_SIZE;
            let node = (inside * DETAIL as f32).round();
            let bottom = relief.height(x * DETAIL + node.x as usize, z * DETAIL + node.y as usize);
            let is_between = |(low, high): (f32, f32)| (low..high).contains(&bottom);

            // Зарослями, а не ровной каймой: между ними берег открыт.
            let reeds = thickets.get_noise_2d(place.x, place.y);
            let lilies = thickets.get_noise_2d(place.x + 400.0, place.y);
            let mesh = if is_between(REED_DEPTH) {
                // Течение камыш вымывает.
                let share = if is_lake { 1.4 } else { 0.45 };
                (chance(2) < (reeds + 0.10) * share).then_some(MeshKind::Reed)
            } else if is_between(LILY_DEPTH) && is_lake {
                (chance(2) < (lilies - 0.12) * 0.8).then_some(MeshKind::Lily)
            } else {
                None
            };
            let Some(mesh) = mesh else { continue };
            let size = 0.75 + 0.50 * chance(4);
            let tint = Vec3::new(1.0 + 0.35 * chance(5), 1.0 + 0.15 * chance(6), 1.0);
            let tuft = Tuft {
                mesh,
                transform: Mat4::from_scale_rotation_translation(
                    Vec3::new(size, if mesh == MeshKind::Reed { size } else { 1.0 }, size),
                    Quat::from_rotation_y(chance(8) * TAU),
                    Vec3::new(place.x, WATER_LEVEL, place.y),
                ),
                color: tint * (0.75 + 0.35 * chance(7)),
            };
            plants.push((chance(9), tuft));
        }
    }
    plants.sort_by(|(a, _), (b, _)| a.total_cmp(b));
    plants.into_iter().map(|(_, tuft)| tuft).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::map::{generate, to_tile_space};

    #[test]
    fn plants_grow_in_lakes_and_rivers_but_not_in_the_sea() {
        let map = generate(1, Default::default());
        let plants = grow(&map, &Relief::new(&map));
        let count = |kind| plants.iter().filter(|plant| plant.mesh == kind).count();
        let (reeds, lilies) = (count(MeshKind::Reed), count(MeshKind::Lily));
        assert!((60..3000).contains(&reeds), "{reeds}");
        assert!((10..1500).contains(&lilies), "{lilies}");
        for plant in &plants {
            let tile = to_tile_space(plant.transform.w_axis.truncate()).floor();
            let (x, z) = (tile.x as i32, tile.y as i32);
            assert!(map.get(x, z).unwrap().kind.is_water());
            assert!(!map.waters().is_sea(x, z), "{x} {z}");
        }
    }
}
