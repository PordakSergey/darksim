//! Факелы на стенах: на какой стене висят и когда падают.

use std::f32::consts::FRAC_PI_2;

use glam::{Quat, Vec3};

use super::{Design, Material, Structure, Structures, parts};
use crate::world::area::{SIDES, TilePos, offset};

/// Насколько огонь отстоит от середины клетки в сторону стены, как у модели
/// в `assets/blender/structures.py`.
const REACH: f32 = 0.60;

impl Structures {
    /// Из чего факел на стене перед этой клеткой.
    pub fn wall_torch(&self, tile: TilePos) -> Option<Material> {
        self.wall_torches.get(&tile).copied()
    }

    /// Есть ли рядом стена. Окно и дверь не годятся: факел закрыл бы проём.
    pub fn has_wall_beside(&self, tile: TilePos) -> bool {
        SIDES.iter().any(|&side| self.is_wall(offset(tile, side)))
    }

    /// Снимает факелы, которым больше не на чем висеть, и те, на чьём месте
    /// выросла стена. Возвращает, какие.
    pub fn take_loose_torches(&mut self) -> Vec<(TilePos, Design)> {
        let torches = self.wall_torches.iter();
        let loose: Vec<(TilePos, Design)> = torches
            .map(|(&tile, &material)| (tile, super::wall_torch_of(material)))
            .filter(|&(tile, _)| {
                let is_walled = self.standing(tile).is_some_and(Structure::is_barrier);
                is_walled || !self.has_wall_beside(tile)
            })
            .collect();
        for (tile, _) in &loose {
            self.wall_torches.remove(tile);
        }
        loose
    }

    /// Насколько огонь постройки сдвинут от середины клетки.
    pub fn flame_shift(&self, tile: TilePos, design: Design) -> Vec3 {
        if design.structure != Structure::WallTorch {
            return Vec3::ZERO;
        }
        let turns = parts::bed_turns(tile, |tile| self.is_wall(tile));
        Quat::from_rotation_y(turns as f32 * FRAC_PI_2) * Vec3::NEG_Z * REACH
    }

    /// Может ли факел перед клеткой `tile` висеть на стене `near`. Пока готовых
    /// стен рядом нет, примеряемся к задуманным.
    pub(super) fn holds_torch(
        &self,
        tile: TilePos,
        near: TilePos,
        planned: impl Fn(TilePos) -> bool,
    ) -> bool {
        self.is_wall(near) || (!self.has_wall_beside(tile) && planned(near))
    }

    fn is_wall(&self, tile: TilePos) -> bool {
        self.standing(tile) == Some(Structure::Wall)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Огонь горит там же, куда повёрнута модель, у стены с любой стороны.
    #[test]
    fn flame_burns_at_the_wall() {
        for side in SIDES {
            let mut structures = Structures::default();
            let tile = (10, 10);
            structures.set(offset(tile, side), Structure::Wall);
            let torch = Design::from(Structure::WallTorch);
            structures.set(tile, torch);
            let shift = structures.flame_shift(tile, torch);
            let wall = Vec3::new(side.0 as f32, 0.0, side.1 as f32);
            assert!(shift.abs_diff_eq(wall * REACH, 1e-5), "{side:?} {shift}");
            let model = structures.planned_objects(tile, torch, 0.0, |_| false)[0].transform;
            assert!(model.transform_vector3(Vec3::NEG_Z).abs_diff_eq(wall, 1e-5));
        }
    }
}
