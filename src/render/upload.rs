//! Разовые команды: загрузка данных в память видеокарты вне кадра.

use anyhow::{Result, ensure};
use ash::vk;

use super::{
    buffer::Buffer,
    context::Context,
    image::{Image, State, transition},
};

/// Записывает команды, отправляет их и ждёт окончания.
/// При загрузке и строительстве это нормально, а в каждом кадре так делать
/// нельзя: картинка «замрёт».
pub fn submit_and_wait(
    ctx: &Context,
    pool: vk::CommandPool,
    record: impl FnOnce(&ash::Device, vk::CommandBuffer),
) -> Result<()> {
    let device = &ctx.device;
    unsafe {
        let info = vk::CommandBufferAllocateInfo::default()
            .command_pool(pool)
            .level(vk::CommandBufferLevel::PRIMARY)
            .command_buffer_count(1);
        let commands = device.allocate_command_buffers(&info)?;
        let cmd = commands[0];
        device.begin_command_buffer(
            cmd,
            &vk::CommandBufferBeginInfo::default()
                .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
        )?;
        record(device, cmd);
        device.end_command_buffer(cmd)?;

        let infos = [vk::CommandBufferSubmitInfo::default().command_buffer(cmd)];
        let submit = vk::SubmitInfo2::default().command_buffer_infos(&infos);
        device.queue_submit2(ctx.queue, &[submit], vk::Fence::null())?;
        device.queue_wait_idle(ctx.queue)?;
        device.free_command_buffers(pool, &commands);
    }
    Ok(())
}

/// Заполняет однобайтную картинку (R8). Видеокарта не должна её читать в этот момент.
pub fn write_image(
    ctx: &mut Context,
    pool: vk::CommandPool,
    image: &Image,
    data: &[u8],
) -> Result<()> {
    let pixels = image.extent.width as usize * image.extent.height as usize;
    // В пикселе один байт или четыре.
    let is_whole = data.len() == pixels || data.len() == pixels * 4;
    ensure!(is_whole, "неверный размер картинки");
    let mut staging = Buffer::staging(ctx, data)?;
    submit_and_wait(ctx, pool, |device, cmd| {
        let start = image.barrier(0..1, State::SAMPLED.discarded(), State::COPY_TARGET);
        transition(device, cmd, &[start]);
        let layers = vk::ImageSubresourceLayers::default()
            .aspect_mask(vk::ImageAspectFlags::COLOR)
            .layer_count(1);
        let region = vk::BufferImageCopy::default()
            .image_subresource(layers)
            .image_extent(image.extent.into());
        unsafe {
            device.cmd_copy_buffer_to_image(
                cmd,
                staging.handle,
                image.handle,
                vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                &[region],
            );
        }
        let finish = image.barrier(0..1, State::COPY_TARGET, State::SAMPLED);
        transition(device, cmd, &[finish]);
    })?;
    staging.destroy(ctx);
    Ok(())
}
