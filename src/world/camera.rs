//! Камера сверху, как в стратегиях.
//!
//! Камера смотрит на точку на земле (`target`) и «висит» от неё на расстоянии
//! `distance`. WASD двигает точку, колесо меняет расстояние, а поворот
//! вращает камеру вокруг точки.
//!
//! Координаты: X вправо, Y вверх, при yaw = 0 камера смотрит в сторону -Z.

use std::f32::consts::TAU;

use glam::{
    Mat4, Vec2, Vec3,
    camera::rh::{proj::directx::perspective, view::look_to_mat4},
};

use serde::{Deserialize, Serialize};

use super::picking::Ray;

const FOV_Y: f32 = 50.0_f32.to_radians();
/// Ближе этой доли расстояния до цели ничего не рисуем. От ближней границы
/// зависит точность глубины вдали: будь она всегда в 10 см, с высоты песок и
/// вода у берега спорили бы, кто выше, и кромка мерцала бы.
const NEAR_SHARE: f32 = 0.02;
/// Хватает и на самую большую карту.
const FAR: f32 = 900.0;

/// Наклон вниз. Меньше 90°: у взгляда строго вниз нет направления «вверх»,
/// и матрица вида перестала бы существовать.
const MIN_TILT: f32 = 20.0_f32.to_radians();
const MAX_TILT: f32 = 85.0_f32.to_radians();
const MIN_DISTANCE: f32 = 6.0;

/// Скорость в долях расстояния: издалека камера движется быстрее,
/// и на экране скорость выглядит одинаковой.
const PAN_SPEED: f32 = 0.9;
/// Во сколько раз меняется расстояние за один щелчок колеса.
const ZOOM_STEP: f32 = 0.88;
/// Радианы на единицу движения мыши.
const MOUSE_SENSITIVITY: f32 = 0.004;

#[derive(Serialize, Deserialize)]
pub struct Camera {
    /// Точка на земле, на которую смотрит камера.
    target: Vec3,
    /// Поворот вокруг вертикальной оси, радианы.
    yaw: f32,
    /// Наклон вниз от горизонта, радианы.
    tilt: f32,
    distance: f32,
}

impl Camera {
    /// Дальше этого камера не отъезжает: остров как раз помещается на экран.
    /// `map_length`: длина стороны карты, метры.
    pub fn max_distance(map_length: f32) -> f32 {
        40.0 + 0.94 * map_length
    }

    pub fn new() -> Self {
        Self {
            target: Vec3::ZERO,
            yaw: 0.0,
            tilt: 55.0_f32.to_radians(),
            distance: 60.0,
        }
    }

    /// Вид на остров издалека и более полого, чем в игре: для главного меню.
    pub fn overview(target: Vec3) -> Self {
        let mut camera = Self {
            tilt: 32.0_f32.to_radians(),
            distance: 34.0,
            ..Self::new()
        };
        camera.look_at(target);
        camera
    }

    /// Поворачивает камеру вокруг `target` на угол в радианах.
    pub fn turn(&mut self, angle: f32) {
        self.yaw = (self.yaw + angle) % TAU;
    }

    /// Точка на земле, на которую смотрит камера.
    pub fn target(&self) -> Vec3 {
        self.target
    }

    /// Расстояние от камеры до `target`.
    pub fn distance(&self) -> f32 {
        self.distance
    }

    fn forward(&self) -> Vec3 {
        let (yaw_sin, yaw_cos) = self.yaw.sin_cos();
        let (tilt_sin, tilt_cos) = self.tilt.sin_cos();
        Vec3::new(yaw_sin * tilt_cos, -tilt_sin, -yaw_cos * tilt_cos)
    }

    pub fn right(&self) -> Vec3 {
        let (sin, cos) = self.yaw.sin_cos();
        Vec3::new(cos, 0.0, sin)
    }

    pub fn position(&self) -> Vec3 {
        self.target - self.forward() * self.distance
    }

    /// Мир сдвинулся, и камера вместе с ним.
    pub fn shift(&mut self, by: Vec3) {
        self.target += by;
    }

    /// Наводит камеру на точку.
    pub fn look_at(&mut self, point: Vec3) {
        self.target = point.with_y(0.0);
    }

    /// Двигает камеру вдоль земли. `direction`: x вправо, y вперёд.
    /// `dt` (секунды с прошлого кадра) делает скорость независимой от FPS.
    pub fn pan(&mut self, direction: Vec2, dt: f32, map_length: f32) {
        let (sin, cos) = self.yaw.sin_cos();
        let forward = Vec3::new(sin, 0.0, -cos);
        // Нормализация: иначе по диагонали камера двигалась бы быстрее.
        let movement = (self.right() * direction.x + forward * direction.y).normalize_or_zero();
        self.target += movement * self.distance * PAN_SPEED * dt;

        // Не даём улететь за край карты.
        let edge = Vec3::new(map_length, 0.0, map_length);
        self.target = self.target.clamp(Vec3::ZERO, edge);
    }

    /// Поворачивает камеру вокруг точки на земле (y мыши растёт вниз).
    pub fn rotate(&mut self, mouse_delta: Vec2) {
        self.yaw += mouse_delta.x * MOUSE_SENSITIVITY;
        self.tilt = (self.tilt + mouse_delta.y * MOUSE_SENSITIVITY).clamp(MIN_TILT, MAX_TILT);
    }

