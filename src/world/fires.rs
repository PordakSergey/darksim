//! Огонь: где горит, какого размера и как мерцает его свет.

use glam::Vec3;

use super::{
    area::TilePos,
    map::tile_center,
    random::random,
    scene::Scene,
    structures::{Material, Structure},
};

/// Пламя очага или факела. Само пламя рисует `shaders/fire.frag`.
pub struct Fire {
    pub tile: TilePos,
    /// Очаг, а не факел: от него идёт дым.
    pub is_hearth: bool,
    /// Середина основания.
    pub place: Vec3,
    pub radius: f32,
    pub height: f32,
    /// От 0 до 1. Когда дрова догорают, огонь оседает.
    pub power: f32,
    /// Своё у каждого огня, чтобы они не горели в такт.
    pub seed: f32,
    pub is_outdoors: bool,
}

/// С какого запаса дров очаг горит в полную силу, брёвна.
const FULL_FIRE: f32 = 2.0;

/// Случайное число от 0 до 1, своё у огня в каждой клетке.
pub fn seed((x, z): TilePos) -> f32 {
    random(91, x.unsigned_abs() as usize, z.unsigned_abs() as usize, 0)
}

/// Как меняется яркость огня: около 1. Складываем волны с некратными
/// периодами, поэтому мерцание не повторяется.
pub fn flicker(seconds: f32, seed: f32) -> f32 {
    let wave = |speed: f32, shift: f32| (seconds * speed + seed * shift).sin();
    1.0 + 0.09 * wave(2.3, 31.0)
        + 0.07 * wave(9.1, 57.0)
        + 0.05 * wave(14.7, 83.0)
        + 0.04 * wave(23.9, 11.0)
}

/// Насколько сместился источник света: языки пляшут, и тени чуть дрожат.
pub fn sway(seconds: f32, seed: f32) -> Vec3 {
    let wave = |speed: f32, shift: f32| (seconds * speed + seed * shift).sin();
    Vec3::new(
        wave(6.1, 41.0) + wave(10.3, 7.0),
        0.8 * wave(8.7, 23.0),
        wave(7.3, 67.0) + wave(11.9, 3.0),
    ) * 0.022
}

impl Scene {
    pub fn fires(&self) -> impl Iterator<Item = Fire> {
        self.structures().iter().filter_map(|(tile, design)| {
            let (x, z) = tile;
            // Размеры и высоты как у моделей в `assets/blender/structures.py`.
            let (lift, radius, height, power) = match (design.structure, design.material) {
                (Structure::Hearth, material) if self.is_burning(tile) => {
                    let lift = match material {
                        Material::Wood => 0.05,
                        Material::Stone => 0.17,
                    };
                    let power = (self.hearths().fuel(tile) / FULL_FIRE).clamp(0.35, 1.0);
                    (lift, 0.36, 1.15, power)
                }
                (Structure::Torch, _) => (0.74, 0.125, 0.52, 1.0),
                // Ниже обычного: над ним крыша.
                (Structure::WallTorch, _) => (0.75, 0.115, 0.44, 1.0),
                _ => return None,
            };
            let ground = tile_center(x, z).with_y(self.tile_height(tile))
                + self.structures().flame_shift(tile, design);
            Some(Fire {
                tile,
                is_hearth: design.structure == Structure::Hearth,
                place: ground + Vec3::Y * lift,
                radius,
                height,
                power,
                seed: seed(tile),
                is_outdoors: self.structures().roof(tile).is_none(),
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{Plan, construction::winter_meadow};

    #[test]
    fn only_burning_hearths_and_torches_have_flames() {
        let mut scene = winter_meadow();
        let hearth = (50, 50);
        scene.build_now(Plan::single(Structure::Hearth, hearth));
        scene.build_now(Plan::single(Structure::Torch, (55, 50)));
        assert_eq!(scene.fires().count(), 1, "очаг без дров");
        scene.hearths.refuel(hearth, 1);
        let power = |scene: &Scene| {
            let mut fires = scene.fires();
            fires.find(|fire| fire.radius > 0.2).unwrap().power
        };
        let low = power(&scene);
        scene.hearths.refuel(hearth, 6);
        assert!(power(&scene) > low, "с дровами горит сильнее");
        assert_eq!(scene.fires().count(), 2);
    }

    #[test]
    fn light_flickers_but_never_jumps() {
        let mut previous = flicker(0.0, 0.3);
        let (mut low, mut high) = (previous, previous);
        for step in 1..6000 {
            let now = flicker(step as f32 / 60.0, 0.3);
            assert!((now - previous).abs() < 0.06, "{previous} {now}");
            (low, high) = (low.min(now), high.max(now));
            previous = now;
        }
        assert!(
            low > 0.7 && low < 0.9 && high < 1.3 && high > 1.1,
            "{low} {high}"
        );
        assert!(sway(12.3, 0.7).length() < 0.1);
    }
}
