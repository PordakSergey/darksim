//! Graphics pipeline: полное описание того, как треугольники становятся пикселями.
//! Здесь общая часть. Какие pipeline нужны, решают проходы (scene_pass, shadow, post).

use std::io::Cursor;

use anyhow::Result;
use ash::vk;
use bytemuck::Pod;

use super::{context::Context, geometry::VertexInput, image::DEPTH_FORMAT};

/// Как новый цвет соединяется с уже нарисованным.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Blend {
    Replace,
    /// Прибавляется: так складывается ореол.
    Add,
    /// Накладывается с учётом непрозрачности: так рисуется текст.
    Alpha,
    /// То же, но цвет уже умножен на непрозрачность: так рисуется огонь.
    Over,
    /// Как `Over`, но само не светится и приглушает свечение за собой: дым.
    Veil,
}

/// Чем pipeline отличаются друг от друга.
pub struct PipelineDesc<'a> {
    pub vertex: &'a [u8],
    /// `None`: пишется только глубина.
    pub fragment: Option<&'a [u8]>,
    pub input: VertexInput,
    /// `None`: цвет не рисуется.
    pub color_format: Option<vk::Format>,
    pub blend: Blend,
    /// Проверять глубину, а непрозрачное ещё и записывает её.
    pub depth: bool,
    /// Немного отодвигать глубину. Нужно карте теней.
    pub depth_bias: bool,
    /// Не рисовать изнанку треугольников.
    pub cull_back: bool,
    pub set_layouts: &'a [vk::DescriptorSetLayout],
    /// Размер push constants в байтах и какой шейдер их читает.
    pub push: Option<(usize, vk::ShaderStageFlags)>,
}

pub struct Pipeline {
    pub handle: vk::Pipeline,
    pub layout: vk::PipelineLayout,
    push_stages: vk::ShaderStageFlags,
}

impl Pipeline {
    pub fn new(ctx: &Context, desc: &PipelineDesc) -> Result<Self> {
        unsafe {
            // Layout: какие внешние данные получают шейдеры.
            let push_ranges: Vec<_> = desc
                .push
                .iter()
                .map(|&(size, stages)| {
                    vk::PushConstantRange::default()
                        .stage_flags(stages)
                        .size(size as u32)
                })
                .collect();
            let layout = ctx.device.create_pipeline_layout(
                &vk::PipelineLayoutCreateInfo::default()
                    .set_layouts(desc.set_layouts)
                    .push_constant_ranges(&push_ranges),
                None,
            )?;

            let vertex = create_shader(ctx, desc.vertex)?;
            let fragment = desc
                .fragment
                .map(|code| create_shader(ctx, code))
                .transpose()?;
            let handle = create_pipeline(ctx, desc, layout, vertex, fragment);
            // После создания pipeline модули больше не нужны.
            ctx.device.destroy_shader_module(vertex, None);
            if let Some(fragment) = fragment {
                ctx.device.destroy_shader_module(fragment, None);
            }

            Ok(Self {
                handle: handle?,
                layout,
                push_stages: desc
                    .push
                    .map_or_else(Default::default, |(_, stages)| stages),
            })
        }
    }

    /// Включает pipeline: следующие команды рисования используют его.
    pub fn bind(&self, device: &ash::Device, cmd: vk::CommandBuffer) {
        unsafe { device.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, self.handle) };
    }

    /// Подключает буферы и картинки, которые читают шейдеры.
    pub fn bind_sets(
        &self,
        device: &ash::Device,
        cmd: vk::CommandBuffer,
        sets: &[vk::DescriptorSet],
    ) {
        unsafe {
            device.cmd_bind_descriptor_sets(
                cmd,
                vk::PipelineBindPoint::GRAPHICS,
                self.layout,
                0,
                sets,
                &[],
            );
        }
    }

    /// Push constants: маленький блок данных прямо в списке команд.
    pub fn push<T: Pod>(&self, device: &ash::Device, cmd: vk::CommandBuffer, data: &T) {
        unsafe {
            device.cmd_push_constants(
                cmd,
                self.layout,
                self.push_stages,
                0,
                bytemuck::bytes_of(data),
            );
        }
    }

    pub fn destroy(&mut self, ctx: &Context) {
        unsafe {
            ctx.device.destroy_pipeline(self.handle, None);
            ctx.device.destroy_pipeline_layout(self.layout, None);
        }
    }
}

unsafe fn create_shader(ctx: &Context, spirv: &[u8]) -> Result<vk::ShaderModule> {
    let code = ash::util::read_spv(&mut Cursor::new(spirv))?;
    let info = vk::ShaderModuleCreateInfo::default().code(&code);
    Ok(unsafe { ctx.device.create_shader_module(&info, None)? })
}

