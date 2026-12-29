//! Деревья на лесных клетках. Каждый вид растёт рощами, на границе рощи
//! смешиваются. Мёртвые и проклятые деревья попадаются везде.

use std::f32::consts::TAU;

use fastnoise_lite::{FastNoiseLite, NoiseType};
use glam::{Mat4, Quat, Vec3};

use super::{
    map::{Map, TILE_SIZE, TileKind, tile_box},
    random::random,
    scene::{MeshKind, Object},
};

/// На какой доле лесных клеток растёт дерево.
const DENSITY: f32 = 0.6;
/// Доли мёртвых и проклятых деревьев. Остальные живые, какие именно, решает
/// `Groves`.
const CURSED_SHARE: f32 = 0.02;
const DEAD_SHARE: f32 = 0.22;

pub fn plant(map: &Map, seed: i32) -> Vec<Object> {
    let groves = Groves::new(seed);
    map.tiles()
        .filter(|&(x, z, tile)| tile.kind == TileKind::Forest && random(seed, x, z, 0) < DENSITY)
        .map(|(x, z, tile)| {
            // Размер, сдвиг и поворот у каждого дерева свои: лес не выглядит сеткой.
            let size = 0.75 + 0.45 * random(seed, x, z, 1);
            let stretch = 0.9 + 0.25 * random(seed, x, z, 2);
            let shift = Vec3::new(
                random(seed, x, z, 3) - 0.5,
                0.0,
                random(seed, x, z, 4) - 0.5,
            ) * 0.4
                * TILE_SIZE;
            let angle = random(seed, x, z, 5) * TAU;

            let bounds = tile_box(x, z, tile);
            let top_center = ((bounds.min + bounds.max) / 2.0).with_y(tile.height);
            let mesh = choose_kind(&groves, seed, x, z);
            Object {
                mesh,
                transform: Mat4::from_scale_rotation_translation(
                    Vec3::new(size, size * stretch, size),
                    Quat::from_rotation_y(angle),
                    top_center + shift,
                ),
                color: shade(mesh, random(seed, x, z, 6), random(seed, x, z, 8)),
                selectable: true,
                lit: false,
            }
        })
        .collect()
}

/// Светлее или темнее соседей, а у лиственных ещё и желтее или зеленее.
fn shade(mesh: MeshKind, brightness: f32, hue: f32) -> Vec3 {
    let brightness = 0.75 + 0.5 * brightness;
    let is_leafy = matches!(mesh, MeshKind::Oak | MeshKind::Birch);
    let (green, yellow) = if is_leafy {
        (Vec3::new(0.82, 1.06, 0.95), Vec3::new(1.22, 0.96, 0.80))
    } else {
        (Vec3::new(0.95, 1.0, 1.06), Vec3::new(1.06, 1.0, 0.92))
    };
    green.lerp(yellow, hue) * brightness
}

/// Какому виду где нравится: у каждого свой плавный шум по карте.
struct Groves {
    /// Вид, его шум и насколько он распространён.
    kinds: Vec<(MeshKind, FastNoiseLite, f32)>,
}

impl Groves {
    fn new(seed: i32) -> Self {
        let kinds = [
            (MeshKind::Spruce, 0.25),
            (MeshKind::Pine, 0.05),
            (MeshKind::Birch, 0.0),
            (MeshKind::Oak, -0.05),
        ];
        let kinds = kinds
            .into_iter()
            .enumerate()
            .map(|(index, (kind, favour))| {
                let mut noise = FastNoiseLite::with_seed(seed.wrapping_add(500 + index as i32));
                noise.set_noise_type(Some(NoiseType::OpenSimplex2));
                // Роща получается шириной примерно в десять клеток.
                noise.set_frequency(Some(0.05));
                (kind, noise, favour)
            });
        Self {
            kinds: kinds.collect(),
        }
    }

    fn living(&self, seed: i32, x: usize, z: usize) -> MeshKind {
        let score = |index: usize| {
            let (_, noise, favour) = &self.kinds[index];
            // Случайная добавка размывает границы рощ.
            let chance = random(seed, x, z, 20 + index as u32);
            noise.get_noise_2d(x as f32, z as f32) + favour + 0.6 * chance
        };
        let best = (0..self.kinds.len()).max_by(|&a, &b| score(a).total_cmp(&score(b)));
        self.kinds[best.unwrap_or(0)].0
    }
}

fn choose_kind(groves: &Groves, seed: i32, x: usize, z: usize) -> MeshKind {
    let value = random(seed, x, z, 7);
    let variant = random(seed, x, z, 9);
    if value < CURSED_SHARE {
        return MeshKind::CursedTree;
    }
    if value < CURSED_SHARE + DEAD_SHARE {
        return match variant {
            v if v < 0.40 => MeshKind::DeadTree,
            v if v < 0.75 => MeshKind::DeadTreeTall,
            _ => MeshKind::BrokenTree,
        };
    }
    match groves.living(seed, x, z) {
        MeshKind::Spruce if variant < 0.20 => MeshKind::SpruceYoung,
        MeshKind::Spruce if variant < 0.50 => MeshKind::SpruceTall,
        kind => kind,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::map::{MAP_SIZE, generate};

    const KINDS: [MeshKind; 10] = [
        MeshKind::Spruce,
        MeshKind::SpruceTall,
        MeshKind::SpruceYoung,
        MeshKind::Pine,
        MeshKind::Oak,
        MeshKind::Birch,
        MeshKind::DeadTree,
        MeshKind::DeadTreeTall,
        MeshKind::BrokenTree,
        MeshKind::CursedTree,
    ];

    /// Ни один живой вид не вытесняет остальные, на какой бы карте ни играли.
    #[test]
    fn forests_are_mixed_on_every_map() {
        for seed in 1..=8 {
            let trees = plant(&generate(seed, Default::default()), seed);
            let share = |kinds: &[MeshKind]| {
                let count = trees.iter().filter(|tree| kinds.contains(&tree.mesh));
                count.count() as f32 / trees.len() as f32
            };
            let spruces = [
                MeshKind::Spruce,
                MeshKind::SpruceTall,
                MeshKind::SpruceYoung,
            ];
            let shares = [
                share(&spruces),
                share(&[MeshKind::Pine]),
                share(&[MeshKind::Birch]),
                share(&[MeshKind::Oak]),
            ];
            println!("{seed}: {shares:.2?} из {}", trees.len());
            assert!(
                shares.iter().all(|s| (0.03..0.60).contains(s)),
                "{shares:?}"
            );
        }
    }

    #[test]
    fn trees_grow_only_in_forest() {
        let map = generate(1, Default::default());
        let trees = plant(&map, 1);
        for kind in KINDS {
            assert!(trees.iter().any(|tree| tree.mesh == kind), "нет {kind:?}");
        }
        let tiles: Vec<_> = map.tiles().collect();
        for tree in trees {
            let position = tree.transform.w_axis;
            let index = |v: f32| (v / TILE_SIZE) as usize;
            let (.., tile) = tiles[index(position.z) * MAP_SIZE + index(position.x)];
            assert_eq!(tile.kind, TileKind::Forest);
        }
    }
}
