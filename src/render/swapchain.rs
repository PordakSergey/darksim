//! Swapchain: несколько картинок, которые по очереди показываются в окне.
//! Пока одна на экране, в другую мы рисуем.

use anyhow::{Context as _, Result};
use ash::vk;
use winit::dpi::PhysicalSize;

use super::{
    context::Context,
    image::{Barrier, State, barrier, create_view},
};

/// Одна картинка swapchain и всё, что к ней относится.
pub struct Frame {
    pub image: vk::Image,
    pub view: vk::ImageView,
    /// Сигнал «рисование закончено, можно показывать». Он свой у каждой картинки,
    /// а не у кадра: узнать, когда экран перестал ждать сигнал, можно
    /// только по тому, что эту же картинку выдали нам снова.
    pub render_finished: vk::Semaphore,
}

impl Frame {
    pub fn barrier(&self, from: State, to: State) -> Barrier {
        let range = vk::ImageSubresourceRange::default()
            .aspect_mask(vk::ImageAspectFlags::COLOR)
            .level_count(1)
            .layer_count(1);
        barrier(self.image, range, from, to)
    }
}

pub struct Swapchain {
    pub handle: vk::SwapchainKHR,
    pub extent: vk::Extent2D,
    pub frames: Vec<Frame>,
}

impl Swapchain {
    /// Создаёт swapchain под текущий размер окна. Старый (если есть) уничтожает.
    /// Возвращает `None`, если окно свёрнуто: рисовать некуда.
    pub fn new(
        ctx: &mut Context,
        format: vk::SurfaceFormatKHR,
        window_size: PhysicalSize<u32>,
        vsync: bool,
        old: Option<Self>,
    ) -> Result<Option<Self>> {
        // Старыми картинками видеокарта ещё может пользоваться.
        ctx.wait_idle();
        let old_handle = old.as_ref().map_or(vk::SwapchainKHR::null(), |s| s.handle);
        let created = Self::create(ctx, format, window_size, vsync, old_handle);
        if let Some(mut old) = old {
            old.destroy(ctx);
        }
        created
    }

    fn create(
        ctx: &mut Context,
        format: vk::SurfaceFormatKHR,
        window_size: PhysicalSize<u32>,
        vsync: bool,
        old: vk::SwapchainKHR,
    ) -> Result<Option<Self>> {
        unsafe {
            let caps = ctx
                .surface_loader
                .get_physical_device_surface_capabilities(ctx.physical_device, ctx.surface)?;
            let extent = choose_extent(&caps, window_size);
            if extent.width == 0 || extent.height == 0 {
                return Ok(None);
            }

            // На одну картинку больше минимума, чтобы реже ждать.
            // max_image_count == 0 означает «без ограничения».
            let mut image_count = caps.min_image_count + 1;
            if caps.max_image_count > 0 {
                image_count = image_count.min(caps.max_image_count);
            }

            let info = vk::SwapchainCreateInfoKHR::default()
                .surface(ctx.surface)
                .min_image_count(image_count)
                .image_format(format.format)
                .image_color_space(format.color_space)
                .image_extent(extent)
                .image_array_layers(1)
                .image_usage(vk::ImageUsageFlags::COLOR_ATTACHMENT)
                .image_sharing_mode(vk::SharingMode::EXCLUSIVE)
                .pre_transform(caps.current_transform)
                .composite_alpha(vk::CompositeAlphaFlagsKHR::OPAQUE)
                .present_mode(choose_present_mode(ctx, vsync)?)
                .clipped(true)
                .old_swapchain(old);
            let handle = ctx.swapchain_loader.create_swapchain(&info, None)?;

            let mut frames = Vec::new();
            for image in ctx.swapchain_loader.get_swapchain_images(handle)? {
                frames.push(Frame {
                    image,
                    view: create_view(ctx, image, format.format, vk::ImageAspectFlags::COLOR, 0)?,
                    render_finished: ctx
                        .device
                        .create_semaphore(&vk::SemaphoreCreateInfo::default(), None)?,
                });
            }

            log::debug!(
                "Swapchain {}x{}, картинок: {}, vsync: {vsync}",
                extent.width,
                extent.height,
                frames.len()
            );
            Ok(Some(Self {
                handle,
                extent,
                frames,
            }))
        }
    }

    pub fn aspect(&self) -> f32 {
        self.extent.width as f32 / self.extent.height as f32
    }

    pub fn destroy(&mut self, ctx: &mut Context) {
        unsafe {
            for frame in self.frames.drain(..) {
                ctx.device.destroy_image_view(frame.view, None);
                ctx.device.destroy_semaphore(frame.render_finished, None);
            }
            // Сами картинки принадлежат swapchain и исчезнут вместе с ним.
            ctx.swapchain_loader.destroy_swapchain(self.handle, None);
        }
    }
}

/// Формат цвета окна. sRGB: видеокарта сама переводит линейный свет
/// из шейдера в значения, которых ждёт монитор.
pub fn choose_format(ctx: &Context) -> Result<vk::SurfaceFormatKHR> {
    let formats = unsafe {
        ctx.surface_loader
            .get_physical_device_surface_formats(ctx.physical_device, ctx.surface)?
    };
    let srgb = formats.iter().find(|f| {
        matches!(
            f.format,
            vk::Format::B8G8R8A8_SRGB | vk::Format::R8G8B8A8_SRGB
        ) && f.color_space == vk::ColorSpaceKHR::SRGB_NONLINEAR
    });
    if srgb.is_none() {
        log::warn!("sRGB-формат не найден, цвета будут темнее");
    }
    srgb.or(formats.first())
        .copied()
        .context("Окно не поддерживает ни одного формата цвета")
}

/// Когда показывать готовую картинку.
fn choose_present_mode(ctx: &Context, vsync: bool) -> Result<vk::PresentModeKHR> {
    // FIFO: ждать обновления монитора. Есть на любой видеокарте.
    if vsync {
        return Ok(vk::PresentModeKHR::FIFO);
    }
    let available = unsafe {
        ctx.surface_loader
            .get_physical_device_surface_present_modes(ctx.physical_device, ctx.surface)?
    };
    // IMMEDIATE показывает сразу, картинка может рваться. MAILBOX не рвётся,
    // но показывает только самый свежий кадр. Частоту не ограничивают оба.
    let wanted = [vk::PresentModeKHR::IMMEDIATE, vk::PresentModeKHR::MAILBOX];
    let found = wanted.into_iter().find(|mode| available.contains(mode));
    if found.is_none() {
        log::warn!("Видеокарта не умеет выключать вертикальную синхронизацию");
    }
    Ok(found.unwrap_or(vk::PresentModeKHR::FIFO))
}

fn choose_extent(caps: &vk::SurfaceCapabilitiesKHR, window: PhysicalSize<u32>) -> vk::Extent2D {
    // Обычно размер диктует система. u32::MAX означает «выбирайте сами».
    if caps.current_extent.width != u32::MAX {
        return caps.current_extent;
    }
    let (min, max) = (caps.min_image_extent, caps.max_image_extent);
    vk::Extent2D {
        width: window.width.clamp(min.width, max.width),
        height: window.height.clamp(min.height, max.height),
    }
}
