//! Главное меню: что показывать за ним и что делать с миром, который там виден.
//! Сами пункты в `menu.rs`.

use crate::world::{Camera, Scene};

/// Есть, пока открыто главное меню. Мир за ним стоит на паузе.
pub struct Title {
    /// Своя камера: та, с которой играли, останется на месте.
    pub camera: Camera,
    /// В этот мир уже играли, терять его нельзя. Иначе он создан только что,
    /// и новую игру можно начать прямо в нём.
    pub is_played: bool,
}

impl Title {
    pub fn new(scene: &Scene, camera: &Camera, is_played: bool) -> Self {
        let settler = scene.settlers.first();
        let target = settler.map_or(camera.target(), |settler| settler.place());
        Self {
            camera: Camera::overview(target),
            is_played,
        }
    }

    /// Камера медленно кружит над островом.
    pub fn advance(&mut self, dt: f32) {
        const TURN_SPEED: f32 = 0.035;
        self.camera.turn(TURN_SPEED * dt);
    }
}
