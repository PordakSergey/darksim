//! Вода.
//!
//! Чтобы в ней отражались деревья и скалы, мир рисуется дважды: сначала
//! зеркально, как если бы камера смотрела из-под воды, в отдельную картинку,
//! а потом обычно. Шейдер воды берёт из первой картинки отражение.

use anyhow::Result;
use ash::vk;

use super::{
    context::Context,
    descriptors::{self, TEXTURE},
    geometry::VertexInput,
    image::HDR_FORMAT,
    map_texture::MapTexture,
    pipeline::{Blend, Pipeline, PipelineDesc},
};
use crate::world::map::{Map, Relief, WaterInfo, shore_distance};

const VERTEX_SHADER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/water.vert.spv"));
const FRAGMENT_SHADER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/water.frag.spv"));

pub struct Water {
    shore: MapTexture,
    /// Где озеро, где река и куда она течёт.
    kinds: MapTexture,
    set_layout: vk::DescriptorSetLayout,
    pool: vk::DescriptorPool,
    /// Таблица шейдера: отражение, расстояние до берега и вид воды.
    set: vk::DescriptorSet,
    pipeline: Pipeline,
}

impl Water {
    /// `scene_layout`: таблица с общими данными кадра, та же, что у всего мира.
    pub fn new(
        ctx: &mut Context,
        pool: vk::CommandPool,
        scene_layout: vk::DescriptorSetLayout,
    ) -> Result<Self> {
        let shore = MapTexture::new(ctx, pool, "расстояние до берега")?;
        let fragment = vk::ShaderStageFlags::FRAGMENT;
        let kinds = MapTexture::with_channels(ctx, pool, "вид воды", 4)?;
        let set_layout = descriptors::create_layout(ctx, &[(TEXTURE, fragment); 3])?;
        let (descriptor_pool, sets) = descriptors::create_sets(ctx, set_layout, &[TEXTURE; 3], 1)?;
        let pipeline = Pipeline::new(
            ctx,
            &PipelineDesc {
                vertex: VERTEX_SHADER,
                fragment: Some(FRAGMENT_SHADER),
                input: VertexInput::None,
                color_format: Some(HDR_FORMAT),
                blend: Blend::Replace,
                depth: true,
                depth_bias: false,
                cull_back: false,
                set_layouts: &[scene_layout, set_layout],
                push: None,
            },
        )?;
        let water = Self {
            shore,
            kinds,
            set_layout,
            pool: descriptor_pool,
            set: sets[0],
            pipeline,
        };
        water.write_textures(ctx);
        Ok(water)
    }

    fn write_textures(&self, ctx: &Context) {
        for (binding, texture) in [(1, &self.shore), (2, &self.kinds)] {
            let view = texture.image.views[0];
            descriptors::write_texture(ctx, self.set, binding, view, texture.sampler);
        }
    }

    /// Видеокарта не должна рисовать в этот момент.
    pub fn set_map(
        &mut self,
        ctx: &mut Context,
        pool: vk::CommandPool,
        map: &Map,
        relief: &Relief,
    ) -> Result<()> {
        let is_new = self.shore.resize(ctx, pool, relief.steps())?;
        if self.kinds.resize(ctx, pool, map.side())? || is_new {
            self.write_textures(ctx);
        }
        let kinds: Vec<u8> = map.waters().info().iter().flat_map(pack).collect();
        self.kinds.write(ctx, pool, &kinds)?;
        self.shore.write(ctx, pool, &shore_distance(relief))
    }

    /// Подключает картинку с отражением. Она меняется при каждом ресайзе.
    /// Видеокарта не должна рисовать в этот момент.
    pub fn set_reflection(&self, ctx: &Context, view: vk::ImageView) {
        descriptors::write_texture(ctx, self.set, 0, view, self.shore.sampler);
    }

    /// Рисует море внутри основного прохода, после всего остального: то, что
    /// закрыто берегом, видеокарта отбросит, не считая.
    pub fn draw(&self, device: &ash::Device, cmd: vk::CommandBuffer, scene_set: vk::DescriptorSet) {
        self.pipeline.bind(device, cmd);
        self.pipeline.bind_sets(device, cmd, &[scene_set, self.set]);
        unsafe { device.cmd_draw(cmd, 6, 1, 0, 0) };
    }

    pub fn destroy(&mut self, ctx: &mut Context) {
        self.pipeline.destroy(ctx);
        unsafe {
            ctx.device.destroy_descriptor_pool(self.pool, None);
            ctx.device
                .destroy_descriptor_set_layout(self.set_layout, None);
        }
        self.shore.destroy(ctx);
        self.kinds.destroy(ctx);
    }
}

/// Пиксель картинки: течение (от -1 до 1 в одном байте), озеро, брод.
/// Распаковывает `shaders/water.frag`.
fn pack(water: &WaterInfo) -> [u8; 4] {
    let byte = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    let signed = |value: f32| byte(value * 0.5 + 0.5);
    [
        signed(water.flow.x),
        signed(water.flow.y),
        byte(water.inland),
        byte(water.ford),
    ]
}
