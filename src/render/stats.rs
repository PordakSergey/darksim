//! Сведения о работе рендера для отладочной панели.

use super::gpu_timer::PASSES;

pub struct RenderStats<'a> {
    pub gpu_name: &'a str,
    /// Размер окна в пикселях.
    pub size: (u32, u32),
    /// Время проходов на видеокарте, мс.
    pub gpu_times: Option<[f32; PASSES.len()]>,
    pub counts: Counts,
    /// Занято и выделено памяти видеокарты, байты. Без картинок самого окна.
    pub memory_used: u64,
    pub memory_reserved: u64,
}

/// Сколько всего нарисовано за кадр. Проход теней считается отдельно.
#[derive(Clone, Copy, Default)]
pub struct Counts {
    pub draw_calls: u32,
    pub instances: u32,
    pub triangles: u64,
    pub lights: u32,
}
