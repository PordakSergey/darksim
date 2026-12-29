//! Замер времени на видеокарте.
//!
//! Засечь его с процессора нельзя: команды выполняются позже и параллельно.
//! Поэтому просим саму видеокарту записывать время между проходами.

use anyhow::Result;
use ash::vk;

use super::context::Context;

/// Отрезки кадра по порядку.
pub const PASSES: [&str; 5] = ["тени", "отражение", "сцена", "ореол", "вывод"];
/// Меток на одну больше: начало и конец каждого отрезка.
const MARKS: u32 = PASSES.len() as u32 + 1;

/// Насколько новый замер меняет показанный. Иначе цифры мелькали бы.
const SMOOTHING: f32 = 0.05;

pub struct GpuTimer {
    /// `None`, если видеокарта не умеет засекать время.
    pool: Option<vk::QueryPool>,
    /// Наносекунд в одном делении часов видеокарты.
    period: f32,
    /// Были ли уже записаны метки для каждого из кадров в работе.
    written: Vec<bool>,
    times: Option<[f32; PASSES.len()]>,
}

impl GpuTimer {
    pub fn new(ctx: &Context, frames: usize) -> Result<Self> {
        let (families, properties) = unsafe {
            (
                ctx.instance
                    .get_physical_device_queue_family_properties(ctx.physical_device),
                ctx.instance
                    .get_physical_device_properties(ctx.physical_device),
            )
        };
        let supported = families[ctx.queue_family as usize].timestamp_valid_bits > 0;
        let info = vk::QueryPoolCreateInfo::default()
            .query_type(vk::QueryType::TIMESTAMP)
            .query_count(MARKS * frames as u32);
        let pool = supported
            .then(|| unsafe { ctx.device.create_query_pool(&info, None) })
            .transpose()?;
        Ok(Self {
            pool,
            period: properties.limits.timestamp_period,
            written: vec![false; frames],
            times: None,
        })
    }

    /// Время каждого из `PASSES` в миллисекундах.
    pub fn times(&self) -> Option<[f32; PASSES.len()]> {
        self.times
    }

    /// Забирает замеры прошлого раза. Вызывать после ожидания fence этого кадра.
    pub fn read(&mut self, device: &ash::Device, frame: usize) -> Result<()> {
        let Some(pool) = self.pool.filter(|_| self.written[frame]) else {
            return Ok(());
        };
        let mut marks = [0u64; MARKS as usize];
        unsafe {
            device.get_query_pool_results(
                pool,
                frame as u32 * MARKS,
                &mut marks,
                vk::QueryResultFlags::TYPE_64,
            )?;
        }
        let new: [f32; PASSES.len()] = std::array::from_fn(|i| {
            marks[i + 1].saturating_sub(marks[i]) as f32 * self.period / 1e6
        });
        self.times = Some(match self.times {
            Some(old) => std::array::from_fn(|i| old[i] + (new[i] - old[i]) * SMOOTHING),
            None => new,
        });
        Ok(())
    }

    /// Начинает замеры кадра и ставит первую метку.
    pub fn start(&mut self, device: &ash::Device, cmd: vk::CommandBuffer, frame: usize) {
        if let Some(pool) = self.pool {
            unsafe { device.cmd_reset_query_pool(cmd, pool, frame as u32 * MARKS, MARKS) };
            self.written[frame] = true;
            self.mark(device, cmd, frame, 0);
        }
    }

    /// Ставит метку: всё записанное раньше к этому моменту выполнено.
    pub fn mark(&self, device: &ash::Device, cmd: vk::CommandBuffer, frame: usize, index: u32) {
        if let Some(pool) = self.pool {
            let stage = vk::PipelineStageFlags2::ALL_COMMANDS;
            unsafe { device.cmd_write_timestamp2(cmd, stage, pool, frame as u32 * MARKS + index) };
        }
    }

    pub fn destroy(&mut self, ctx: &Context) {
        if let Some(pool) = self.pool.take() {
            unsafe { ctx.device.destroy_query_pool(pool, None) };
        }
    }
}
