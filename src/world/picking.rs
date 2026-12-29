//! Выбор объектов: в какой из них попадает луч из-под курсора.

use glam::{Mat4, Vec3};

/// Ровный (не повёрнутый) прямоугольный блок между двумя углами.
/// Aabb: axis-aligned bounding box, «короб вдоль осей».
#[derive(Clone, Copy, Debug)]
pub struct Aabb {
    pub min: Vec3,
    pub max: Vec3,
}

/// Точки луча: `origin + direction * t`, где t >= 0.
/// Длина `direction` может быть любой.
#[derive(Clone, Copy, Debug)]
pub struct Ray {
    pub origin: Vec3,
    pub direction: Vec3,
}

impl Ray {
    /// Пересечение с блоком, к которому применили `transform`.
    /// Возвращает `t` точки входа или `None`, если луч прошёл мимо.
    pub fn hit_box(&self, bounds: Aabb, transform: Mat4) -> Option<f32> {
        // Блок может быть повёрнут и растянут. Проще перевести луч в координаты
        // блока, где тот снова ровный. Значение t при этом не меняется.
        let to_local = transform.inverse();
        let origin = to_local.transform_point3(self.origin);
        let direction = to_local.transform_vector3(self.direction);
        Ray { origin, direction }.hit_aabb(bounds)
    }

    /// Пересечение с ровным блоком.
    pub fn hit_aabb(&self, bounds: Aabb) -> Option<f32> {
        // Блок: пересечение трёх «слоёв», по одному на ось. Для каждого находим,
        // когда луч в него входит и выходит. Луч внутри блока, пока он внутри
        // всех трёх. Если луч идёт вдоль слоя, деление
        // на ноль даст бесконечность, и сравнения ниже всё равно сработают.
        let a = (bounds.min - self.origin) / self.direction;
        let b = (bounds.max - self.origin) / self.direction;
        let enter = a.min(b).max_element();
        let exit = a.max(b).min_element();

        (enter <= exit && exit >= 0.0).then_some(enter.max(0.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CUBE: Aabb = Aabb {
        min: Vec3::splat(-0.5),
        max: Vec3::splat(0.5),
    };

    fn ray(origin: Vec3, direction: Vec3) -> Ray {
        Ray { origin, direction }
    }

    #[test]
    fn hits_and_misses() {
        let down = ray(Vec3::new(0.2, 10.0, 0.1), Vec3::NEG_Y);
        assert_eq!(down.hit_box(CUBE, Mat4::IDENTITY), Some(9.5));

        let aside = ray(Vec3::new(2.0, 10.0, 0.0), Vec3::NEG_Y);
        assert_eq!(aside.hit_box(CUBE, Mat4::IDENTITY), None);

        let behind = ray(Vec3::new(0.0, 10.0, 0.0), Vec3::Y);
        assert_eq!(behind.hit_box(CUBE, Mat4::IDENTITY), None);
    }

    #[test]
    fn respects_position_scale_and_rotation() {
        let down = ray(Vec3::new(5.0, 10.0, 0.0), Vec3::NEG_Y);
        let tall = Mat4::from_translation(Vec3::new(5.0, 2.0, 0.0))
            * Mat4::from_scale(Vec3::new(1.0, 4.0, 1.0));
        assert!((down.hit_box(CUBE, tall).unwrap() - 6.0).abs() < 1e-5);

        // Угол повёрнутого на 45° куба выступает дальше, чем сторона ровного.
        let corner = ray(Vec3::new(0.65, 10.0, 0.0), Vec3::NEG_Y);
        assert!(corner.hit_box(CUBE, Mat4::IDENTITY).is_none());
        assert!(
            corner
                .hit_box(CUBE, Mat4::from_rotation_y(45.0_f32.to_radians()))
                .is_some()
        );
    }
}
