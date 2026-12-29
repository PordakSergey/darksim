//! Дым из труб и над кострами. Как и у огня, моделей у него нет, клубы
//! считает `shaders/smoke.vert`.

use anyhow::Result;
use ash::vk;
use bytemuck::{Pod, Zeroable};
use glam::Vec3;

use super::{
    context::Context,
    geometry::VertexInput,
    image::HDR_FORMAT,
    pipeline::{Blend, Pipeline, PipelineDesc},
    roof::Roofs,
};
use crate::world::{Camera, Scene};

const VERTEX_SHADER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/smoke.vert.spv"));
const FRAGMENT_SHADER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/smoke.frag.spv"));

/// Клубов у одного дымка. Совпадает с `PUFFS` в `smoke.vert`.
const PUFFS: u32 = 30;
/// Больше дымков за кадр не рисуем, только ближайшие.
const LIMIT: usize = 32;

/// Совпадает с `Push` в `smoke.vert`.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct SmokePush {
    place: [f32; 4],
    shape: [f32; 4],
}

/// Откуда сейчас идёт дым, от дальних к ближним.
pub fn collect(scene: &Scene, roofs: &Roofs, camera: &Camera) -> Vec<SmokePush> {
    let hearths = scene.fires().filter(|fire| fire.is_hearth);
    let mut smokes: Vec<(Vec3, SmokePush)> = hearths
        .filter_map(|fire| {
            // Под крышей дым выходит в трубу. Если крышу спрятали, чтобы
            // заглянуть в дом, дым её не заменяет.
            let (place, thickness, is_open) = match roofs.chimney(fire.tile) {
                Some((top, visibility)) => (top, visibility, 0.0),
                None if scene.structures().roof(fire.tile).is_some() => return None,
                None => (fire.place + Vec3::Y * fire.height * 0.75, 0.75, 1.0),
            };
            let push = SmokePush {
                place: place.extend(thickness * fire.power).to_array(),
                shape: [fire.seed, is_open, 0.0, 0.0],
            };
            (thickness > 0.01).then_some((place, push))
        })
        .collect();
    let eye = camera.position();
    let distance = |place: &Vec3| place.distance_squared(eye);
    smokes.sort_by(|(a, _), (b, _)| distance(a).total_cmp(&distance(b)));
    smokes.truncate(LIMIT);
    smokes.into_iter().rev().map(|(_, push)| push).collect()
}

pub struct SmokePass {
    pipeline: Pipeline,
}

impl SmokePass {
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
                push: Some((size_of::<SmokePush>(), vk::ShaderStageFlags::VERTEX)),
            },
        )?;
        Ok(Self { pipeline })
    }

    /// Рисует дым поверх всего, даже огня: он поднимается над ним.
    pub fn draw(
        &self,
        device: &ash::Device,
        cmd: vk::CommandBuffer,
        scene_set: vk::DescriptorSet,
        smokes: &[SmokePush],
    ) {
        if smokes.is_empty() {
            return;
        }
        self.pipeline.bind(device, cmd);
        self.pipeline.bind_sets(device, cmd, &[scene_set]);
        for smoke in smokes {
            self.pipeline.push(device, cmd, smoke);
            unsafe { device.cmd_draw(cmd, PUFFS * 6, 1, 0, 0) };
        }
    }

    pub fn destroy(&mut self, ctx: &Context) {
        self.pipeline.destroy(ctx);
    }
}
