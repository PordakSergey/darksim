//! Картинки в памяти видеокарты и переходы между их состояниями.

use std::ops::Range;

use anyhow::Result;
use ash::vk;
use gpu_allocator::{
    MemoryLocation,
    vulkan::{Allocation, AllocationCreateDesc, AllocationScheme},
};

use super::context::Context;

/// Глубина хранится как f32. Формат поддерживают все настольные видеокарты.
pub const DEPTH_FORMAT: vk::Format = vk::Format::D32_SFLOAT;
/// Цвет, который может быть ярче 1. Нужен, чтобы магия «сияла».
pub const HDR_FORMAT: vk::Format = vk::Format::R16G16B16A16_SFLOAT;

pub struct Image {
    pub handle: vk::Image,
    /// По одному view на каждый mip-уровень (уменьшенную копию).
    pub views: Vec<vk::ImageView>,
    pub extent: vk::Extent2D,
    aspect: vk::ImageAspectFlags,
    /// `None` после `destroy`.
    allocation: Option<Allocation>,
}

impl Image {
    pub fn new(
        ctx: &mut Context,
        name: &str,
        format: vk::Format,
        extent: vk::Extent2D,
        mip_levels: u32,
        usage: vk::ImageUsageFlags,
    ) -> Result<Self> {
        let aspect = if format == DEPTH_FORMAT {
            vk::ImageAspectFlags::DEPTH
        } else {
            vk::ImageAspectFlags::COLOR
        };
        let info = vk::ImageCreateInfo::default()
            .image_type(vk::ImageType::TYPE_2D)
            .format(format)
            .extent(extent.into())
            .mip_levels(mip_levels)
            .array_layers(1)
            .samples(vk::SampleCountFlags::TYPE_1)
            .tiling(vk::ImageTiling::OPTIMAL)
            .usage(usage)
            .initial_layout(vk::ImageLayout::UNDEFINED);
        unsafe {
            let handle = ctx.device.create_image(&info, None)?;
            let allocation = ctx.allocator.allocate(&AllocationCreateDesc {
                name,
                requirements: ctx.device.get_image_memory_requirements(handle),
                location: MemoryLocation::GpuOnly,
                linear: false,
                allocation_scheme: AllocationScheme::GpuAllocatorManaged,
            })?;
            ctx.device
                .bind_image_memory(handle, allocation.memory(), allocation.offset())?;
            let views = (0..mip_levels)
                .map(|mip| create_view(ctx, handle, format, aspect, mip))
                .collect::<Result<_>>()?;
            Ok(Self {
                handle,
                views,
                extent,
                aspect,
                allocation: Some(allocation),
            })
        }
    }

    /// Размер mip-уровня: каждый следующий вдвое меньше.
    pub fn mip_extent(&self, mip: usize) -> vk::Extent2D {
        vk::Extent2D {
            width: (self.extent.width >> mip).max(1),
            height: (self.extent.height >> mip).max(1),
        }
    }

    /// Барьер для указанных mip-уровней.
    pub fn barrier(&self, mips: Range<usize>, from: State, to: State) -> Barrier {
        let range = vk::ImageSubresourceRange::default()
            .aspect_mask(self.aspect)
            .base_mip_level(mips.start as u32)
            .level_count(mips.len() as u32)
            .layer_count(1);
        barrier(self.handle, range, from, to)
    }

    pub fn destroy(&mut self, ctx: &mut Context) {
        unsafe {
            for view in self.views.drain(..) {
                ctx.device.destroy_image_view(view, None);
            }
            ctx.device.destroy_image(self.handle, None);
        }
        if let Some(allocation) = self.allocation.take()
            && let Err(error) = ctx.allocator.free(allocation)
        {
            log::error!("Не удалось освободить память картинки: {error}");
        }
    }
}

