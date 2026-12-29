//! Descriptor sets: таблицы, по которым шейдеры находят буферы и картинки.
//! Layout описывает, что лежит в таблице, а set это сама заполненная таблица.

use anyhow::Result;
use ash::vk;

use super::context::Context;

/// Картинка вместе с правилами чтения (sampler).
pub const TEXTURE: vk::DescriptorType = vk::DescriptorType::COMBINED_IMAGE_SAMPLER;
pub const UNIFORM: vk::DescriptorType = vk::DescriptorType::UNIFORM_BUFFER;

/// Номер строки таблицы (binding) равен номеру в `bindings`.
pub fn create_layout(
    ctx: &Context,
    bindings: &[(vk::DescriptorType, vk::ShaderStageFlags)],
) -> Result<vk::DescriptorSetLayout> {
    let bindings: Vec<_> = (0u32..)
        .zip(bindings)
        .map(|(index, &(kind, stages))| {
            vk::DescriptorSetLayoutBinding::default()
                .binding(index)
                .descriptor_type(kind)
                .descriptor_count(1)
                .stage_flags(stages)
        })
        .collect();
    let info = vk::DescriptorSetLayoutCreateInfo::default().bindings(&bindings);
    Ok(unsafe { ctx.device.create_descriptor_set_layout(&info, None)? })
}

/// Создаёт `count` одинаковых таблиц. Они исчезнут вместе с pool.
/// `kinds`: типы строк одной таблицы.
pub fn create_sets(
    ctx: &Context,
    layout: vk::DescriptorSetLayout,
    kinds: &[vk::DescriptorType],
    count: usize,
) -> Result<(vk::DescriptorPool, Vec<vk::DescriptorSet>)> {
    let sizes: Vec<_> = kinds
        .iter()
        .map(|&kind| {
            vk::DescriptorPoolSize::default()
                .ty(kind)
                .descriptor_count(count as u32)
        })
        .collect();
    let info = vk::DescriptorPoolCreateInfo::default()
        .max_sets(count as u32)
        .pool_sizes(&sizes);
    unsafe {
        let pool = ctx.device.create_descriptor_pool(&info, None)?;
        let layouts = vec![layout; count];
        let sets = ctx.device.allocate_descriptor_sets(
            &vk::DescriptorSetAllocateInfo::default()
                .descriptor_pool(pool)
                .set_layouts(&layouts),
        )?;
        Ok((pool, sets))
    }
}

pub fn write_texture(
    ctx: &Context,
    set: vk::DescriptorSet,
    binding: u32,
    view: vk::ImageView,
    sampler: vk::Sampler,
) {
    let images = [vk::DescriptorImageInfo::default()
        .image_view(view)
        .sampler(sampler)
        .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
    let write = vk::WriteDescriptorSet::default()
        .dst_set(set)
        .dst_binding(binding)
        .descriptor_type(TEXTURE)
        .image_info(&images);
    unsafe { ctx.device.update_descriptor_sets(&[write], &[]) };
}

pub fn write_uniform(ctx: &Context, set: vk::DescriptorSet, binding: u32, buffer: vk::Buffer) {
    let buffers = [vk::DescriptorBufferInfo::default()
        .buffer(buffer)
        .range(vk::WHOLE_SIZE)];
    let write = vk::WriteDescriptorSet::default()
        .dst_set(set)
        .dst_binding(binding)
        .descriptor_type(UNIFORM)
        .buffer_info(&buffers);
    unsafe { ctx.device.update_descriptor_sets(&[write], &[]) };
}
