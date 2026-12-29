//! Трава в памяти видеокарты.
//!
//! Меняется, только когда игрок что-то построил, поэтому лежит в постоянных
//! буферах, а не пересылается каждый кадр, как остальные объекты.

use anyhow::Result;
use ash::vk;

use super::{
    buffer::Buffer,
    context::Context,
    geometry::{Instance, Surface},
};
use crate::world::{MeshKind, Tuft};

pub struct Grass {
    /// По буферу на каждый вид пучка: одна команда рисует один вид.
    batches: Vec<(MeshKind, Buffer, u32)>,
    /// Какую долю пучков рисовать, от 0 до 1.
    pub density: f32,
}

impl Grass {
    pub fn upload(
        ctx: &mut Context,
        pool: vk::CommandPool,
        tufts: &[Tuft],
        density: f32,
    ) -> Result<Self> {
        let mut batches = Vec::new();
        for kind in [MeshKind::GrassShort, MeshKind::GrassTall] {
            let instances: Vec<Instance> = tufts
                .iter()
                .filter(|tuft| tuft.mesh == kind)
                .map(|tuft| Instance {
                    flexibility: kind.flexibility(),
                    ..Instance::solid(tuft.transform, tuft.color, Surface::Grass)
                })
                .collect();
            // Пустых буферов в Vulkan не бывает.
            if instances.is_empty() {
                continue;
            }
            let usage = vk::BufferUsageFlags::VERTEX_BUFFER;
            let buffer = Buffer::upload(ctx, pool, "трава", &instances, usage)?;
            batches.push((kind, buffer, instances.len() as u32));
        }
        Ok(Self { batches, density })
    }

    /// Что рисовать: вид пучка, буфер и количество.
    pub fn batches(&self) -> impl Iterator<Item = (MeshKind, vk::Buffer, u32)> {
        self.batches
            .iter()
            .map(|(kind, buffer, count)| {
                (*kind, buffer.handle, (*count as f32 * self.density) as u32)
            })
            .filter(|&(.., count)| count > 0)
    }

    pub fn destroy(&mut self, ctx: &mut Context) {
        for (_, buffer, _) in &mut self.batches {
            buffer.destroy(ctx);
        }
    }
}
