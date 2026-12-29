//! Карта теней.
//!
//! Сначала рисуем сцену «глазами солнца» (ночью луны) и запоминаем только расстояния.
//! Потом, рисуя обычную картинку, для каждого пикселя спрашиваем: видит ли
//! солнце эту точку, или ближе к нему есть что-то ещё? Если есть, точка в тени.

use anyhow::Result;
use ash::vk;
use bytemuck::{Pod, Zeroable};
use glam::{
    Mat4, Vec3,
    camera::rh::{proj::directx::orthographic, view::look_to_mat4},
};

use super::{
    context::Context,
    geometry::{Geometry, VertexInput},
    image::{DEPTH_FORMAT, Image, State, transition},
    pipeline::{Blend, Pipeline, PipelineDesc},
};
use crate::world::map::MAP_LENGTH;

/// Сторона карты теней в пикселях. Больше: чётче тени и больше памяти.
const SIZE: u32 = 4096;
/// Запас вдоль луча, метры. Когда солнце у горизонта, тень тянется издалека,
/// и то, что её отбрасывает, тоже должно попасть в карту теней.
const DEPTH_MARGIN: f32 = 40.0;

const VERTEX_SHADER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/shadow.vert.spv"));
const LEAFY_SHADER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/shadow_foliage.frag.spv"));

/// Совпадает с `Push` в `shadow.vert`.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct ShadowPush {
    pub sun_view_proj: [[f32; 4]; 4],
    pub wind: [f32; 4],
    /// Опавшие листья тени не отбрасывают.
    pub weather: [f32; 4],
}

pub struct ShadowMap {
    pub image: Image,
    pub sampler: vk::Sampler,
    pipeline: Pipeline,
    /// То же, но с просветами между листьями.
    leafy: Pipeline,
}

impl ShadowMap {
    pub fn new(ctx: &mut Context) -> Result<Self> {
        let extent = vk::Extent2D {
            width: SIZE,
            height: SIZE,
        };
        let usage = vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT | vk::ImageUsageFlags::SAMPLED;
        let image = Image::new(ctx, "карта теней", DEPTH_FORMAT, extent, 1, usage)?;
        let pipeline = |ctx: &Context, fragment| {
            Pipeline::new(
                ctx,
                &PipelineDesc {
                    vertex: VERTEX_SHADER,
                    fragment,
                    input: VertexInput::Position,
                    color_format: None,
                    blend: Blend::Replace,
                    depth: true,
                    depth_bias: true,
                    // Здесь картинка не перевёрнута по Y, и лицевая сторона поменялась
                    // бы с изнанкой. Проще рисовать обе. А у листвы обе стороны
                    // уже есть в модели, и второй раз она рисовалась бы зря.
                    cull_back: fragment.is_some(),
                    set_layouts: &[],
                    push: Some((size_of::<ShadowPush>(), vk::ShaderStageFlags::VERTEX)),
                },
            )
        };
        Ok(Self {
            image,
            sampler: create_sampler(ctx)?,
            pipeline: pipeline(ctx, None)?,
            leafy: pipeline(ctx, Some(LEAFY_SHADER))?,
        })
    }

    pub fn record(
        &self,
        device: &ash::Device,
        cmd: vk::CommandBuffer,
        push: &ShadowPush,
        geometry: &Geometry,
    ) {
        let start = self
            .image
            .barrier(0..1, State::SAMPLED.discarded(), State::DEPTH);
        transition(device, cmd, &[start]);

        let area = vk::Rect2D::default().extent(self.image.extent);
        let depth = vk::RenderingAttachmentInfo::default()
            .image_view(self.image.views[0])
            .image_layout(vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL)
            .load_op(vk::AttachmentLoadOp::CLEAR)
            .store_op(vk::AttachmentStoreOp::STORE)
            .clear_value(vk::ClearValue {
                depth_stencil: vk::ClearDepthStencilValue {
                    depth: 1.0,
                    stencil: 0,
                },
            });
        let viewport = vk::Viewport {
            x: 0.0,
            y: 0.0,
            width: SIZE as f32,
            height: SIZE as f32,
            min_depth: 0.0,
            max_depth: 1.0,
        };
        unsafe {
            device.cmd_begin_rendering(
                cmd,
                &vk::RenderingInfo::default()
                    .render_area(area)
                    .layer_count(1)
                    .depth_attachment(&depth),
            );
            self.pipeline.bind(device, cmd);
            device.cmd_set_viewport(cmd, 0, &[viewport]);
            device.cmd_set_scissor(cmd, 0, &[area]);
            self.pipeline.push(device, cmd, push);
            geometry.draw_casters(device, cmd);
            self.leafy.bind(device, cmd);
            self.leafy.push(device, cmd, push);
            geometry.draw_leafy_casters(device, cmd);
            device.cmd_end_rendering(cmd);
        }

        let finish = self.image.barrier(0..1, State::DEPTH, State::SAMPLED);
        transition(device, cmd, &[finish]);
    }

    pub fn destroy(&mut self, ctx: &mut Context) {
        self.pipeline.destroy(ctx);
        self.leafy.destroy(ctx);
        unsafe { ctx.device.destroy_sampler(self.sampler, None) };
        self.image.destroy(ctx);
    }
}

