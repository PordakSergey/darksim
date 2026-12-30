//! Что рендер может упростить ради скорости. Значения выбирает игрок
//! (`src/app/graphics.rs`), рендер о названиях «низкое» и «высокое» не знает.

use ash::vk;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Quality {
    /// Сторона карты теней в пикселях. `None`: теней от солнца нет.
    pub shadow_size: Option<u32>,
    /// Рисовать лишь половину карточек с листьями.
    pub sparse_foliage: bool,
    /// Какую долю травы рисовать: 0 никакой, 1 всю.
    pub grass: f32,
    /// Отражать ли в воде берег. Небо отражается всегда.
    pub reflections: bool,
    /// Сглаживать «лесенки» на краях.
    pub smoothing: bool,
    /// Рисовать туман у земли.
    pub mist: bool,
    /// Во сколько раз картинка мира меньше окна, от 0 до 1. Текст всегда чёткий.
    pub scale: f32,
}

impl Quality {
    pub const BEST: Self = Self {
        shadow_size: Some(4096),
        sparse_foliage: false,
        grass: 1.0,
        reflections: true,
        smoothing: true,
        mist: true,
        scale: 1.0,
    };

    /// Размер картинки мира для окна такого размера.
    pub fn scaled(&self, window: vk::Extent2D) -> vk::Extent2D {
        let scaled = |size: u32| ((size as f32 * self.scale).round() as u32).max(1);
        vk::Extent2D {
            width: scaled(window.width),
            height: scaled(window.height),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picture_shrinks_but_never_disappears() {
        let half = Quality {
            scale: 0.5,
            ..Quality::BEST
        };
        let size = |quality: Quality, width, height| {
            let extent = quality.scaled(vk::Extent2D { width, height });
            (extent.width, extent.height)
        };
        assert_eq!(size(Quality::BEST, 1281, 720), (1281, 720));
        assert_eq!(size(half, 1280, 720), (640, 360));
        assert_eq!(size(half, 1, 1), (1, 1));
    }
}
