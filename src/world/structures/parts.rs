//! Собирает постройки из деталей так, чтобы соседние клетки стыковались.

use std::f32::consts::FRAC_PI_2;

use glam::{Mat4, Vec3};

use super::{Design, Material, Structure};
use crate::world::{
    area::{TilePos, offset},
    map::{TILE_SIZE, tile_center},
    scene::{MeshKind, Object},
};

/// Где у рамы двери петли, как у модели в `assets/blender/structures.py`.
const HINGE: Vec3 = Vec3::new(-0.36, 0.0, 0.0);
/// На какой высоте лежит плита чертежа крыши.
const ROOF_HEIGHT: f32 = 1.32;
/// Насколько поворачивается распахнутая дверь.
const OPEN_ANGLE: f32 = 1.75;

/// Приоткрывает дверь: `opening` от 0 до 1.
pub fn open_door(parts: &mut [Object], opening: f32) {
    for part in parts {
        if part.mesh == MeshKind::DoorLeaf {
            part.transform *= Mat4::from_rotation_y(opening * OPEN_ANGLE);
        }
    }
}

/// Детали постройки в клетке. Соседей описывают две функции: стоит ли там
/// преграда (стена, окно, дверь) и какой там пол.
pub fn objects(
    tile: TilePos,
    design: Design,
    ground: f32,
    is_barrier: impl Fn(TilePos) -> bool,
    floor: impl Fn(TilePos) -> Option<Material>,
) -> Vec<Object> {
    let center = tile_center(tile.0, tile.1).with_y(ground);
    let mesh = |structure| mesh_of(structure, design.material);
    match design.structure {
        Structure::Wall => {
            let arm = match design.material {
                Material::Wood => MeshKind::WallArm,
                Material::Stone => MeshKind::StoneWallArm,
            };
            let mut parts = vec![part(mesh(Structure::Wall), center, 0)];
            // Плечо модели смотрит в +Z. Каждая четверть оборота поворачивает
            // его дальше: +X, -Z, -X.
            for (turns, side) in (0..).zip([(0, 1), (1, 0), (0, -1), (-1, 0)]) {
                if is_barrier(offset(tile, side)) {
                    parts.push(part(arm, center, turns));
                }
            }
            parts.extend(floor_under_wall(tile, center, &floor));
            parts
        }
        Structure::Door | Structure::Window => {
            let turns = i32::from(runs_along_z(tile, &is_barrier));
            let mut parts = if design.structure == Structure::Door {
                let mut leaf = part(MeshKind::DoorLeaf, center, turns);
                leaf.transform *= Mat4::from_translation(HINGE);
                vec![part(mesh(Structure::Door), center, turns), leaf]
            } else {
                vec![part(mesh(Structure::Window), center, turns)]
            };
            parts.extend(floor_under_wall(tile, center, &floor));
            parts
        }
        // Кровать изголовьем к стене, факел на стене. Для него «преграда» это
        // только сплошная стена, об этом заботится `planned_objects`.
        Structure::Bed | Structure::WallTorch => {
            let turns = bed_turns(tile, is_barrier);
            vec![part(mesh(design.structure), center, turns)]
        }
        // Настоящую крышу рисует `render/roof.rs`, а это плита для чертежа.
        Structure::Roof => {
            let mut slab = part(MeshKind::Cube, center + Vec3::Y * ROOF_HEIGHT, 0);
            slab.transform *= Mat4::from_scale(Vec3::new(1.0, 0.06, 1.0));
            slab.color = Vec3::splat(0.08);
            vec![slab]
        }
        structure => vec![part(mesh(structure), center, 0)],
    }
}

/// Главная деталь постройки из этого материала.
fn mesh_of(structure: Structure, material: Material) -> MeshKind {
    let (wooden, stone) = match structure {
        Structure::Wall => (MeshKind::WallPost, MeshKind::StoneWallPost),
        Structure::Window => (MeshKind::Window, MeshKind::StoneWindow),
        Structure::Door => (MeshKind::Door, MeshKind::StoneDoor),
        Structure::Torch => (MeshKind::Torch, MeshKind::StoneTorch),
        Structure::WallTorch => (MeshKind::WallTorch, MeshKind::StoneWallTorch),
        Structure::Bed => (MeshKind::Bed, MeshKind::StoneBed),
        Structure::Hearth => (MeshKind::Hearth, MeshKind::StoneHearth),
        Structure::Floor => (MeshKind::Floor, MeshKind::StoneFloor),
        Structure::Bridge => (MeshKind::BridgeDeck, MeshKind::StoneBridgeDeck),
        Structure::Roof => (MeshKind::Cube, MeshKind::Cube),
    };
    match material {
        Material::Wood => wooden,
        Material::Stone => stone,
    }
}

