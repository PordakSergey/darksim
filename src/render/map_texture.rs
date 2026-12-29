//! Маленькие картинки «вид сверху на карту»: преграды для света и расстояние
//! до берега, течение. Меняются редко, только когда меняется сам мир.

use anyhow::Result;
use ash::vk;

use super::{context::Context, image::Image, upload::write_image};

pub struct MapTexture {
    name: &'static str,
    size: usize,
    channels: usize,
    pub image: Image,
    pub sampler: vk::Sampler,
}

impl MapTexture {
    /// Квадратная картинка, пока из одного пикселя: размер карты узнаем позже
    /// (см. `resize`). В пикселе одно число.
    pub fn new(ctx: &mut Context, pool: vk::CommandPool, name: &'static str) -> Result<Self> {
        Self::with_channels(ctx, pool, name, 1)
    }

    /// То же, но `channels` чисел в пикселе: 1 или 4.
    pub fn with_channels(
        ctx: &mut Context,
        pool: vk::CommandPool,
        name: &'static str,
        channels: usize,
    ) -> Result<Self> {
        let image = create_image(ctx, pool, name, 1, channels)?;
        // LINEAR размывает границы: края теней от стен и отмелей мягкие.
        let info = vk::SamplerCreateInfo::default()
            .mag_filter(vk::Filter::LINEAR)
            .min_filter(vk::Filter::LINEAR)
            .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_EDGE)
            .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_EDGE);
        let sampler = unsafe { ctx.device.create_sampler(&info, None)? };
        Ok(Self {
            name,
            size: 1,
            channels,
            image,
            sampler,
        })
    }

    /// Меняет сторону картинки. Возвращает `true`, если она теперь другая: тогда
    /// её нужно заново вписать в таблицы шейдеров. `sampler` остаётся прежним, им
    /// могут пользоваться и другие картинки. Видеокарта не должна рисовать в этот
    /// момент.
    pub fn resize(
        &mut self,
        ctx: &mut Context,
        pool: vk::CommandPool,
        size: usize,
    ) -> Result<bool> {
        if self.size == size {
            return Ok(false);
        }
        let fresh = create_image(ctx, pool, self.name, size, self.channels)?;
        std::mem::replace(&mut self.image, fresh).destroy(ctx);
        self.size = size;
        Ok(true)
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

/// Квадратная картинка, заполненная нулями.
fn create_image(
    ctx: &mut Context,
    pool: vk::CommandPool,
    name: &str,
    size: usize,
    channels: usize,
) -> Result<Image> {
    let format = match channels {
        1 => vk::Format::R8_UNORM,
        _ => vk::Format::R8G8B8A8_UNORM,
    };
    let extent = vk::Extent2D {
        width: size as u32,
        height: size as u32,
    };
    let usage = vk::ImageUsageFlags::TRANSFER_DST | vk::ImageUsageFlags::SAMPLED;
    let image = Image::new(ctx, name, format, extent, 1, usage)?;
    write_image(ctx, pool, &image, &vec![0; size * size * channels])?;
    Ok(image)
}
