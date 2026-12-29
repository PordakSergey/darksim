//! Обработка готовой картинки: ореол вокруг магии и вывод в окно.
//!
//! Ореол (bloom): берём только светящиеся пиксели, несколько раз уменьшаем
//! картинку вдвое, затем увеличиваем обратно, складывая все размеры.
//! Это намного дешевле, чем размывать большую картинку напрямую.

use anyhow::Result;
use ash::vk;
use bytemuck::{Pod, Zeroable};

use crate::world::Scene;

use super::{
    context::Context,
    descriptors::{self, TEXTURE},
    geometry::VertexInput,
    image::{HDR_FORMAT, State, transition},
    pipeline::{Blend, Pipeline, PipelineDesc},
    targets::Targets,
};

const FULLSCREEN: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/fullscreen.vert.spv"));
const DOWN: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/bloom_down.frag.spv"));
const UP: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/bloom_up.frag.spv"));
const COMPOSITE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/composite.frag.spv"));

/// Совпадает с `Push` в `bloom_down.frag`. `bloom_up.frag` читает только начало.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Push {
    texel: [f32; 2],
    only_glow: f32,
}

impl Push {
    fn new(source: vk::Extent2D, only_glow: bool) -> Self {
        Self {
            texel: [1.0 / source.width as f32, 1.0 / source.height as f32],
            only_glow: f32::from(only_glow),
        }
    }
}

/// Совпадает с `Push` в `composite.frag`.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct CompositePush {
    smoothing: f32,
    /// Сила жары и время, по которому дрожит воздух.
    heat: f32,
    seconds: f32,
}

impl CompositePush {
    pub fn new(smoothing: bool, scene: &Scene) -> Self {
        Self {
            smoothing: f32::from(smoothing),
            heat: scene.weather.heat,
            seconds: scene.wind.seconds(),
        }
    }
}

pub struct PostProcess {
    pub set_layout: vk::DescriptorSetLayout,
    pub sampler: vk::Sampler,
    down: Pipeline,
    up: Pipeline,
    composite: Pipeline,
}

