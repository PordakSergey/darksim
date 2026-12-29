//! Вывод текста поверх готовой картинки.

mod atlas;

use anyhow::Result;
use ash::vk;
use bytemuck::{Pod, Zeroable};
use glam::Vec2;

use super::{
    context::Context,
    descriptors::{self, TEXTURE},
    geometry::VertexInput,
    image::Image,
    pipeline::{Blend, Pipeline, PipelineDesc},
    upload::write_image,
};
use crate::ui::{Curtain, Look, Panel, Rect, Tone, Ui, Widget};
use atlas::Atlas;

const VERTEX_SHADER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/text.vert.spv"));
const FRAGMENT_SHADER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/text.frag.spv"));

/// Высота строки в пикселях при масштабе экрана 100%.
const FONT_SIZE: f32 = 18.0;

const BACKGROUND: [f32; 4] = [0.006, 0.007, 0.010, 0.72];
/// Затемнение игры под меню.
const DIM: [f32; 4] = [0.0, 0.0, 0.0, 0.55];
/// Полоса под выбранной строкой.
const SELECTION: [f32; 4] = [0.30, 0.13, 0.02, 0.85];
/// Экран загрузки: почти чёрный, холодный.
const CURTAIN: [f32; 4] = [0.004, 0.005, 0.007, 1.0];
const BAR: [f32; 4] = [0.45, 0.17, 0.03, 1.0];
const BUTTON: [f32; 4] = [0.018, 0.016, 0.015, 0.92];
const BUTTON_HOVERED: [f32; 4] = [0.060, 0.045, 0.032, 0.95];
const BUTTON_BORDER: [f32; 4] = [0.085, 0.066, 0.050, 0.95];
const BUTTON_BORDER_LIGHT: [f32; 4] = [0.42, 0.22, 0.08, 1.0];

/// Прямоугольник с буквой. Порядок полей совпадает с `text.vert`.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Debug)]
pub struct Glyph {
    /// Левый верхний угол и размер в пикселях.
    pub rect: [f32; 4],
    /// То же самое в атласе.
    pub uv: [f32; 4],
    pub color: [f32; 4],
}

pub struct TextPass {
    atlas: Atlas,
    image: Image,
    sampler: vk::Sampler,
    set_layout: vk::DescriptorSetLayout,
    pool: vk::DescriptorPool,
    set: vk::DescriptorSet,
    pipeline: Pipeline,
}

impl TextPass {
    /// `scale`: масштаб экрана в настройках системы (1.0, 1.5 и так далее).
    pub fn new(
        ctx: &mut Context,
        pool: vk::CommandPool,
        output_format: vk::Format,
        scale: f32,
    ) -> Result<Self> {
        let atlas = Atlas::new(FONT_SIZE * scale)?;
        let image = Image::new(
            ctx,
            "буквы",
            vk::Format::R8_UNORM,
            vk::Extent2D {
                width: atlas.width as u32,
                height: atlas.height as u32,
            },
            1,
            vk::ImageUsageFlags::TRANSFER_DST | vk::ImageUsageFlags::SAMPLED,
        )?;
        write_image(ctx, pool, &image, &atlas.pixels)?;

        // NEAREST: буквы выводятся точно пиксель в пиксель, размывать нечего.
        let sampler = unsafe {
            ctx.device
                .create_sampler(&vk::SamplerCreateInfo::default(), None)?
        };
        let set_layout =
            descriptors::create_layout(ctx, &[(TEXTURE, vk::ShaderStageFlags::FRAGMENT)])?;
        let (descriptor_pool, sets) = descriptors::create_sets(ctx, set_layout, &[TEXTURE], 1)?;
        descriptors::write_texture(ctx, sets[0], 0, image.views[0], sampler);

        let pipeline = Pipeline::new(
            ctx,
            &PipelineDesc {
                vertex: VERTEX_SHADER,
                fragment: Some(FRAGMENT_SHADER),
                input: VertexInput::Glyphs,
                color_format: Some(output_format),
                blend: Blend::Alpha,
                depth: false,
                depth_bias: false,
                cull_back: false,
                set_layouts: &[set_layout],
                push: Some((size_of::<[f32; 2]>(), vk::ShaderStageFlags::VERTEX)),
            },
        )?;
        Ok(Self {
            atlas,
            image,
            sampler,
            set_layout,
            pool: descriptor_pool,
            set: sets[0],
            pipeline,
        })
    }

    /// Размер одной буквы в пикселях.
    pub fn cell(&self) -> Vec2 {
        cell(&self.atlas)
    }