/// ImageView описывает, как смотреть на картинку: формат, цвет или глубина, уровень.
pub fn create_view(
    ctx: &Context,
    image: vk::Image,
    format: vk::Format,
    aspect: vk::ImageAspectFlags,
    mip: u32,
) -> Result<vk::ImageView> {
    let range = vk::ImageSubresourceRange::default()
        .aspect_mask(aspect)
        .base_mip_level(mip)
        .level_count(1)
        .layer_count(1);
    let info = vk::ImageViewCreateInfo::default()
        .image(image)
        .view_type(vk::ImageViewType::TYPE_2D)
        .format(format)
        .subresource_range(range);
    Ok(unsafe { ctx.device.create_image_view(&info, None)? })
}

pub type Barrier = vk::ImageMemoryBarrier2<'static>;

/// Для чего картинка используется в данный момент.
///
/// Видеокарта хранит картинку по-разному, когда в неё рисуют и когда её читают,
/// и выполняет команды с перекрытием. Барьер «из состояния A в B» меняет способ
/// хранения и заставляет B дождаться окончания A.
#[derive(Clone, Copy)]
pub struct State {
    layout: vk::ImageLayout,
    stage: vk::PipelineStageFlags2,
    access: vk::AccessFlags2,
}

impl State {
    /// В картинку рисуют цвет.
    pub const COLOR: Self = Self {
        layout: vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL,
        stage: vk::PipelineStageFlags2::COLOR_ATTACHMENT_OUTPUT,
        access: vk::AccessFlags2::from_raw(
            vk::AccessFlags2::COLOR_ATTACHMENT_READ.as_raw()
                | vk::AccessFlags2::COLOR_ATTACHMENT_WRITE.as_raw(),
        ),
    };
    /// В картинку пишут глубину.
    pub const DEPTH: Self = Self {
        layout: vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL,
        stage: vk::PipelineStageFlags2::from_raw(
            vk::PipelineStageFlags2::EARLY_FRAGMENT_TESTS.as_raw()
                | vk::PipelineStageFlags2::LATE_FRAGMENT_TESTS.as_raw(),
        ),
        access: vk::AccessFlags2::from_raw(
            vk::AccessFlags2::DEPTH_STENCIL_ATTACHMENT_READ.as_raw()
                | vk::AccessFlags2::DEPTH_STENCIL_ATTACHMENT_WRITE.as_raw(),
        ),
    };
    /// Картинку читает фрагментный шейдер.
    pub const SAMPLED: Self = Self {
        layout: vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
        stage: vk::PipelineStageFlags2::FRAGMENT_SHADER,
        access: vk::AccessFlags2::SHADER_SAMPLED_READ,
    };
    /// В картинку копируют данные.
    pub const COPY_TARGET: Self = Self {
        layout: vk::ImageLayout::TRANSFER_DST_OPTIMAL,
        stage: vk::PipelineStageFlags2::COPY,
        access: vk::AccessFlags2::TRANSFER_WRITE,
    };
    /// Картинку показывают в окне.
    pub const PRESENT: Self = Self {
        layout: vk::ImageLayout::PRESENT_SRC_KHR,
        stage: vk::PipelineStageFlags2::NONE,
        access: vk::AccessFlags2::NONE,
    };

    /// То же состояние, но содержимое больше не нужно. Картинка будет
    /// закрашена заново, и видеокарте не придётся её сохранять.
    pub const fn discarded(self) -> Self {
        Self {
            layout: vk::ImageLayout::UNDEFINED,
            ..self
        }
    }
}

pub fn barrier(
    image: vk::Image,
    range: vk::ImageSubresourceRange,
    from: State,
    to: State,
) -> Barrier {
    vk::ImageMemoryBarrier2::default()
        .image(image)
        .subresource_range(range)
        .old_layout(from.layout)
        .src_stage_mask(from.stage)
        .src_access_mask(from.access)
        .new_layout(to.layout)
        .dst_stage_mask(to.stage)
        .dst_access_mask(to.access)
}

/// Записывает барьеры в список команд.
pub fn transition(device: &ash::Device, cmd: vk::CommandBuffer, barriers: &[Barrier]) {
    let info = vk::DependencyInfo::default().image_memory_barriers(barriers);
    unsafe { device.cmd_pipeline_barrier2(cmd, &info) };
}
