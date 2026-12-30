//! Основной проход: рисует мир с тенями и светом в промежуточную картинку.

use anyhow::Result;
use ash::vk;

use super::{
    context::Context,
    descriptors::{self, TEXTURE, UNIFORM},
    fire::{FirePass, FirePush},
    geometry::{Geometry, VertexInput},
    image::{HDR_FORMAT, Image, State, transition},
    pipeline::{Blend, Pipeline, PipelineDesc},
    rain::{Rain, RainPass},
    smoke::{SmokePass, SmokePush},
    water::Water,
};

const VERTEX_SHADER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/scene.vert.spv"));
const FRAGMENT_SHADER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/scene.frag.spv"));

/// Что в таблице шейдера: общие данные кадра, карта теней, преграды для света,
/// закрытые постройками клетки, сумрак под крышами.
pub const SET_KINDS: [vk::DescriptorType; 5] = [UNIFORM, TEXTURE, TEXTURE, TEXTURE, TEXTURE];

/// Откуда смотрим и куда рисуем.
pub struct View<'a> {
    pub color: &'a Image,
    pub depth: &'a Image,
    /// Таблица с данными кадра для этой камеры.
    pub set: vk::DescriptorSet,
    /// Отражение в воде, а не обычный вид.
    pub is_mirror: bool,
}

/// То, чего нет в отражении: рисуется в конце, поверх мира.
pub struct Extras<'a> {
    pub water: &'a Water,
    pub fire: &'a FirePass,
    pub fires: &'a [FirePush],
    pub smoke: &'a SmokePass,
    pub smokes: &'a [SmokePush],
    pub rain_pass: &'a RainPass,
    pub rain: &'a Rain,
}

pub struct ScenePass {
    pub set_layout: vk::DescriptorSetLayout,
    pipeline: Pipeline,
    /// То же для травы, но видны обе стороны: травинка это плоский листок.
    grass_pipeline: Pipeline,
}

impl ScenePass {
    pub fn new(ctx: &Context) -> Result<Self> {
        let both = vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT;
        let fragment = vk::ShaderStageFlags::FRAGMENT;
        let set_layout = descriptors::create_layout(
            ctx,
            &[
                (UNIFORM, both),
                (TEXTURE, fragment),
                (TEXTURE, fragment),
                (TEXTURE, both),
                (TEXTURE, fragment),
            ],
        )?;
        let pipeline = |cull_back| {
            Pipeline::new(
                ctx,
                &PipelineDesc {
                    vertex: VERTEX_SHADER,
                    fragment: Some(FRAGMENT_SHADER),
                    input: VertexInput::Full,
                    color_format: Some(HDR_FORMAT),
                    blend: Blend::Replace,
                    depth: true,
                    depth_bias: false,
                    cull_back,
                    set_layouts: &[set_layout],
                    push: None,
                },
            )
        };
        Ok(Self {
            set_layout,
            pipeline: pipeline(true)?,
            grass_pipeline: pipeline(false)?,
        })
    }

    pub fn record(
        &self,
        device: &ash::Device,
        cmd: vk::CommandBuffer,
        view: &View,
        sky_color: [f32; 4],
        geometry: Option<&Geometry>,
        extras: Option<Extras>,
    ) {
        // Картинки общие для всех кадров: барьер ждёт, пока прошлый кадр
        // закончит с ними. Старое содержимое не нужно, мы всё закрасим.
        transition(
            device,
            cmd,
            &[
                view.color
                    .barrier(0..1, State::SAMPLED.discarded(), State::COLOR),
                view.depth
                    .barrier(0..1, State::DEPTH.discarded(), State::DEPTH),
            ],
        );

        // Небо вместо старого цвета. Прозрачность 0: небо не светится.
        let [r, g, b, _] = sky_color;
        let color = [vk::RenderingAttachmentInfo::default()
            .image_view(view.color.views[0])
            .image_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
            .load_op(vk::AttachmentLoadOp::CLEAR)
            .store_op(vk::AttachmentStoreOp::STORE)
            .clear_value(vk::ClearValue {
                color: vk::ClearColorValue {
                    float32: [r, g, b, 0.0],
                },
            })];
        // Глубина 1.0: самое далёкое.
        let depth = vk::RenderingAttachmentInfo::default()
            .image_view(view.depth.views[0])
            .image_layout(vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL)
            .load_op(vk::AttachmentLoadOp::CLEAR)
            .store_op(vk::AttachmentStoreOp::DONT_CARE)
            .clear_value(vk::ClearValue {
                depth_stencil: vk::ClearDepthStencilValue {
                    depth: 1.0,
                    stencil: 0,
                },
            });

        let extent = view.color.extent;
        let area = vk::Rect2D::default().extent(extent);
        // В Vulkan ось Y экрана направлена вниз, а у нас вверх.
        // Отрицательная высота переворачивает картинку.
        // Зеркальную сцену не переворачиваем: зеркало уже поменяло местами
        // лицевые стороны и изнанки, и второй переворот возвращает их обратно.
        let height = extent.height as f32;
        let (y, height) = if view.is_mirror {
            (0.0, height)
        } else {
            (height, -height)
        };
        let viewport = vk::Viewport {
            x: 0.0,
            y,
            width: extent.width as f32,
            height,
            min_depth: 0.0,
            max_depth: 1.0,
        };
        unsafe {
            device.cmd_begin_rendering(
                cmd,
                &vk::RenderingInfo::default()
                    .render_area(area)
                    .layer_count(1)
                    .color_attachments(&color)
                    .depth_attachment(&depth),
            );
            self.pipeline.bind(device, cmd);
            self.pipeline.bind_sets(device, cmd, &[view.set]);
            device.cmd_set_viewport(cmd, 0, &[viewport]);
            device.cmd_set_scissor(cmd, 0, &[area]);
            if let Some(geometry) = geometry {
                geometry.draw(device, cmd);
            }
            if let Some(geometry) = geometry.filter(|_| !view.is_mirror) {
                self.grass_pipeline.bind(device, cmd);
                self.grass_pipeline.bind_sets(device, cmd, &[view.set]);
                geometry.draw_grass(device, cmd);
            }
            if let Some(extras) = extras {
                extras.water.draw(device, cmd, view.set);
                extras.fire.draw(device, cmd, view.set, extras.fires);
                extras.smoke.draw(device, cmd, view.set, extras.smokes);
                extras.rain_pass.draw(device, cmd, view.set, extras.rain);
            }
            device.cmd_end_rendering(cmd);
        }

        let finish = view.color.barrier(0..1, State::COLOR, State::SAMPLED);
        transition(device, cmd, &[finish]);
    }

    pub fn destroy(&mut self, ctx: &Context) {
        self.pipeline.destroy(ctx);
        self.grass_pipeline.destroy(ctx);
        unsafe {
            ctx.device
                .destroy_descriptor_set_layout(self.set_layout, None);
        }
    }
}