    /// Раскладывает интерфейс на прямоугольники: фон и буквы.
    pub fn layout(&self, ui: &Ui, screen: Vec2) -> Vec<Glyph> {
        let widgets = ui.widgets.iter();
        let widgets = widgets.flat_map(|widget| layout_widget(&self.atlas, widget));
        let panels = ui.panels.iter();
        let panels = panels.flat_map(|panel| layout_panel(&self.atlas, panel, screen));
        let curtain = ui.curtain.iter();
        let curtain = curtain.flat_map(|curtain| layout_curtain(&self.atlas, curtain, screen));
        widgets.chain(panels).chain(curtain).collect()
    }

    /// Рисует буквы из буфера. Картинка должна быть в состоянии `State::COLOR`.
    pub fn record(
        &self,
        device: &ash::Device,
        cmd: vk::CommandBuffer,
        output: vk::ImageView,
        extent: vk::Extent2D,
        glyphs: vk::Buffer,
        count: u32,
    ) {
        let area = vk::Rect2D::default().extent(extent);
        // LOAD: оставляем уже нарисованную игру.
        let color = [vk::RenderingAttachmentInfo::default()
            .image_view(output)
            .image_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
            .load_op(vk::AttachmentLoadOp::LOAD)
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
            self.pipeline.bind(device, cmd);
            self.pipeline.bind_sets(device, cmd, &[self.set]);
            self.pipeline
                .push(device, cmd, &[viewport.width, viewport.height]);
            device.cmd_set_viewport(cmd, 0, &[viewport]);
            device.cmd_set_scissor(cmd, 0, &[area]);
            device.cmd_bind_vertex_buffers(cmd, 0, &[glyphs], &[0]);
            device.cmd_draw(cmd, 6, count, 0, 0);
            device.cmd_end_rendering(cmd);
        }
    }

    pub fn destroy(&mut self, ctx: &mut Context) {
        self.pipeline.destroy(ctx);
        unsafe {
            ctx.device.destroy_descriptor_pool(self.pool, None);
            ctx.device
                .destroy_descriptor_set_layout(self.set_layout, None);
            ctx.device.destroy_sampler(self.sampler, None);
        }
        self.image.destroy(ctx);
    }
}

fn cell(atlas: &Atlas) -> Vec2 {
    Vec2::new(atlas.cell.0 as f32, atlas.cell.1 as f32)
}

fn text_color(tone: Tone) -> [f32; 4] {
    match tone {
        Tone::Normal => [0.80, 0.80, 0.74, 1.0],
        Tone::Title => [1.00, 0.62, 0.25, 1.0],
        Tone::Selected => [1.00, 0.92, 0.75, 1.0],
        Tone::Hint => [0.36, 0.37, 0.36, 1.0],
    }
}

/// Закрашенный прямоугольник.
fn fill(atlas: &Atlas, rect: Rect, color: [f32; 4]) -> Glyph {
    Glyph {
        rect: [rect.min.x, rect.min.y, rect.size.x, rect.size.y],
        uv: atlas.solid_uv(),
        color,
    }
}

/// Буквы одной строки. Пробелы не рисуем.
fn write_line(atlas: &Atlas, text: &str, start: Vec2, color: [f32; 4]) -> Vec<Glyph> {
    let cell = cell(atlas);
    let symbols = text.chars().enumerate();
    symbols
        .filter(|&(_, symbol)| symbol != ' ')
        .map(|(column, symbol)| Glyph {
            rect: [start.x + column as f32 * cell.x, start.y, cell.x, cell.y],
            uv: atlas.uv(symbol),
            color,
        })
        .collect()
}

fn layout_widget(atlas: &Atlas, widget: &Widget) -> Vec<Glyph> {
    let cell = cell(atlas);
    let (background, border, tone) = match widget.look {
        Look::Button => (BUTTON, BUTTON_BORDER, Tone::Normal),
        Look::Hovered => (BUTTON_HOVERED, BUTTON_BORDER_LIGHT, Tone::Selected),
        Look::Active => (SELECTION, BUTTON_BORDER_LIGHT, Tone::Selected),
        Look::Label => (BACKGROUND, BACKGROUND, Tone::Normal),
    };
    // Рамка это прямоугольник чуть больше под самой кнопкой.
    let edge = (cell.y / 14.0).round().max(1.0);
    let mut glyphs = Vec::new();
    let mut inside = widget.rect;
    if widget.look != Look::Label {
        glyphs.push(fill(atlas, widget.rect, border));
        inside.min += edge;
        inside.size -= 2.0 * edge;
    }
    glyphs.push(fill(atlas, inside, background));

    let mut start = widget.text_start(cell);
    if !widget.hotkey.is_empty() {
        glyphs.extend(write_line(
            atlas,
            &widget.hotkey,
            start,
            text_color(Tone::Title),
        ));
        start.x += (widget.hotkey.chars().count() + 1) as f32 * cell.x;
    }
    glyphs.extend(write_line(atlas, &widget.text, start, text_color(tone)));
    glyphs
}

