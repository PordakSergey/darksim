//! Рубка: удары, падение дерева и что от него остаётся.

use std::f32::consts::FRAC_PI_2;

use glam::{Mat4, Quat, Vec3};

use serde::{Deserialize, Serialize};

use super::Job;
use crate::world::{
    area::TilePos,
    items::Item,
    scene::{Object, Scene, Selection},
    settlers::{BLOW_PERIOD, Settler},
    sounds::Sound,
};

/// Сколько дерево падает и сколько потом лежит, секунды.
const FALL_TIME: f32 = 1.3;
const REST_TIME: f32 = 0.5;

/// На каком расстоянии от ствола удобно рубить, метры.
const AXE_REACH: f32 = 0.62;

/// Срубленное дерево, которое ещё падает.
#[derive(Serialize, Deserialize)]
pub struct FallingTree {
    object: Object,
    tile: TilePos,
    /// Куда падает: единичный вектор вдоль земли.
    direction: Vec3,
    age: f32,
}

impl FallingTree {
    pub(super) fn shift(&mut self, shift: Mat4) {
        self.object.transform = shift * self.object.transform;
    }
}

impl Scene {
    pub(super) fn chop(&mut self, settler: &mut Settler, tile: TilePos, dt: f32) {
        if settler.is_walking() {
            return;
        }
        let Some(&id) = self.work.trees.get(&tile) else {
            settler.stop_job();
            return;
        };
        let object = self.objects[&id];
        let config = self.config.clone();
        let trunk = object.transform.w_axis.truncate();
        // Дорогу могли перекрыть, пока шёл: тогда он стоит далеко от дерева.
        // В клетку дерева он при этом заступать может: ствол тоньше клетки.
        if !settler.is_beside(tile) && settler.tile() != tile {
            settler.stop_job();
            return;
        }
        if !settler.swing_at(trunk, AXE_REACH, dt, &config.settlers) {
            return; // ещё подходит или поворачивается
        }

        let progress = self.work.progress.entry(tile).or_default();
        *progress += dt;
        if *progress >= config.work.tree(object.mesh).seconds {
            self.fell(tile, settler.place());
            settler.stop_job();
        }
    }

    /// Дерево срублено: превращается в падающее.
    fn fell(&mut self, tile: TilePos, settler: Vec3) {
        self.work.marked.remove(&tile);
        self.work.progress.remove(&tile);
        let Some(id) = self.work.trees.remove(&tile) else {
            return;
        };
        if self.selection == Some(Selection::Object(id)) {
            self.selection = None;
        }
        if let Some(object) = self.objects.remove(&id) {
            // Падает в сторону от того, кто рубил.
            let root = object.transform.w_axis.truncate();
            self.sound(Sound::TreeFall, root);
            let away = root - settler;
            self.work.falling.push(FallingTree {
                object,
                tile,
                direction: away.with_y(0.0).normalize_or(Vec3::X),
                age: 0.0,
            });
        }
    }

    /// Двигает падающие деревья. Упавшие превращает в брёвна.
    pub(in crate::world) fn update_falling(&mut self, dt: f32) {
        let mut landed = Vec::new();
        for tree in &mut self.work.falling {
            let was_falling = tree.age < FALL_TIME;
            tree.age += dt;
            if was_falling && tree.age >= FALL_TIME {
                landed.push(tree.object.transform.w_axis.truncate());
            }
        }
        for place in landed {
            self.sound(Sound::TreeThud, place);
        }
        let finished = |tree: &mut FallingTree| tree.age >= FALL_TIME + REST_TIME;
        let fallen: Vec<FallingTree> = self.work.falling.extract_if(.., finished).collect();
        for tree in fallen {
            let logs = self.config.work.tree(tree.object.mesh).logs;
            self.drop_items(tree.tile, Item::Logs, logs);
        }
    }

    pub(in crate::world) fn falling_objects(&self) -> impl Iterator<Item = Object> {
        self.work.falling.iter().map(FallingTree::current)
    }

    /// Дрожь дерева, которое сейчас рубят: сильная в момент удара, затем
    /// быстро затухает.
    pub(in crate::world) fn tree_shake(&self, tile: TilePos) -> Mat4 {
        let is_chopped = self
            .settlers
            .iter()
            .any(|settler| settler.job() == Some(Job::Chop(tile)) && settler.is_swinging());
        let Some(progress) = self.work.progress.get(&tile).filter(|_| is_chopped) else {
            return Mat4::IDENTITY;
        };
        let since_blow = progress % BLOW_PERIOD;
        let angle = 0.035 * (-since_blow * 7.0).exp() * (since_blow * 38.0).sin();
        Mat4::from_rotation_z(angle)
    }
}

impl FallingTree {
    fn current(&self) -> Object {
        // Сначала медленно, потом всё быстрее, как падают настоящие деревья.
        let t = (self.age / FALL_TIME).min(1.0);
        let angle = FRAC_PI_2 * 0.97 * t * t * t;
        let axis = Vec3::Y.cross(self.direction);
        let root = self.object.transform.w_axis.truncate();
        let turn = Mat4::from_translation(root)
            * Mat4::from_quat(Quat::from_axis_angle(axis, angle))
            * Mat4::from_translation(-root);
        Object {
            transform: turn * self.object.transform,
            selectable: false,
            ..self.object
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::MeshKind;

    #[test]
    fn tree_falls_away_and_stays_on_its_root() {
        let root = Vec3::new(3.0, 0.3, -2.0);
        let mut tree = FallingTree {
            object: Object {
                mesh: MeshKind::Spruce,
                transform: Mat4::from_translation(root),
                color: Vec3::ONE,
                selectable: true,
                lit: false,
            },
            tile: (0, 0),
            direction: Vec3::X,
            age: 0.0,
        };
        let top = |tree: &FallingTree| tree.current().transform.transform_point3(Vec3::Y * 2.0);
        assert!(top(&tree).abs_diff_eq(root + Vec3::Y * 2.0, 1e-5));
        tree.age = FALL_TIME;
        let fallen = top(&tree) - root;
        assert!(fallen.x > 1.9 && fallen.y.abs() < 0.2, "{fallen}");
        let current = tree.current().transform.w_axis.truncate();
        assert!(current.abs_diff_eq(root, 1e-4));
    }
}
