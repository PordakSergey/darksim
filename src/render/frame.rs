//! Ресурсы одного кадра.
//!
//! Процессор готовит кадр N+1, пока видеокарта рисует кадр N. Поэтому всё,
//! что процессор меняет каждый кадр, есть в двух экземплярах.

use anyhow::Result;
use ash::vk;
use gpu_allocator::MemoryLocation;

use super::{buffer::Buffer, context::Context, geometry::Instance, globals::Globals, text::Glyph};

/// Ресурсы, которые нельзя трогать, пока видеокарта рисует этот кадр.
pub struct FrameData {
    pub cmd: vk::CommandBuffer,
    /// Видеокарта закончила кадр.
    pub done: vk::Fence,
    /// Картинка swapchain готова принимать рисование.
    pub image_available: vk::Semaphore,
    /// Матрицы и цвета объектов.
    pub instances: Buffer,
    /// Буквы поверх картинки.
    pub text: Buffer,
    /// Камера, солнце, огни.
    pub globals: Buffer,
    /// То же для зеркальной камеры.
    pub mirror_globals: Buffer,
    /// Таблица, через которую шейдер видит `globals` и карту теней.
    pub set: vk::DescriptorSet,
    pub mirror_set: vk::DescriptorSet,
}

impl FrameData {
    pub fn new(
        ctx: &mut Context,
        pool: vk::CommandPool,
        sets: [vk::DescriptorSet; 2],
    ) -> Result<Self> {
        let instances = Buffer::per_frame::<Instance>(ctx, "объекты", 1024)?;
        let text = Buffer::per_frame::<Glyph>(ctx, "текст", 512)?;
        let globals = create_globals(ctx)?;
        let mirror_globals = create_globals(ctx)?;
        let device = &ctx.device;
        unsafe {
            let info = vk::CommandBufferAllocateInfo::default()
                .command_pool(pool)
                .level(vk::CommandBufferLevel::PRIMARY)
                .command_buffer_count(1);
            Ok(Self {
                cmd: device.allocate_command_buffers(&info)?[0],
                // Создаём уже «сработавшим», иначе первый кадр ждал бы вечно.
                done: device.create_fence(
                    &vk::FenceCreateInfo::default().flags(vk::FenceCreateFlags::SIGNALED),
                    None,
                )?,
                image_available: device
                    .create_semaphore(&vk::SemaphoreCreateInfo::default(), None)?,
                instances,
                text,
                globals,
                mirror_globals,
                set: sets[0],
                mirror_set: sets[1],
            })
        }
    }

    /// Вызывать только после ожидания `done`.
    pub fn write_instances(&mut self, ctx: &mut Context, instances: &[Instance]) -> Result<()> {
        self.instances.write_or_grow(ctx, "объекты", instances)
    }

    /// Вызывать только после ожидания `done`.
    pub fn write_text(&mut self, ctx: &mut Context, glyphs: &[Glyph]) -> Result<()> {
        self.text.write_or_grow(ctx, "текст", glyphs)
    }

    pub fn destroy(&mut self, ctx: &mut Context) {
        self.instances.destroy(ctx);
        self.text.destroy(ctx);
        self.globals.destroy(ctx);
        self.mirror_globals.destroy(ctx);
        unsafe {
            ctx.device.destroy_fence(self.done, None);
            ctx.device.destroy_semaphore(self.image_available, None);
        }
        // Буфер команд освободится вместе с command pool, а таблица с descriptor pool.
    }
}

fn create_globals(ctx: &mut Context) -> Result<Buffer> {
    Buffer::new(
        ctx,
        "данные кадра",
        size_of::<Globals>() as u64,
        vk::BufferUsageFlags::UNIFORM_BUFFER,
        MemoryLocation::CpuToGpu,
    )
}
