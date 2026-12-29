//! Маленькие картинки «вид сверху на карту»: преграды для света и расстояние
//! до берега. Меняются редко, только когда меняется сам мир.

use anyhow::Result;
use ash::vk;

use super::{context::Context, image::Image, upload::write_image};

pub struct MapTexture {
    pub image: Image,
    pub sampler: vk::Sampler,
}

impl MapTexture {
    /// Квадратная картинка со стороной `size`, заполненная нулями.
    pub fn new(ctx: &mut Context, pool: vk::CommandPool, name: &str, size: usize) -> Result<Self> {
        let image = Image::new(
            ctx,
            name,
            vk::Format::R8_UNORM,
            vk::Extent2D {
                width: size as u32,
                height: size as u32,
            },
            1,
            vk::ImageUsageFlags::TRANSFER_DST | vk::ImageUsageFlags::SAMPLED,
        )?;
        // LINEAR размывает границы: края теней от стен и отмелей мягкие.
        let info = vk::SamplerCreateInfo::default()
            .mag_filter(vk::Filter::LINEAR)
            .min_filter(vk::Filter::LINEAR)
            .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_EDGE)
            .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_EDGE);
        let sampler = unsafe { ctx.device.create_sampler(&info, None)? };
        let texture = Self { image, sampler };
        texture.write(ctx, pool, &vec![0; size * size])?;
        Ok(texture)
    }

    /// Заменяет содержимое. Видеокарта не должна рисовать в этот момент.
    pub fn write(&self, ctx: &mut Context, pool: vk::CommandPool, data: &[u8]) -> Result<()> {
        write_image(ctx, pool, &self.image, data)
    }

    pub fn destroy(&mut self, ctx: &mut Context) {
        unsafe { ctx.device.destroy_sampler(self.sampler, None) };
        self.image.destroy(ctx);
    }
}