/// Дверь и окно встают вдоль той стены, в которую их врезали.
/// Возвращает `true`, если она идёт вдоль Z, а не вдоль X.
pub fn runs_along_z(tile: TilePos, is_barrier: impl Fn(TilePos) -> bool) -> bool {
    let has = |by| is_barrier(offset(tile, by));
    let along_x = has((1, 0)) || has((-1, 0));
    let along_z = has((0, 1)) || has((0, -1));
    along_z && !along_x
}

/// На сколько четвертей повернуть кровать, чтобы изголовье встало к стене.
/// Вдали от стен оно смотрит от камеры.
pub fn bed_turns(tile: TilePos, is_barrier: impl Fn(TilePos) -> bool) -> i32 {
    let heads = [(0, -1), (-1, 0), (0, 1), (1, 0)];
    let wall = heads
        .into_iter()
        .position(|by| is_barrier(offset(tile, by)));
    wall.unwrap_or(0) as i32
}

/// Стена тоньше клетки. Чтобы вдоль неё не оставалась полоска травы, четверти
/// клетки, которые выходят к полу, тоже застилаем.
fn floor_under_wall(
    tile: TilePos,
    center: Vec3,
    floor: &impl Fn(TilePos) -> Option<Material>,
) -> Vec<Object> {
    let floor = |by| floor(offset(tile, by));
    let quarter = |(x, z): TilePos| {
        let floor = floor((x, 0))
            .or_else(|| floor((0, z)))
            .or_else(|| floor((x, z)))?;
        let mesh = match floor {
            Material::Wood => MeshKind::FloorQuarter,
            Material::Stone => MeshKind::StoneFloorQuarter,
        };
        let shift = Vec3::new(x as f32, 0.0, z as f32) * TILE_SIZE / 4.0;
        Some(part(mesh, center + shift, 0))
    };
    let corners = [(1, 1), (1, -1), (-1, 1), (-1, -1)];
    corners.into_iter().filter_map(quarter).collect()
}

pub(super) fn part(mesh: MeshKind, position: Vec3, turns: i32) -> Object {
    Object {
        mesh,
        transform: Mat4::from_translation(position)
            * Mat4::from_rotation_y(turns as f32 * FRAC_PI_2),
        color: Vec3::ONE,
        selectable: false,
        lit: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn count(parts: &[Object], mesh: MeshKind) -> usize {
        parts.iter().filter(|part| part.mesh == mesh).count()
    }

    #[test]
    fn wall_reaches_for_its_neighbours() {
        let neighbours = [(1, 0), (0, -1)];
        let parts = objects(
            (0, 0),
            Structure::Wall.into(),
            0.0,
            |tile| neighbours.contains(&tile),
            |_| None,
        );
        assert_eq!(count(&parts, MeshKind::WallPost), 1);
        let directions: Vec<Vec3> = parts
            .iter()
            .filter(|part| part.mesh == MeshKind::WallArm)
            .map(|part| part.transform.transform_vector3(Vec3::Z))
            .collect();
        assert_eq!(directions.len(), 2);
        assert!(directions[0].abs_diff_eq(Vec3::X, 1e-5));
        assert!(directions[1].abs_diff_eq(Vec3::NEG_Z, 1e-5));
    }

    #[test]
    fn door_follows_the_wall() {
        let across = |wall: TilePos| {
            objects(
                (0, 0),
                Structure::Door.into(),
                0.0,
                |tile| tile == wall,
                |_| None,
            )[0]
            .transform
            .transform_vector3(Vec3::X)
            .abs()
        };
        assert!(across((1, 0)).abs_diff_eq(Vec3::X, 1e-5));
        assert!(across((0, 1)).abs_diff_eq(Vec3::Z, 1e-5));
    }

    /// Стена идёт вдоль X, пол только с одной стороны: застилаем две четверти.
    #[test]
    fn floor_goes_under_the_wall_only_inside() {
        let parts = objects(
            (0, 0),
            Structure::Wall.into(),
            0.0,
            |(_, z)| z == 0,
            |(_, z)| (z == 1).then_some(Material::Wood),
        );
        assert_eq!(count(&parts, MeshKind::FloorQuarter), 2);
        let inside = |part: &&Object| part.transform.w_axis.z > tile_center(0, 0).z;
        let quarters = parts.iter().filter(|p| p.mesh == MeshKind::FloorQuarter);
        assert_eq!(quarters.filter(inside).count(), 2);
    }
}
