//! Буферы: куски памяти, доступные видеокарте.

use anyhow::{Context as _, Result, ensure};
use ash::vk;
use bytemuck::Pod;
use gpu_allocator::{
    MemoryLocation,
    vulkan::{Allocation, AllocationCreateDesc, AllocationScheme},
};

use super::{context::Context, upload::submit_and_wait};

pub struct Buffer {
    pub handle: vk::Buffer,
    pub size: u64,
    /// `None` после `destroy`.
    allocation: Option<Allocation>,
}

impl Buffer {
    /// Создаёт пустой буфер. В Vulkan буфер и память под него создаются отдельно,
    /// а затем связываются.
    pub fn new(
        ctx: &mut Context,
        name: &str,
        size: u64,
        usage: vk::BufferUsageFlags,
        location: MemoryLocation,
    ) -> Result<Self> {
        let info = vk::BufferCreateInfo::default()
            .size(size)
            .usage(usage)
            .sharing_mode(vk::SharingMode::EXCLUSIVE);
        let handle = unsafe { ctx.device.create_buffer(&info, None)? };
        let requirements = unsafe { ctx.device.get_buffer_memory_requirements(handle) };
        let allocation = ctx.allocator.allocate(&AllocationCreateDesc {
            name,
            requirements,
            location,
            linear: true,
            allocation_scheme: AllocationScheme::GpuAllocatorManaged,
        })?;
        unsafe {
            ctx.device
                .bind_buffer_memory(handle, allocation.memory(), allocation.offset())?;
        }
        Ok(Self {
            handle,
            size,
            allocation: Some(allocation),
        })
    }

    /// Записывает данные с процессора. Только для буферов `CpuToGpu`.
    pub fn write<T: Pod>(&mut self, data: &[T]) -> Result<()> {
        let bytes: &[u8] = bytemuck::cast_slice(data);
        let memory = self
            .allocation
            .as_mut()
            .and_then(|allocation| allocation.mapped_slice_mut())
            .context("память буфера недоступна процессору")?;
        ensure!(bytes.len() <= memory.len(), "данные не помещаются в буфер");
        memory[..bytes.len()].copy_from_slice(bytes);
        Ok(())
    }

    /// Пустой буфер, который процессор заполняет каждый кадр.
    pub fn per_frame<T>(ctx: &mut Context, name: &str, capacity: usize) -> Result<Self> {
        Self::new(
            ctx,
            name,
            (capacity * size_of::<T>()) as u64,
            vk::BufferUsageFlags::VERTEX_BUFFER,
            MemoryLocation::CpuToGpu,
        )
    }

    /// Записывает данные в буфер из `per_frame`; если им тесно, заменяет его большим.
    /// Видеокарта не должна им пользоваться в этот момент.
    pub fn write_or_grow<T: Pod>(
        &mut self,
        ctx: &mut Context,
        name: &str,
        data: &[T],
    ) -> Result<()> {
        if size_of_val(data) as u64 > self.size {
            // С запасом до степени двойки, чтобы не делать это каждый кадр.
            let bigger = Self::per_frame::<T>(ctx, name, data.len().next_power_of_two())?;
            std::mem::replace(self, bigger).destroy(ctx);
        }
        self.write(data)
    }

    /// Промежуточный буфер с данными, откуда их скопирует видеокарта.
    pub fn staging<T: Pod>(ctx: &mut Context, data: &[T]) -> Result<Self> {
        let mut staging = Self::new(
            ctx,
            "staging",
            size_of_val(data) as u64,
            vk::BufferUsageFlags::TRANSFER_SRC,
            MemoryLocation::CpuToGpu,
        )?;
        staging.write(data)?;
        Ok(staging)
    }

    /// Создаёт буфер в быстрой памяти видеокарты и заполняет его.
    ///
    /// Процессор обычно не может писать туда напрямую. Поэтому данные сначала
    /// попадают в промежуточный (staging) буфер, а видеокарта копирует их к себе.
    pub fn upload<T: Pod>(
        ctx: &mut Context,
        pool: vk::CommandPool,
        name: &str,
        data: &[T],
        usage: vk::BufferUsageFlags,
    ) -> Result<Self> {
        let size = size_of_val(data) as u64;
        let mut staging = Self::staging(ctx, data)?;
        let buffer = Self::new(
            ctx,
            name,
            size,
            usage | vk::BufferUsageFlags::TRANSFER_DST,
            MemoryLocation::GpuOnly,
        )?;

        submit_and_wait(ctx, pool, |device, cmd| unsafe {
            device.cmd_copy_buffer(
                cmd,
                staging.handle,
                buffer.handle,
                &[vk::BufferCopy::default().size(size)],
            );
            // Барьер: чтение вершин и индексов начнётся только после копирования.
            let barrier = vk::MemoryBarrier2::default()
                .src_stage_mask(vk::PipelineStageFlags2::COPY)
                .src_access_mask(vk::AccessFlags2::TRANSFER_WRITE)
                .dst_stage_mask(vk::PipelineStageFlags2::VERTEX_INPUT)
                .dst_access_mask(
                    vk::AccessFlags2::VERTEX_ATTRIBUTE_READ | vk::AccessFlags2::INDEX_READ,
                );
            device.cmd_pipeline_barrier2(
                cmd,
                &vk::DependencyInfo::default().memory_barriers(&[barrier]),
            );
        })?;

        staging.destroy(ctx);
        Ok(buffer)
    }

    /// Освобождает буфер. Видеокарта не должна им пользоваться в этот момент.
    pub fn destroy(&mut self, ctx: &mut Context) {
        if let Some(allocation) = self.allocation.take() {
            unsafe { ctx.device.destroy_buffer(self.handle, None) };
            if let Err(error) = ctx.allocator.free(allocation) {
                log::error!("Не удалось освободить память буфера: {error}");
            }
        }
    }
}
