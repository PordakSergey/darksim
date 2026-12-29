//! Промежуточные картинки размером с окно или меньше, если игрок понизил
//! чёткость. Пересоздаются при ресайзе.

use anyhow::Result;
use ash::vk;

use super::{
    context::Context,
    descriptors::{self, TEXTURE},
    image::{DEPTH_FORMAT, HDR_FORMAT, Image},
    post::PostProcess,
};

/// Сколько раз уменьшаем картинку для ореола. Больше: шире сияние.
const BLOOM_LEVELS: u32 = 6;

pub struct Targets {
    /// Сцена с яркостью больше 1. В четвёртом канале: сила свечения.
    pub hdr: Image,
    /// Для каждого пикселя расстояние до ближайшей нарисованной поверхности.
    /// Благодаря ей ближнее закрывает дальнее.
    pub depth: Image,
    /// Отражение в воде, вдвое меньше окна: волны его всё равно размывают.
    pub reflection: Image,
    pub reflection_depth: Image,
    /// Ореол: уровень 0 в половину окна, каждый следующий ещё вдвое меньше.
    pub bloom: Image,
    /// Таблицы для чтения `hdr` и каждого уровня `bloom`.
    pub hdr_set: vk::DescriptorSet,
    pub bloom_sets: Vec<vk::DescriptorSet>,
    pool: vk::DescriptorPool,
}

impl Targets {
    pub fn new(ctx: &mut Context, post: &PostProcess, extent: vk::Extent2D) -> Result<Self> {
        let color_usage = vk::ImageUsageFlags::COLOR_ATTACHMENT | vk::ImageUsageFlags::SAMPLED;
        let depth_usage = vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT;
        let hdr = Image::new(ctx, "сцена", HDR_FORMAT, extent, 1, color_usage)?;
        let depth = Image::new(ctx, "глубина", DEPTH_FORMAT, extent, 1, depth_usage)?;

        let half = hdr.mip_extent(1);
        let reflection = Image::new(ctx, "отражение", HDR_FORMAT, half, 1, color_usage)?;
        let reflection_depth =
            Image::new(ctx, "глубина отражения", DEPTH_FORMAT, half, 1, depth_usage)?;
        let bloom = Image::new(
            ctx,
            "ореол",
            HDR_FORMAT,
            half,
            bloom_levels(half),
            color_usage,
        )?;

        let count = 1 + bloom.views.len();
        let (pool, mut sets) = descriptors::create_sets(ctx, post.set_layout, &[TEXTURE], count)?;
        let bloom_sets = sets.split_off(1);
        let hdr_set = sets[0];
        descriptors::write_texture(ctx, hdr_set, 0, hdr.views[0], post.sampler);
        for (&set, &view) in bloom_sets.iter().zip(&bloom.views) {
            descriptors::write_texture(ctx, set, 0, view, post.sampler);
        }

        Ok(Self {
            hdr,
            depth,
            reflection,
            reflection_depth,
            bloom,
            hdr_set,
            bloom_sets,
            pool,
        })
    }

    pub fn destroy(&mut self, ctx: &mut Context) {
        unsafe { ctx.device.destroy_descriptor_pool(self.pool, None) };
        self.hdr.destroy(ctx);
        self.depth.destroy(ctx);
        self.reflection.destroy(ctx);
        self.reflection_depth.destroy(ctx);
        self.bloom.destroy(ctx);
    }
}

/// У маленького окна уровней меньше: картинку 1×1 делить дальше некуда.
fn bloom_levels(extent: vk::Extent2D) -> u32 {
    let possible = extent.width.max(extent.height).ilog2() + 1;
    possible.min(BLOOM_LEVELS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bloom_levels_fit_the_image() {
        let levels = |width, height| bloom_levels(vk::Extent2D { width, height });
        assert_eq!(levels(960, 540), BLOOM_LEVELS);
        assert_eq!(levels(1, 1), 1);
        assert_eq!(levels(4, 1), 3);
    }
}