/// Sampler, который не читает глубину, а сразу сравнивает её с нашей.
fn create_sampler(ctx: &Context) -> Result<vk::Sampler> {
    let properties = unsafe {
        ctx.instance
            .get_physical_device_format_properties(ctx.physical_device, DEPTH_FORMAT)
    };
    // LINEAR смешивает четыре соседних сравнения: край тени мягче.
    let linear = properties
        .optimal_tiling_features
        .contains(vk::FormatFeatureFlags::SAMPLED_IMAGE_FILTER_LINEAR);
    let filter = if linear {
        vk::Filter::LINEAR
    } else {
        vk::Filter::NEAREST
    };
    let info = vk::SamplerCreateInfo::default()
        .mag_filter(filter)
        .min_filter(filter)
        .compare_enable(true)
        .compare_op(vk::CompareOp::LESS_OR_EQUAL)
        // За краем карты теней глубина 1, то есть там всегда светло.
        .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_BORDER)
        .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_BORDER)
        .border_color(vk::BorderColor::FLOAT_OPAQUE_WHITE);
    Ok(unsafe { ctx.device.create_sampler(&info, None)? })
}

/// Матрица «мир глазами солнца» и размер одного пикселя карты теней в метрах.
///
/// Чем ближе камера, тем меньшую область накрываем: пикселей всегда 4096,
/// и на меньшей площади тени чётче.
pub fn sun_matrix(to_sun: Vec3, target: Vec3, distance: f32) -> (Mat4, f32) {
    // Половина диагонали карты: круг такого радиуса накрывает её целиком.
    let whole_map = MAP_LENGTH / 2.0 * std::f32::consts::SQRT_2;
    // Радиус меняется ступенями. Иначе тени дрожали бы при каждом зуме.
    let step = (distance * 1.6).log2() * 2.0;
    let radius = (step.ceil() / 2.0).exp2();
    let (radius, center) = if radius >= whole_map {
        (whole_map, Vec3::ZERO)
    } else {
        (radius, target)
    };
    let texel = 2.0 * radius / SIZE as f32;

    // Сдвигаем область только на целые пиксели, иначе края теней
    // «кипели» бы при движении камеры.
    let rotation = look_to_mat4(Vec3::ZERO, -to_sun, Vec3::Y);
    let mut view_center = rotation.transform_point3(center);
    view_center.x = (view_center.x / texel).round() * texel;
    view_center.y = (view_center.y / texel).round() * texel;

    // Лучи солнца параллельны, поэтому проекция без перспективы.
    let depth = radius + DEPTH_MARGIN;
    let projection = orthographic(-radius, radius, -radius, radius, 0.0, 2.0 * depth);
    let view = Mat4::from_translation(Vec3::new(0.0, 0.0, -depth) - view_center) * rotation;
    (projection * view, texel)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn to_sun() -> Vec3 {
        Vec3::new(0.75, 0.8, 0.35).normalize()
    }

    #[test]
    fn far_view_covers_the_whole_map() {
        let (matrix, _) = sun_matrix(to_sun(), Vec3::new(30.0, 0.0, -20.0), 100.0);
        let half = MAP_LENGTH / 2.0;
        for x in [-half, half] {
            for z in [-half, half] {
                for y in [0.0, 5.0] {
                    let p = matrix.project_point3(Vec3::new(x, y, z));
                    // Верхушка в самом углу карты может чуть выступать: там море.
                    assert!(p.x.abs() <= 1.06 && p.y.abs() <= 1.06, "{p}");
                    assert!((0.0..=1.0).contains(&p.z), "{p}");
                }
            }
        }
    }

    #[test]
    fn close_view_is_centered_and_sharper() {
        let target = Vec3::new(30.0, 0.0, -20.0);
        let (matrix, texel) = sun_matrix(to_sun(), target, 10.0);
        let (_, far_texel) = sun_matrix(to_sun(), target, 100.0);
        assert!(texel < far_texel / 3.0);
        let center = matrix.project_point3(target);
        assert!(center.truncate().abs().max_element() < 0.001, "{center}");
    }

    #[test]
    fn closer_to_the_sun_means_smaller_depth() {
        let (matrix, _) = sun_matrix(to_sun(), Vec3::ZERO, 20.0);
        let ground = matrix.project_point3(Vec3::ZERO);
        let above = matrix.project_point3(to_sun() * 3.0);
        assert!(above.z < ground.z);
        assert!((above - ground).truncate().length() < 1e-4);
    }

    /// При движении камеры узор пикселей остаётся на месте.
    #[test]
    fn moving_the_camera_shifts_by_whole_pixels() {
        let position = |target| {
            let (matrix, _) = sun_matrix(to_sun(), target, 20.0);
            matrix.project_point3(Vec3::ONE).truncate() * SIZE as f32 / 2.0
        };
        let shift = position(Vec3::new(3.3, 0.0, 1.7)) - position(Vec3::ZERO);
        assert!(
            (shift - shift.round()).abs().max_element() < 0.02,
            "{shift}"
        );
        assert!(shift.length() > 1.0);
    }
}