    /// Приближает (`steps` > 0) или отдаляет камеру.
    pub fn zoom(&mut self, steps: f32, map_length: f32) {
        let furthest = Self::max_distance(map_length);
        self.distance = (self.distance * ZOOM_STEP.powf(steps)).clamp(MIN_DISTANCE, furthest);
    }

    /// Матрица, переводящая точку мира в координаты экрана.
    /// Читается справа налево: сначала вид (view), потом перспектива.
    pub fn view_projection(&self, aspect: f32) -> Mat4 {
        let view = look_to_mat4(self.position(), self.forward(), Vec3::Y);
        // Вариант «directx»: Y вверх, глубина 0..1. Глубина у Vulkan такая же,
        // а ось Y переворачивает рендер (см. viewport в render/mod.rs).
        perspective(FOV_Y, aspect, self.distance * NEAR_SHARE, FAR) * view
    }

    /// Луч из камеры через точку экрана: действие, обратное `view_projection`.
    /// `screen`: x от -1 (слева) до 1 (справа), y от -1 (снизу) до 1 (сверху).
    pub fn ray(&self, screen: Vec2, aspect: f32) -> Ray {
        let forward = self.forward();
        let right = self.right();
        let up = right.cross(forward);
        // Половина высоты экрана, если поставить его на расстоянии 1 от камеры.
        let half_height = (FOV_Y / 2.0).tan();
        Ray {
            origin: self.position(),
            direction: forward
                + right * (screen.x * half_height * aspect)
                + up * (screen.y * half_height),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ASPECT: f32 = 16.0 / 9.0;
    const LENGTH: f32 = 192.0;
    const MIDDLE: Vec3 = Vec3::new(96.0, 0.0, 96.0);

    fn in_the_middle() -> Camera {
        let mut camera = Camera::new();
        camera.look_at(MIDDLE);
        camera
    }

    #[test]
    fn looks_down_at_target() {
        let camera = in_the_middle();
        assert!(camera.position().y > 0.0);
        let center = camera.view_projection(ASPECT).project_point3(camera.target);
        assert!(center.truncate().length() < 1e-4);
        assert!((0.0..1.0).contains(&center.z));
    }

    #[test]
    fn pan_follows_yaw_and_stays_on_the_ground() {
        let mut camera = in_the_middle();
        camera.pan(Vec2::Y, 0.1, LENGTH);
        assert!(camera.target.z < MIDDLE.z && (camera.target.x - MIDDLE.x).abs() < 1e-5);

        // После поворота на 90° вправо «вперёд» означает +X.
        let mut camera = in_the_middle();
        camera.yaw = 90.0_f32.to_radians();
        camera.pan(Vec2::Y, 0.1, LENGTH);
        assert!(camera.target.x > MIDDLE.x && (camera.target.z - MIDDLE.z).abs() < 1e-5);

        camera.pan(Vec2::Y, 1000.0, LENGTH);
        assert_eq!(camera.target.x, LENGTH);
        assert_eq!(camera.target.y, 0.0);
    }

    #[test]
    fn diagonal_is_not_faster() {
        let (mut straight, mut diagonal) = (in_the_middle(), in_the_middle());
        straight.pan(Vec2::X, 0.1, LENGTH);
        diagonal.pan(Vec2::ONE, 0.1, LENGTH);
        assert!((straight.target.distance(MIDDLE) - diagonal.target.distance(MIDDLE)).abs() < 1e-4);
    }

    #[test]
    fn zoom_and_tilt_are_limited() {
        let mut camera = in_the_middle();
        let start = camera.distance;
        camera.zoom(1.0, LENGTH);
        assert!(camera.distance < start);
        for (steps, limit) in [
            (1000.0, MIN_DISTANCE),
            (-1000.0, Camera::max_distance(LENGTH)),
        ] {
            camera.zoom(steps, LENGTH);
            assert_eq!(camera.distance, limit);
        }
        for (mouse_y, limit) in [(1e6, MAX_TILT), (-1e6, MIN_TILT)] {
            camera.rotate(Vec2::new(0.0, mouse_y));
            assert_eq!(camera.tilt, limit);
            assert!(camera.view_projection(ASPECT).is_finite());
        }
    }

    /// Луч должен проходить через ту точку, которую мы видим под курсором.
    #[test]
    fn ray_matches_projection() {
        let mut camera = in_the_middle();
        camera.rotate(Vec2::new(300.0, -70.0));
        camera.pan(Vec2::new(1.0, 0.5), 0.2, LENGTH);
        for point in [
            MIDDLE + Vec3::new(3.0, 1.0, -4.0),
            MIDDLE + Vec3::new(-8.0, 0.0, 5.0),
            MIDDLE + Vec3::new(10.0, 2.0, 9.0),
        ] {
            let screen = camera.view_projection(ASPECT).project_point3(point);
            let ray = camera.ray(screen.truncate(), ASPECT);
            let to_point = (point - ray.origin).normalize();
            assert!(ray.direction.normalize().abs_diff_eq(to_point, 1e-4));
        }
    }
}
