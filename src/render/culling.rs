//! Отбор: что попадёт в кадр. Остальное видеокарте не отправляем.
//!
//! Проверяется не сам объект, а шар вокруг него: это быстро, а ошибиться можно
//! только в безопасную сторону и нарисовать лишнее.

use glam::{Mat4, Vec3, Vec4};

/// Шар, внутри которого целиком помещается то, что рисуем.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Sphere {
    pub center: Vec3,
    pub radius: f32,
}

impl Sphere {
    /// Шар вокруг точек. Для пустого списка это точка в нуле.
    pub fn around(points: impl Iterator<Item = Vec3> + Clone) -> Self {
        let bounds = points.clone().fold(None, |bounds, point| {
            let (min, max) = bounds.unwrap_or((point, point));
            Some((point.min(min), point.max(max)))
        });
        let center = bounds.map_or(Vec3::ZERO, |(min, max)| (min + max) / 2.0);
        let radius = points.map(|point| point.distance(center));
        Self {
            center,
            radius: radius.fold(0.0, f32::max),
        }
    }

    /// Тот же шар после перемещения, поворота и растяжения.
    pub fn moved(self, transform: Mat4) -> Self {
        let scale = [transform.x_axis, transform.y_axis, transform.z_axis]
            .map(|axis| axis.truncate().length())
            .into_iter()
            .fold(0.0, f32::max);
        Self {
            center: transform.transform_point3(self.center),
            radius: self.radius * scale,
        }
    }
}

/// То, что видно камере: пространство между шестью плоскостями.
pub struct Frustum {
    /// Точка внутри, если для каждой плоскости `xyz · точка + w >= 0`.
    planes: [Vec4; 6],
}

impl Frustum {
    /// Плоскости прямо записаны в матрице камеры: точка на экране, если после
    /// умножения x и y лежат от -w до w, а z от 0 до w.
    pub fn new(view_projection: Mat4) -> Self {
        let [x, y, z, w] = [0, 1, 2, 3].map(|number| view_projection.row(number));
        let planes = [w + x, w - x, w + y, w - y, z, w - z];
        Self {
            planes: planes.map(|plane| plane / plane.truncate().length()),
        }
    }

    /// Задевает ли пространство камеры шар, который проехал от `from` до `to`.
    fn touches(&self, from: Vec3, to: Vec3, radius: f32) -> bool {
        self.planes.iter().all(|plane| {
            let distance = |point: Vec3| plane.dot(point.extend(1.0));
            distance(from).max(distance(to)) >= -radius
        })
    }
}

/// Один взгляд на мир: у теней, отражения и самого экрана они разные.
#[expect(clippy::large_enum_variant, reason = "их всего три на кадр")]
pub enum View {
    Camera(Frustum),
    /// Карта теней. Дерево за краем экрана тоже нужно, если его тень видна.
    Sun {
        /// Что помещается в карту теней.
        map: Frustum,
        /// Откуда на тени смотрят: сама камера и её отражение.
        eyes: [Frustum; 2],
        to_sun: Vec3,
    },
}

impl View {
    pub fn sees(&self, Sphere { center, radius }: Sphere) -> bool {
        match self {
            Self::Camera(frustum) => frustum.touches(center, center, radius),
            Self::Sun { map, eyes, to_sun } => {
                // Тень тянется от объекта вниз, пока не дойдёт до воды.
                let height = (center.y + radius).max(0.0);
                let end = center - *to_sun * (height / to_sun.y.max(0.05));
                map.touches(center, center, radius)
                    && eyes.iter().any(|eye| eye.touches(center, end, radius))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::Camera;

    const RADIUS: f32 = 1.0;

    fn camera() -> Camera {
        let mut camera = Camera::new();
        camera.look_at(Vec3::new(100.0, 0.0, 100.0));
        camera
    }

    fn ball(x: f32, z: f32) -> Sphere {
        Sphere {
            center: Vec3::new(x, 0.5, z),
            radius: RADIUS,
        }
    }

    /// Всё, что проекция ставит на экран, должно пройти отбор.
    #[test]
    fn nothing_on_the_screen_is_lost() {
        let matrix = camera().view_projection(1.6);
        let view = View::Camera(Frustum::new(matrix));
        let (mut seen, mut hidden) = (0, 0);
        for index in 0..200 * 200 {
            let ball = ball((index % 200) as f32, (index / 200) as f32);
            let on_screen = matrix.project_point3(ball.center);
            let in_front = (matrix * ball.center.extend(1.0)).w > 0.0;
            if in_front && on_screen.truncate().abs().max_element() <= 1.0 {
                assert!(view.sees(ball), "{ball:?}");
                seen += 1;
            } else if !view.sees(ball) {
                hidden += 1;
            }
        }
        assert!(seen > 1000 && hidden > 20_000, "{seen} {hidden}");
    }

    #[test]
    fn touching_the_edge_is_enough() {
        let view = View::Camera(Frustum::new(Mat4::IDENTITY));
        let at = |x, radius| Sphere {
            center: Vec3::new(x, 0.0, 0.5),
            radius,
        };
        assert!(view.sees(at(1.5, 0.6)) && !view.sees(at(1.5, 0.4)));
    }

    #[test]
    fn long_shadows_come_from_outside_the_screen() {
        let matrix = camera().view_projection(1.6);
        // Солнце низко справа: тени тянутся влево.
        let to_sun = Vec3::new(1.0, 0.2, 0.0).normalize();
        let whole = || Frustum::new(Mat4::from_scale(Vec3::splat(1e-3)));
        let sun = View::Sun {
            map: whole(),
            eyes: [Frustum::new(matrix), Frustum::new(matrix)],
            to_sun,
        };
        let eye = View::Camera(Frustum::new(matrix));
        let edge = (100..300).find(|&x| !eye.sees(ball(x as f32, 100.0)));
        let edge = edge.unwrap() as f32;
        assert!(sun.sees(ball(edge + 3.0, 100.0)), "тень видна");
        assert!(!sun.sees(ball(edge + 40.0, 100.0)), "тень не дотянется");
        let left = 200.0 - edge;
        assert!(!sun.sees(ball(left - 5.0, 100.0)), "тень уходит прочь");
    }

    #[test]
    fn sphere_holds_all_points_and_moves_with_them() {
        let points = [Vec3::ZERO, Vec3::new(0.0, 4.0, 0.0), Vec3::X];
        let sphere = Sphere::around(points.into_iter());
        let transform =
            Mat4::from_translation(Vec3::ONE * 7.0) * Mat4::from_scale(Vec3::splat(2.0));
        let moved = sphere.moved(transform);
        for point in points {
            assert!(point.distance(sphere.center) <= sphere.radius + 1e-5);
            let point = transform.transform_point3(point);
            assert!(point.distance(moved.center) <= moved.radius + 1e-5);
        }
    }
}
