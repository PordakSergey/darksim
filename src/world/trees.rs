//! Деревья на лесных клетках: ели, мёртвые деревья и изредка проклятые.

use std::f32::consts::TAU;

use glam::{Mat4, Quat, Vec3};

use super::{
    map::{Map, TILE_SIZE, TileKind, tile_box},
    random::random,
    scene::{MeshKind, Object},
};

/// На какой доле лесных клеток растёт дерево.
const DENSITY: f32 = 0.6;
/// Доли видов. Остальное: ели.
const CURSED_SHARE: f32 = 0.02;
const DEAD_SHARE: f32 = 0.22;

pub fn plant(map: &Map, seed: i32) -> Vec<Object> {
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
            Object {
                mesh: choose_kind(random(seed, x, z, 7)),
                transform: Mat4::from_scale_rotation_translation(
                    Vec3::new(size, size * stretch, size),
                    Quat::from_rotation_y(angle),
                    top_center + shift,
                ),
                color: Vec3::splat(0.75 + 0.5 * random(seed, x, z, 6)),
                selectable: true,
                lit: false,
            }
        })
        .collect()
}

fn choose_kind(value: f32) -> MeshKind {
    if value < CURSED_SHARE {
        MeshKind::CursedTree
    } else if value < CURSED_SHARE + DEAD_SHARE {
        MeshKind::DeadTree
    } else {
        MeshKind::Spruce
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::map::{MAP_LENGTH, MAP_SIZE, generate};

    #[test]
    fn trees_grow_only_in_forest() {
        let map = generate(1);
        let trees = plant(&map, 1);
        for kind in [MeshKind::Spruce, MeshKind::DeadTree, MeshKind::CursedTree] {
            assert!(trees.iter().any(|tree| tree.mesh == kind), "нет {kind:?}");
        }
        let tiles: Vec<_> = map.tiles().collect();
        for tree in trees {
            let position = tree.transform.w_axis;
            let index = |v: f32| ((v + MAP_LENGTH / 2.0) / TILE_SIZE) as usize;
            let (.., tile) = tiles[index(position.z) * MAP_SIZE + index(position.x)];
            assert_eq!(tile.kind, TileKind::Forest);
        }
    }
}