fn layout_panel(atlas: &Atlas, panel: &Panel, screen: Vec2) -> Vec<Glyph> {
    if panel.lines.is_empty() {
        return Vec::new();
    }
    let cell = cell(atlas);
    let mut glyphs = Vec::new();
    if panel.dims_screen {
        let whole = Rect {
            min: Vec2::ZERO,
            size: screen,
        };
        glyphs.push(fill(atlas, whole, DIM));
    }
    glyphs.push(fill(atlas, panel.rect(cell, screen), BACKGROUND));
    for (index, line) in panel.lines.iter().enumerate() {
        if line.tone == Tone::Selected {
            glyphs.push(fill(atlas, panel.line_rect(index, cell, screen), SELECTION));
        }
        let start = panel.text_start(index, cell, screen);
        glyphs.extend(write_line(atlas, &line.text, start, text_color(line.tone)));
    }
    glyphs
}

fn layout_curtain(atlas: &Atlas, curtain: &Curtain, screen: Vec2) -> Vec<Glyph> {
    let cell = cell(atlas);
    let whole = Rect {
        min: Vec2::ZERO,
        size: screen,
    };
    let bar = curtain.bar(cell, screen);
    let edge = (cell.y / 14.0).round().max(1.0);
    let frame = Rect {
        min: bar.min - edge,
        size: bar.size + 2.0 * edge,
    };
    let mut glyphs = vec![
        fill(atlas, frame, BUTTON_BORDER),
        fill(atlas, bar, BUTTON),
        fill(atlas, curtain.filled(cell, screen), BAR),
    ];
    let [title, step] = curtain.text_starts(cell, screen);
    let title_color = text_color(Tone::Title);
    glyphs.extend(write_line(atlas, &curtain.title, title, title_color));
    let step_color = text_color(Tone::Normal);
    glyphs.extend(write_line(atlas, &curtain.step, step, step_color));
    // Надписи появляются последними, иначе наложились бы на меню под экраном.
    for glyph in &mut glyphs {
        glyph.color[3] *= (curtain.opacity * 3.0 - 2.0).max(0.0);
    }
    let [red, green, blue, _] = CURTAIN;
    let background = [red, green, blue, curtain.opacity];
    glyphs.insert(0, fill(atlas, whole, background));
    glyphs
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Vec2 = Vec2::new(800.0, 600.0);

    #[test]
    fn text_is_laid_out_in_a_grid() {
        let atlas = Atlas::new(20.0).unwrap();
        assert!(layout_panel(&atlas, &Panel::plain(""), SCREEN).is_empty());
        let glyphs = layout_panel(&atlas, &Panel::plain("аб в\nг"), SCREEN);
        // Фон и четыре буквы: пробел не рисуем.
        assert_eq!(glyphs.len(), 5);
        let position = |i: usize| Vec2::new(glyphs[i].rect[0], glyphs[i].rect[1]);
        let cell = cell(&atlas);
        let first = position(1);
        assert_eq!(position(2), first + Vec2::new(cell.x, 0.0));
        assert_eq!(position(3), first + Vec2::new(3.0 * cell.x, 0.0));
        assert_eq!(position(4), first + Vec2::new(0.0, cell.y));
    }

    #[test]
    fn button_has_frame_hotkey_and_text() {
        let atlas = Atlas::new(20.0).unwrap();
        let rect = Rect {
            min: Vec2::new(100.0, 50.0),
            size: Vec2::new(200.0, 36.0),
        };
        let widget = Widget {
            rect,
            hotkey: "1".to_owned(),
            text: "Пол".to_owned(),
            look: Look::Button,
        };
        let glyphs = layout_widget(&atlas, &widget);
        // Рамка, фон, клавиша и три буквы.
        assert_eq!(glyphs.len(), 6);
        for glyph in &glyphs {
            let [x, y, ..] = glyph.rect;
            assert!(rect.contains(Vec2::new(x, y)));
        }
        assert_eq!(glyphs[2].color, text_color(Tone::Title));
    }

    #[test]
    fn menu_gets_dimming_and_selection() {
        let atlas = Atlas::new(20.0).unwrap();
        let mut panel = Panel::plain("а\nб");
        panel.dims_screen = true;
        panel.lines[1].tone = Tone::Selected;
        let glyphs = layout_panel(&atlas, &panel, SCREEN);
        // Затемнение, фон, буква, полоса, буква.
        assert_eq!(glyphs.len(), 5);
        assert_eq!(glyphs[0].rect, [0.0, 0.0, SCREEN.x, SCREEN.y]);
        assert_eq!(glyphs[3].color, SELECTION);
    }
}