impl PostProcess {
    /// `output_format`: формат картинок окна.
    pub fn new(ctx: &Context, output_format: vk::Format) -> Result<Self> {
        let set_layout =
            descriptors::create_layout(ctx, &[(TEXTURE, vk::ShaderStageFlags::FRAGMENT)])?;
        // LINEAR: между пикселями плавный переход. За краем повторяется крайний пиксель.
        let sampler_info = vk::SamplerCreateInfo::default()
            .mag_filter(vk::Filter::LINEAR)
            .min_filter(vk::Filter::LINEAR)
            .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_EDGE)
            .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_EDGE);
        let sampler = unsafe { ctx.device.create_sampler(&sampler_info, None)? };

        let pipeline = |fragment, format, blend, set_layouts: &[_], push| {
            Pipeline::new(
                ctx,
                &PipelineDesc {
                    vertex: FULLSCREEN,
                    fragment: Some(fragment),
                    input: VertexInput::None,
                    color_format: Some(format),
                    blend,
                    depth: false,
                    depth_bias: false,
                    cull_back: false,
                    set_layouts,
                    push,
                },
            )
        };
        let push = Some((size_of::<Push>(), vk::ShaderStageFlags::FRAGMENT));
        Ok(Self {
            down: pipeline(DOWN, HDR_FORMAT, Blend::Replace, &[set_layout], push)?,
            up: pipeline(UP, HDR_FORMAT, Blend::Add, &[set_layout], push)?,
            composite: pipeline(
                COMPOSITE,
                output_format,
                Blend::Replace,
                &[set_layout, set_layout],
                Some((size_of::<CompositePush>(), vk::ShaderStageFlags::FRAGMENT)),
            )?,
            set_layout,
            sampler,
        })
    }

    /// Строит ореол по готовой сцене.
    pub fn record_bloom(&self, device: &ash::Device, cmd: vk::CommandBuffer, targets: &Targets) {
        let bloom = &targets.bloom;
        let levels = bloom.views.len();

        // Вниз: сцена -> 0 -> 1 -> 2 ...
        self.down.bind(device, cmd);
        for level in 0..levels {
            let (set, push) = if level == 0 {
                (targets.hdr_set, Push::new(targets.hdr.extent, true))
            } else {
                let source = level - 1;
                let push = Push::new(bloom.mip_extent(source), false);
                (targets.bloom_sets[source], push)
            };
            let start = bloom.barrier(level..level + 1, State::SAMPLED.discarded(), State::COLOR);
            transition(device, cmd, &[start]);
            self.down.bind_sets(device, cmd, &[set]);
            self.down.push(device, cmd, &push);
            draw_fullscreen(
                device,
                cmd,
                bloom.views[level],
                bloom.mip_extent(level),
                vk::AttachmentLoadOp::DONT_CARE,
            );
            let finish = bloom.barrier(level..level + 1, State::COLOR, State::SAMPLED);
            transition(device, cmd, &[finish]);
        }

        // Вверх: ... 2 -> 1 -> 0, прибавляя к тому, что уже есть.
        self.up.bind(device, cmd);
        for level in (0..levels - 1).rev() {
            let source = level + 1;
            let start = bloom.barrier(level..level + 1, State::SAMPLED, State::COLOR);
            transition(device, cmd, &[start]);
            self.up
                .bind_sets(device, cmd, &[targets.bloom_sets[source]]);
            self.up
                .push(device, cmd, &Push::new(bloom.mip_extent(source), false));
            draw_fullscreen(
                device,
                cmd,
                bloom.views[level],
                bloom.mip_extent(level),
                vk::AttachmentLoadOp::LOAD,
            );
            let finish = bloom.barrier(level..level + 1, State::COLOR, State::SAMPLED);
            transition(device, cmd, &[finish]);
        }
    }

    /// Складывает сцену с ореолом в `output` и, если нужно, сглаживает края.
    /// Текст рисуется позже, поэтому остаётся чётким. Картинка уже должна быть
    /// в состоянии `State::COLOR`.
    pub fn record_composite(
        &self,
        device: &ash::Device,
        cmd: vk::CommandBuffer,
        targets: &Targets,
        output: vk::ImageView,
        // Размер окна. Картинка мира бывает меньше, тогда она растягивается.
        window: vk::Extent2D,
        push: CompositePush,
    ) {
        self.composite.bind(device, cmd);
        self.composite
            .bind_sets(device, cmd, &[targets.hdr_set, targets.bloom_sets[0]]);
        self.composite.push(device, cmd, &push);
        draw_fullscreen(device, cmd, output, window, vk::AttachmentLoadOp::DONT_CARE);
    }

    pub fn destroy(&mut self, ctx: &Context) {
        self.down.destroy(ctx);
        self.up.destroy(ctx);
        self.composite.destroy(ctx);
        unsafe {
            ctx.device.destroy_sampler(self.sampler, None);
            ctx.device
                .destroy_descriptor_set_layout(self.set_layout, None);
        }
    }
}

/// Закрашивает картинку целиком текущим pipeline.
fn draw_fullscreen(
    device: &ash::Device,
    cmd: vk::CommandBuffer,
    view: vk::ImageView,
    extent: vk::Extent2D,
    load: vk::AttachmentLoadOp,
) {
    let area = vk::Rect2D::default().extent(extent);
    let color = [vk::RenderingAttachmentInfo::default()
        .image_view(view)
        .image_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
        .load_op(load)
        .store_op(vk::AttachmentStoreOp::STORE)];
    let viewport = vk::Viewport {
        x: 0.0,
        y: 0.0,
        width: extent.width as f32,
        height: extent.height as f32,
        min_depth: 0.0,
        max_depth: 1.0,
    };
    unsafe {
        device.cmd_begin_rendering(
            cmd,
            &vk::RenderingInfo::default()
                .render_area(area)
                .layer_count(1)
                .color_attachments(&color),
        );
        device.cmd_set_viewport(cmd, 0, &[viewport]);
        device.cmd_set_scissor(cmd, 0, &[area]);
        device.cmd_draw(cmd, 3, 1, 0, 0);
        device.cmd_end_rendering(cmd);
    }
}
