//! Падающий снег: хлопья вокруг того места, куда смотрит камера.

use glam::{Mat4, Vec2, Vec3};

use crate::world::{
    map::to_tile_space,
    random::random,
    scene::{MeshKind, Object, Scene},
};

/// Сколько хлопьев в самый сильный снегопад.
const FLAKES: f32 = 5000.0;
/// Метры в секунду вниз и в сторону.
const FALL: Vec3 = Vec3::new(0.55, -1.3, 0.25);
/// Высота, с которой летит снег, в долях ширины области.
const TALL: f32 = 0.45;

impl Scene {
    /// Хлопья для рисования. `center` и `eye`: куда и откуда смотрит камера. Места зависят только от времени, помнить их не нужно.
    pub fn snowflakes(&self, center: Vec3, eye: Vec3) -> Vec<Object> {
        let distance = eye.distance(center);
        let count = (FLAKES * self.snow.falling) as usize;
        // Издалека область шире, а хлопья крупнее. Размер меняется вдвое, а не
        // плавно: иначе при каждом повороте колеса снег прыгал бы.
        let zoom = (distance / 12.0).max(1.0).log2().ceil().exp2();
        let size = Vec3::new(24.0, 24.0 * TALL, 24.0) * zoom;
        let seconds = self.wind.seconds();
        (0..count)
            .filter_map(|number| {
                let chance = |salt| random(77, number, 0, salt);
                let speed = 0.75 + 0.5 * chance(3);
                let start = Vec3::new(chance(0), chance(1), chance(2)) * size;
                let sway = Vec2::from_angle(seconds * (0.8 + chance(4)) + chance(5) * 6.3) * 0.12;
                let moved = start + FALL * zoom.sqrt() * speed * seconds;
                let moved = moved + Vec3::new(sway.x, 0.0, sway.y);
                // Область едет за камерой, а сами хлопья на месте: вылетевшие
                // за край появляются с другой стороны.
                let corner = center.with_y(0.0) - Vec3::new(size.x, 0.0, size.z) / 2.0;
                let place = corner + (moved - corner).rem_euclid(size);
                // Хлопок у самой камеры закрыл бы пол-экрана.
                if place.distance(eye) < 0.4 * distance {
                    return None;
                }
                let tile = to_tile_space(place).floor();
                // Крыши не нарисованы, но в комнатах снег идти не должен.
                let is_indoors = self
                    .structures()
                    .room_at((tile.x as i32, tile.y as i32))
                    .is_some();
                (!is_indoors).then(|| Object {
                    mesh: MeshKind::Snowflake,
                    transform: Mat4::from_translation(place)
                        * Mat4::from_scale(Vec3::splat(zoom.sqrt() * (0.6 + 0.6 * chance(6)))),
                    color: Vec3::ONE,
                    selectable: false,
                    lit: false,
                })
            })
            .collect()
    }
}