unsafe fn create_pipeline(
    ctx: &Context,
    desc: &PipelineDesc,
    layout: vk::PipelineLayout,
    vertex: vk::ShaderModule,
    fragment: Option<vk::ShaderModule>,
) -> Result<vk::Pipeline> {
    let mut stages = vec![
        vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::VERTEX)
            .module(vertex)
            .name(c"main"),
    ];
    if let Some(fragment) = fragment {
        stages.push(
            vk::PipelineShaderStageCreateInfo::default()
                .stage(vk::ShaderStageFlags::FRAGMENT)
                .module(fragment)
                .name(c"main"),
        );
    }

    let bindings = desc.input.bindings();
    let attributes = desc.input.attributes();
    let vertex_input = vk::PipelineVertexInputStateCreateInfo::default()
        .vertex_binding_descriptions(&bindings)
        .vertex_attribute_descriptions(&attributes);
    let input_assembly = vk::PipelineInputAssemblyStateCreateInfo::default()
        .topology(vk::PrimitiveTopology::TRIANGLE_LIST);

    // Размер области рисования задаётся в каждом кадре, поэтому при ресайзе
    // pipeline пересоздавать не нужно.
    let dynamic = vk::PipelineDynamicStateCreateInfo::default()
        .dynamic_states(&[vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR]);
    let viewport = vk::PipelineViewportStateCreateInfo::default()
        .viewport_count(1)
        .scissor_count(1);

    let rasterization = vk::PipelineRasterizationStateCreateInfo::default()
        .polygon_mode(vk::PolygonMode::FILL)
        .cull_mode(if desc.cull_back {
            vk::CullModeFlags::BACK
        } else {
            vk::CullModeFlags::NONE
        })
        .front_face(vk::FrontFace::COUNTER_CLOCKWISE)
        .depth_bias_enable(desc.depth_bias)
        // Чем круче поверхность к солнцу, тем больше отступ.
        .depth_bias_constant_factor(1.0)
        .depth_bias_slope_factor(1.5)
        .line_width(1.0);
    let multisample = vk::PipelineMultisampleStateCreateInfo::default()
        .rasterization_samples(vk::SampleCountFlags::TYPE_1);

    // Пиксель рисуется, только если он ближе уже нарисованного.
    let depth = vk::PipelineDepthStencilStateCreateInfo::default()
        .depth_test_enable(desc.depth)
        // Прозрачное глубину только проверяет: за ним должно быть видно.
        .depth_write_enable(desc.depth && desc.blend == Blend::Replace)
        .depth_compare_op(vk::CompareOp::LESS);

    let (source, destination) = match desc.blend {
        Blend::Replace | Blend::Add => (vk::BlendFactor::ONE, vk::BlendFactor::ONE),
        Blend::Alpha => (
            vk::BlendFactor::SRC_ALPHA,
            vk::BlendFactor::ONE_MINUS_SRC_ALPHA,
        ),
        Blend::Over | Blend::Veil => (vk::BlendFactor::ONE, vk::BlendFactor::ONE_MINUS_SRC_ALPHA),
    };
    // В альфа-канале картинки лежит сила свечения, по ней строится ореол.
    let glow_source = if desc.blend == Blend::Veil {
        vk::BlendFactor::ZERO
    } else {
        source
    };
    let color_formats: Vec<_> = desc.color_format.into_iter().collect();
    let blend_attachments: Vec<_> = color_formats
        .iter()
        .map(|_| {
            vk::PipelineColorBlendAttachmentState::default()
                .color_write_mask(vk::ColorComponentFlags::RGBA)
                .blend_enable(desc.blend != Blend::Replace)
                .src_color_blend_factor(source)
                .dst_color_blend_factor(destination)
                .color_blend_op(vk::BlendOp::ADD)
                .src_alpha_blend_factor(glow_source)
                .dst_alpha_blend_factor(destination)
                .alpha_blend_op(vk::BlendOp::ADD)
        })
        .collect();
    let blend = vk::PipelineColorBlendStateCreateInfo::default().attachments(&blend_attachments);

    // Dynamic rendering: вместо VkRenderPass указываем только форматы картинок.
    let mut rendering =
        vk::PipelineRenderingCreateInfo::default().color_attachment_formats(&color_formats);
    if desc.depth {
        rendering = rendering.depth_attachment_format(DEPTH_FORMAT);
    }

    let info = vk::GraphicsPipelineCreateInfo::default()
        .stages(&stages)
        .vertex_input_state(&vertex_input)
        .input_assembly_state(&input_assembly)
        .viewport_state(&viewport)
        .rasterization_state(&rasterization)
        .multisample_state(&multisample)
        .depth_stencil_state(&depth)
        .color_blend_state(&blend)
        .dynamic_state(&dynamic)
        .layout(layout)
        .push_next(&mut rendering);
    let pipelines = unsafe {
        ctx.device
            .create_graphics_pipelines(vk::PipelineCache::null(), &[info], None)
            .map_err(|(_, error)| error)?
    };
    Ok(pipelines[0])
}
