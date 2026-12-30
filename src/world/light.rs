//! Местные источники света. Солнце и луна в `sky.rs`.

use glam::Vec3;

use super::{
    fires::{flicker, sway},
    scene::{MeshKind, Object},
};

/// Точечный свет: светит во все стороны и гаснет на расстоянии `radius`.
/// Стены его задерживают, окна частично пропускают.
#[derive(Clone, Copy, Debug)]
pub struct Light {
    pub position: Vec3,
    pub radius: f32,
    /// RGB, может быть больше 1.
    pub color: Vec3,
}

impl Light {
    /// Свет, который излучает объект, если он магический.
    pub fn of(object: &Object) -> Option<Self> {
        match object.mesh {
            MeshKind::CursedTree => Some(Self {
                // Чуть выше кристаллов у корней.
                position: object.transform.transform_point3(Vec3::Y * 0.7),
                radius: 4.0,
                color: Vec3::new(1.5, 1.4, 5.0),
            }),
            _ => None,
        }
    }

    /// Живой огонь: яркость и место чуть меняются.
    pub fn flickering(self, seconds: f32, seed: f32) -> Self {
        Self {
            position: self.position + sway(seconds, seed),
            color: self.color * flicker(seconds, seed),
            ..self
        }
    }

    /// Горящий очаг в точке `base`: ярче факела и светит дальше.
    pub fn hearth(base: Vec3, darkness: f32) -> Self {
        Self {
            position: base + Vec3::Y * 0.7,
            radius: 8.0,
            color: Vec3::new(4.6, 1.75, 0.45) * (0.35 + 0.65 * darkness),
        }
    }

    /// Факел, стоящий в точке `base`. `darkness`: 0 днём, 1 ночью и под крышей. Горит он
    /// всегда, но глаз привыкает к солнцу, и днём огонь почти не заметен.
    pub fn torch(base: Vec3, darkness: f32) -> Self {
        Self {
            position: base + Vec3::Y * 0.9,
            radius: 6.5,
            color: Vec3::new(3.4, 1.45, 0.42) * (0.25 + 0.75 * darkness),
        }
    }
}
