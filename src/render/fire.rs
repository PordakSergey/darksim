//! Пламя очагов и факелов. Моделей у него нет: форму, цвет и движение
//! считает `shaders/fire.frag`.

use anyhow::Result;
use ash::vk;
use bytemuck::{Pod, Zeroable};

use super::{
    context::Context,
    geometry::VertexInput,
    image::HDR_FORMAT,
    pipeline::{Blend, Pipeline, PipelineDesc},
};
use crate::world::{Camera, Fire, Scene};

const VERTEX_SHADER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/fire.vert.spv"));
const FRAGMENT_SHADER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/fire.frag.spv"));

/// Ящик пламени и 14 искр по 6 вершин. Совпадает с `fire.vert`.
const VERTICES: u32 = 36 + 14 * 6;
/// Больше огней за кадр не рисуем, только ближайшие.
const LIMIT: usize = 96;

/// Совпадает с `Push` в шейдерах огня.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct FirePush {
    place: [f32; 4],
    shape: [f32; 4],
}

impl FirePush {
    fn new(fire: &Fire) -> Self {
        let wind = if fire.is_outdoors { 1.0 } else { 0.0 };
        Self {
            place: fire.place.extend(fire.radius).to_array(),
            shape: [fire.height, fire.seed, fire.power, wind],
        }
    }
}

/// Огни этого кадра, от дальних к ближним: ближнее пламя ложится поверх.
pub fn collect(scene: &Scene, camera: &Camera) -> Vec<FirePush> {
    let eye = camera.position();
    let mut fires: Vec<Fire> = scene.fires().collect();
    let distance = |fire: &Fire| fire.place.distance_squared(eye);
    fires.sort_by(|a, b| distance(a).total_cmp(&distance(b)));
    fires.truncate(LIMIT);
    fires.iter().rev().map(FirePush::new).collect()
}

pub struct FirePass {
    pipeline: Pipeline,
}

impl FirePass {
    pub fn new(ctx: &Context, scene_layout: vk::DescriptorSetLayout) -> Result<Self> {
        let both = vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT;
        let pipeline = Pipeline::new(
            ctx,
            &PipelineDesc {
                vertex: VERTEX_SHADER,
                fragment: Some(FRAGMENT_SHADER),
                input: VertexInput::None,
                color_format: Some(HDR_FORMAT),
                blend: Blend::Over,
                depth: true,
                depth_bias: false,
                cull_back: false,
                set_layouts: &[scene_layout],
                push: Some((size_of::<FirePush>(), both)),
            },
        )?;
        Ok(Self { pipeline })
    }

    /// Рисует огонь внутри основного прохода, последним: он прозрачный, и под
    /// ним всё уже должно быть готово.
    pub fn draw(
        &self,
        device: &ash::Device,
        cmd: vk::CommandBuffer,
        scene_set: vk::DescriptorSet,
        fires: &[FirePush],
    ) {
        if fires.is_empty() {
            return;
        }
        self.pipeline.bind(device, cmd);
        self.pipeline.bind_sets(device, cmd, &[scene_set]);
        for fire in fires {
            self.pipeline.push(device, cmd, fire);
            unsafe { device.cmd_draw(cmd, VERTICES, 1, 0, 0) };
        }
    }

    pub fn destroy(&mut self, ctx: &Context) {
        self.pipeline.destroy(ctx);
    }
}
