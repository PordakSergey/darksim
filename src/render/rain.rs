//! Капли дождя. Моделей у них нет, места капель считает `shaders/rain.vert`.

use anyhow::Result;
use ash::vk;
use bytemuck::{Pod, Zeroable};

use super::{
    context::Context,
    geometry::VertexInput,
    image::HDR_FORMAT,
    pipeline::{Blend, Pipeline, PipelineDesc},
};
use crate::world::{Camera, Scene};

const VERTEX_SHADER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/rain.vert.spv"));
const FRAGMENT_SHADER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/rain.frag.spv"));

/// Капель в самый сильный дождь.
const DROPS: f32 = 9000.0;

/// Совпадает с `Push` в `rain.vert`.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct RainPush {
    center: [f32; 4],
}

/// Где и насколько сильно идёт дождь.
pub struct Rain {
    push: RainPush,
    drops: u32,
}

impl Rain {
    pub fn new(scene: &Scene, camera: &Camera) -> Self {
        // Как у снега: область растёт рывками вдвое, иначе при каждом повороте
        // колеса капли прыгали бы.
        let zoom = (camera.distance() / 12.0).max(1.0).log2().ceil().exp2();
        Self {
            push: RainPush {
                center: camera.target().extend(zoom).to_array(),
            },
            drops: (DROPS * scene.weather.rain) as u32,
        }
    }
}

pub struct RainPass {
    pipeline: Pipeline,
}

impl RainPass {
    pub fn new(ctx: &Context, scene_layout: vk::DescriptorSetLayout) -> Result<Self> {
        let pipeline = Pipeline::new(
            ctx,
            &PipelineDesc {
                vertex: VERTEX_SHADER,
                fragment: Some(FRAGMENT_SHADER),
                input: VertexInput::None,
                color_format: Some(HDR_FORMAT),
                blend: Blend::Veil,
                depth: true,
                depth_bias: false,
                cull_back: false,
                set_layouts: &[scene_layout],
                push: Some((size_of::<RainPush>(), vk::ShaderStageFlags::VERTEX)),
            },
        )?;
        Ok(Self { pipeline })
    }

    /// Рисует дождь последним: он ближе к камере, чем всё остальное.
    pub fn draw(
        &self,
        device: &ash::Device,
        cmd: vk::CommandBuffer,
        scene_set: vk::DescriptorSet,
        rain: &Rain,
    ) {
        if rain.drops == 0 {
            return;
        }
        self.pipeline.bind(device, cmd);
        self.pipeline.bind_sets(device, cmd, &[scene_set]);
        self.pipeline.push(device, cmd, &rain.push);
        unsafe { device.cmd_draw(cmd, rain.drops * 6, 1, 0, 0) };
    }

    pub fn destroy(&mut self, ctx: &Context) {
        self.pipeline.destroy(ctx);
    }
}
