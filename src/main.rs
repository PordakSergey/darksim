//! simrust: игра-симулятор на собственном Vulkan-рендере.

mod app;
mod audio;
mod config;
mod render;
mod save;
mod ui;
mod world;

use winit::event_loop::EventLoop;

fn main() -> anyhow::Result<()> {
    // Уровень логов по умолчанию: info. Другой задаётся переменной RUST_LOG.
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    let event_loop = EventLoop::new()?;
    let mut app = app::App::new();
    event_loop.run_app(&mut app)?;
    app.into_result()
}
