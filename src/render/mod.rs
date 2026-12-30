//! Рендер: рисует `Scene` глазами `Camera`.
//!
//! Кадр состоит из проходов, каждый использует результат предыдущего:
//! 1. `shadow`: что видит солнце (карта теней);
//! 2. `scene_pass` с зеркальной камерой: отражение для воды;
//! 3. `scene_pass` с обычной: мир с тенями и светом, затем `water`, `fire`, `smoke` и `rain`;
//! 4. `post`: ореол вокруг магии и вывод в окно;
//! 5. `text`: текст поверх картинки, если он есть.
//!
//! Процессор и видеокарта работают параллельно, и за порядком следят:
//! - fence: процессор ждёт видеокарту;
//! - semaphore: одна операция видеокарты ждёт другую;
//! - barrier: порядок операций и состояние картинки внутри команд (см. `image`).

mod buffer;
mod context;
mod culling;
mod descriptors;
mod fire;
mod frame;
mod geometry;
mod globals;
mod gpu_timer;
mod grass;
mod image;
mod map_data;
mod map_texture;
mod mesh;
mod model;
mod pipeline;
mod post;
mod quality;
mod rain;
mod roof;
mod scene_pass;
mod shadow;
mod smoke;
mod stats;
mod swapchain;
mod targets;
mod terrain;
mod text;
mod upload;
mod water;

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use anyhow::Result;
use ash::vk;
use glam::Vec2;
use winit::window::Window;

use self::{
    context::Context,
    fire::FirePass,
    frame::FrameData,
    geometry::{Geometry, collect_instances},
    globals::Globals,
    gpu_timer::GpuTimer,
    grass::Grass,
    image::{State, transition},
    map_texture::MapTexture,
    mesh::{GpuMesh, MeshData},
    post::{CompositePush, PostProcess},
    rain::{Rain, RainPass},
    roof::Roofs,
    scene_pass::{Extras, ScenePass, View},
    shadow::ShadowMap,
    smoke::SmokePass,
    stats::Counts,
    swapchain::Swapchain,
    targets::Targets,
    terrain::Terrain,
    text::TextPass,
    water::Water,
};
use crate::{
    ui::Ui,
    world::{
        Camera, MASK_DETAIL, MeshKind, Scene, TilePos,
        map::{Map, Relief},
    },
};

pub use globals::MAX_LIGHTS;
pub use gpu_timer::PASSES;
pub use map_data::MapData;
pub use quality::Quality;
pub use stats::RenderStats;

/// Сколько кадров готовится одновременно.
const FRAMES_IN_FLIGHT: usize = 2;

/// То, что зависит от размера окна.
struct Screen {
    swapchain: Swapchain,
    targets: Targets,
}

pub struct Renderer {
    ctx: Context,
    format: vk::SurfaceFormatKHR,
    /// `None`, пока окно свёрнуто или swapchain ещё не создан.
    screen: Option<Screen>,
    needs_resize: bool,
    vsync: bool,
    shadow: ShadowMap,
    light_mask: MapTexture,
    /// Клетки, закрытые полом и стенами: травы там не видно.
    cover_mask: MapTexture,
    /// Где под крышами темно.
    gloom: MapTexture,
    water: Water,
    scene_pass: ScenePass,
    fire: FirePass,
    smoke: SmokePass,
    rain: RainPass,
    post: PostProcess,
    text: TextPass,
    timer: GpuTimer,
    /// Что показал прошлый кадр (см. `stats`).
    counts: Counts,
    waiting: Duration,
    command_pool: vk::CommandPool,
    descriptor_pool: vk::DescriptorPool,
    /// Меши в порядке `MeshKind::ALL`.
    meshes: Vec<GpuMesh>,
    /// Клетки карты. `None`, пока карту не загрузили (см. `set_map`).
    terrain: Option<Terrain>,
    /// Форма земли: по ней пересчитываются изменившиеся куски.
    relief: Option<Relief>,
    grass: Option<Grass>,
    roofs: Roofs,
    quality: Quality,
    frames: Vec<FrameData>,
    current_frame: usize,
    /// Держит окно живым: surface внутри `ctx` ссылается на него.
    /// Поле последнее, потому что Rust уничтожает поля сверху вниз.
    window: Arc<Window>,
}

/// Вписывает картинки «вид сверху» в таблицы шейдеров этого кадра.
fn write_masks(ctx: &Context, frame: &FrameData, [light, cover, gloom]: [&MapTexture; 3]) {
    for set in [frame.set, frame.mirror_set] {
        for (binding, texture) in [(2, light), (3, cover), (4, gloom)] {
            let view = texture.image.views[0];
            descriptors::write_texture(ctx, set, binding, view, texture.sampler);
        }
    }
}

impl Renderer {
    pub fn new(window: Arc<Window>, vsync: bool) -> Result<Self> {
        let mut ctx = Context::new(&window)?;
        let format = swapchain::choose_format(&ctx)?;
        let shadow = ShadowMap::new(&mut ctx, Quality::BEST.shadow_size)?;
        let scene_pass = ScenePass::new(&ctx)?;
        let post = PostProcess::new(&ctx, format.format)?;

        let pool_info = vk::CommandPoolCreateInfo::default()
            .queue_family_index(ctx.queue_family)
            // Разрешаем перезаписывать каждый буфер команд отдельно.
            .flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER);
        let command_pool = unsafe { ctx.device.create_command_pool(&pool_info, None)? };

        let scale = window.scale_factor() as f32;
        let text = TextPass::new(&mut ctx, command_pool, format.format, scale)?;
        let timer = GpuTimer::new(&ctx, FRAMES_IN_FLIGHT)?;
        let light_mask = MapTexture::new(&mut ctx, command_pool, "преграды для света")?;
        let cover_mask = MapTexture::new(&mut ctx, command_pool, "закрытые клетки")?;
        let gloom = MapTexture::new(&mut ctx, command_pool, "сумрак под крышами")?;
        let fire = FirePass::new(&ctx, scene_pass.set_layout)?;
        let smoke = SmokePass::new(&ctx, scene_pass.set_layout)?;
        let rain = RainPass::new(&ctx, scene_pass.set_layout)?;
        let water = Water::new(&mut ctx, command_pool, scene_pass.set_layout)?;
        let meshes = MeshKind::ALL
            .iter()
            .map(|&kind| GpuMesh::upload(&mut ctx, command_pool, &MeshData::new(kind)?))
            .collect::<Result<_>>()?;

        let (descriptor_pool, sets) = descriptors::create_sets(
            &ctx,
            scene_pass.set_layout,
            &scene_pass::SET_KINDS,
            // Обычная камера и зеркальная.
            FRAMES_IN_FLIGHT * 2,
        )?;
        let mut frames = Vec::new();
        for &pair in sets.as_chunks::<2>().0 {
            let frame = FrameData::new(&mut ctx, command_pool, pair)?;
            let buffers = [&frame.globals, &frame.mirror_globals];
            for (&set, globals) in pair.iter().zip(buffers) {
                descriptors::write_uniform(&ctx, set, 0, globals.handle);
                shadow.write_to(&ctx, set);
            }
            write_masks(&ctx, &frame, [&light_mask, &cover_mask, &gloom]);
            frames.push(frame);
        }

        Ok(Self {
            ctx,
            format,
            screen: None,
            needs_resize: true,
            vsync,
            shadow,
            light_mask,
            cover_mask,
            gloom,
            water,
            scene_pass,
            fire,
            smoke,
            rain,
            post,
            text,
            timer,
            counts: Counts::default(),
            waiting: Duration::ZERO,
            command_pool,
            descriptor_pool,
            meshes,
            terrain: None,
            relief: None,
            grass: None,
            roofs: Roofs::new()?,
            quality: Quality::BEST,
            frames,
            current_frame: 0,
            window,
        })
    }

    /// Загружает новую карту вместо прежней. Затем нужен и `set_structures`.
    /// Останавливает видеокарту, поэтому не годится для вызова в каждом кадре.
    pub fn set_map(&mut self, data: MapData) -> Result<()> {
        let started = Instant::now();
        self.ctx.wait_idle();
        if let Some(mut old) = self.terrain.take() {
            old.destroy(&mut self.ctx);
        }
        let (pool, side) = (self.command_pool, data.side);
        let mut is_new = false;
        for (mask, size) in [
            (&mut self.light_mask, side * MASK_DETAIL),
            (&mut self.cover_mask, side),
            (&mut self.gloom, side * MASK_DETAIL),
        ] {
            is_new |= mask.resize(&mut self.ctx, pool, size)?;
        }
        if is_new {
            let masks = [&self.light_mask, &self.cover_mask, &self.gloom];
            for frame in &self.frames {
                write_masks(&self.ctx, frame, masks);
            }
        }
        self.terrain = Some(Terrain::upload(&mut self.ctx, pool, &data.chunks)?);
        self.water.set_map(&mut self.ctx, pool, &data)?;
        if let Some(mut old) = self.grass.take() {
            old.destroy(&mut self.ctx);
        }
        let density = self.quality.grass;
        let grass = Grass::upload(&mut self.ctx, pool, &data.tufts, density)?;
        self.grass = Some(grass);
        self.relief = Some(data.relief);
        log::debug!("Карта отправлена в видеокарту за {:.1?}", started.elapsed());
        Ok(())
    }

    /// Обновляет землю вокруг нескольких изменившихся клеток. Намного быстрее,
    /// чем `set_map`. Море и трава не меняются: копают только скалы.
    pub fn update_map(&mut self, map: &Map, tiles: &[TilePos]) -> Result<()> {
        let started = Instant::now();
        let (Some(relief), Some(terrain)) = (&mut self.relief, &mut self.terrain) else {
            return Ok(());
        };
        for &tile in tiles {
            relief.update(map, tile);
        }
        self.ctx.wait_idle();
        terrain.update(&mut self.ctx, self.command_pool, map, relief, tiles)?;
        log::debug!("Земля обновлена за {:.1?}", started.elapsed());
        Ok(())
    }

    /// Обновляет всё, что зависит от построек: преграды для света,
    /// крыши и закрытые от травы клетки. Вызывать, когда `Scene::take_structure_changes`
    /// вернула `true`. Как и `set_map`, останавливает
    /// видеокарту.
    pub fn set_structures(&mut self, scene: &Scene) -> Result<()> {
        self.ctx.wait_idle();
        self.light_mask
            .write(&mut self.ctx, self.command_pool, &scene.light_mask())?;
        self.gloom
            .write(&mut self.ctx, self.command_pool, &scene.gloom())?;
        self.roofs.set(&mut self.ctx, self.command_pool, scene)?;
        self.set_cover(scene)
    }

    /// Обновляет только вид сверху: закрытые клетки и пометки на скалах. Нужно,
    /// когда `Scene::take_cover_changes` вернула `true`.
    pub fn set_cover(&mut self, scene: &Scene) -> Result<()> {
        self.ctx.wait_idle();
        self.cover_mask
            .write(&mut self.ctx, self.command_pool, &scene.cover_mask())
    }

    /// Меняет качество картинки. Можно вызывать на ходу: пересоздаётся только
    /// то, что изменилось.
    pub fn set_quality(&mut self, quality: Quality) -> Result<()> {
        let old = std::mem::replace(&mut self.quality, quality);
        if let Some(grass) = &mut self.grass {
            grass.density = quality.grass;
        }
        if old.scale != quality.scale {
            self.needs_resize = true;
        }
        if old.shadow_size != quality.shadow_size {
            self.ctx.wait_idle();
            self.shadow.resize(&mut self.ctx, quality.shadow_size)?;
            for frame in &self.frames {
                self.shadow.write_to(&self.ctx, frame.set);
                self.shadow.write_to(&self.ctx, frame.mirror_set);
            }
        }
        Ok(())
    }

    /// Сообщает, что размер окна изменился.
    pub fn request_resize(&mut self) {
        self.needs_resize = true;
    }

    /// Сведения для отладочной панели. Относятся к прошлому кадру.
    pub fn stats(&self) -> RenderStats<'_> {
        let memory = self.ctx.allocator.generate_report();
        let size = self.window.inner_size();
        RenderStats {
            gpu_name: &self.ctx.gpu_name,
            size: (size.width, size.height),
            gpu_times: self.timer.times(),
            counts: self.counts,
            memory_used: memory.total_allocated_bytes,
            memory_reserved: memory.total_capacity_bytes,
        }
    }

    /// Сколько процессор в прошлом кадре просто ждал видеокарту и экран.
    pub fn waiting(&self) -> Duration {
        self.waiting
    }

    /// Включает или выключает вертикальную синхронизацию.
    pub fn set_vsync(&mut self, vsync: bool) {
        if self.vsync != vsync {
            self.vsync = vsync;
            // Режим показа задаётся при создании swapchain.
            self.needs_resize = true;
        }
    }

    /// Размер одной буквы интерфейса в пикселях.
    pub fn text_cell(&self) -> Vec2 {
        self.text.cell()
    }

    /// Пересоздаёт всё, что зависит от размера окна.
    fn resize(&mut self) -> Result<()> {
        self.ctx.wait_idle();
        let old = self.screen.take().map(|mut screen| {
            screen.targets.destroy(&mut self.ctx);
            screen.swapchain
        });
        let size = self.window.inner_size();
        if let Some(swapchain) = Swapchain::new(&mut self.ctx, self.format, size, self.vsync, old)?
        {
            let size = self.quality.scaled(swapchain.extent);
            let targets = Targets::new(&mut self.ctx, &self.post, size)?;
            self.water
                .set_reflection(&self.ctx, targets.reflection.views[0]);
            self.screen = Some(Screen { swapchain, targets });
        }
        self.needs_resize = self.screen.is_none();
        Ok(())
    }

    /// `ui`: интерфейс поверх игры.
    pub fn draw_frame(&mut self, scene: &Scene, camera: &Camera, ui: &Ui) -> Result<()> {
        if self.needs_resize {
            self.resize()?;
        }
        let Some(screen) = &self.screen else {
            return Ok(());
        };
        let swapchain = &screen.swapchain;
        let frame = &mut self.frames[self.current_frame];

        // 1. Ждём, пока видеокарта освободит ресурсы этого кадра.
        let wait_start = Instant::now();
        unsafe {
            self.ctx
                .device
                .wait_for_fences(&[frame.done], true, u64::MAX)?;
        }

        // 2. Берём картинку, в которую будем рисовать.
        let acquired = unsafe {
            self.ctx.swapchain_loader.acquire_next_image(
                swapchain.handle,
                u64::MAX,
                frame.image_available,
                vk::Fence::null(),
            )
        };
        let image_index = match acquired {
            Ok((index, suboptimal)) => {
                self.needs_resize |= suboptimal;
                index
            }
            // Окно уже другого размера: пропускаем кадр, в следующем пересоздадим.
            Err(vk::Result::ERROR_OUT_OF_DATE_KHR) => {
                self.needs_resize = true;
                return Ok(());
            }
            Err(error) => return Err(error.into()),
        };
        let target = &swapchain.frames[image_index as usize];
        self.waiting = wait_start.elapsed();
        self.timer.read(&self.ctx.device, self.current_frame)?;

        // 3. Записываем данные кадра и команды.
        let mut globals = Globals::new(scene, camera, swapchain.aspect(), self.shadow.size());
        if !self.quality.mist {
            globals = globals.without_mist();
        }
        frame.globals.write(&[globals])?;
        frame.mirror_globals.write(&[globals.mirrored()])?;
        let (mut instances, lists) =
            collect_instances(scene, camera, &self.meshes, globals.views());
        self.roofs.update(scene);
        let first_roof = instances.len() as u32;
        instances.extend(self.roofs.instances());
        frame.write_instances(&mut self.ctx, &instances)?;
        let extent = swapchain.extent;
        let size = Vec2::new(extent.width as f32, extent.height as f32);
        let glyphs = self.text.layout(ui, size);
        frame.write_text(&mut self.ctx, &glyphs)?;

        let [shadows, reflection, direct] = lists.each_ref().map(|list| Geometry {
            meshes: &self.meshes,
            terrain: self.terrain.as_ref(),
            grass: self.grass.as_ref(),
            roofs: &self.roofs,
            first_roof,
            instances: frame.instances.handle,
            list,
            eye: camera.position(),
            sparse_foliage: self.quality.sparse_foliage,
        });
        self.counts = Counts {
            lights: globals.light_count(),
            ..direct.counts()
        };
        let device = &self.ctx.device;
        let cmd = frame.cmd;
        let targets = &screen.targets;
        // Здесь ничего не рисуется: это список дел, который видеокарта
        // выполнит после отправки. begin стирает команды прошлого кадра.
        let begin = vk::CommandBufferBeginInfo::default()
            .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT);
        unsafe { device.begin_command_buffer(cmd, &begin)? };
        let number = self.current_frame;
        self.timer.start(device, cmd, number);
        let casters = self.quality.shadow_size.map(|_| &shadows);
        self.shadow
            .record(device, cmd, &globals.shadow_push(), casters);
        self.timer.mark(device, cmd, number, 1);
        let mirror = View {
            color: &targets.reflection,
            depth: &targets.reflection_depth,
            set: frame.mirror_set,
            is_mirror: true,
        };
        let mirror_sky = globals.reflected_sky_color();
        // Без отражений в зеркале остаётся одно небо.
        let reflected = self.quality.reflections.then_some(&reflection);
        self.scene_pass
            .record(device, cmd, &mirror, mirror_sky, reflected, None);
        self.timer.mark(device, cmd, number, 2);
        let screen_view = View {
            color: &targets.hdr,
            depth: &targets.depth,
            set: frame.set,
            is_mirror: false,
        };
        let sky = globals.sky_color();
        let fires = fire::collect(scene, camera);
        let smokes = smoke::collect(scene, &self.roofs, camera);
        self.scene_pass.record(
            device,
            cmd,
            &screen_view,
            sky,
            Some(&direct),
            Some(Extras {
                water: &self.water,
                fire: &self.fire,
                fires: &fires,
                smoke: &self.smoke,
                smokes: &smokes,
                rain_pass: &self.rain,
                rain: &Rain::new(scene, camera),
            }),
        );
        self.timer.mark(device, cmd, number, 3);
        self.post.record_bloom(device, cmd, targets);
        self.timer.mark(device, cmd, number, 4);
        transition(
            device,
            cmd,
            &[target.barrier(State::COLOR.discarded(), State::COLOR)],
        );
        self.post.record_composite(
            device,
            cmd,
            targets,
            target.view,
            swapchain.extent,
            CompositePush::new(self.quality.smoothing, scene),
        );
        if !glyphs.is_empty() {
            // Текст ложится поверх картинки, поэтому ждём, пока она допишется.
            transition(device, cmd, &[target.barrier(State::COLOR, State::COLOR)]);
            self.text.record(
                device,
                cmd,
                target.view,
                swapchain.extent,
                frame.text.handle,
                glyphs.len() as u32,
            );
        }
        transition(device, cmd, &[target.barrier(State::COLOR, State::PRESENT)]);
        self.timer.mark(device, cmd, number, 5);
        unsafe { device.end_command_buffer(cmd)? };

        // 4. Отправляем команды: дождаться картинки, нарисовать, подать сигнал.
        let wait = [vk::SemaphoreSubmitInfo::default()
            .semaphore(frame.image_available)
            .stage_mask(vk::PipelineStageFlags2::COLOR_ATTACHMENT_OUTPUT)];
        let signal = [vk::SemaphoreSubmitInfo::default()
            .semaphore(target.render_finished)
            .stage_mask(vk::PipelineStageFlags2::ALL_COMMANDS)];
        let commands = [vk::CommandBufferSubmitInfo::default().command_buffer(cmd)];
        let submit = vk::SubmitInfo2::default()
            .wait_semaphore_infos(&wait)
            .command_buffer_infos(&commands)
            .signal_semaphore_infos(&signal);
        unsafe {
            // Сбрасываем fence только перед отправкой: если выйти из функции раньше,
            // следующий кадр ждал бы его вечно.
            device.reset_fences(&[frame.done])?;
            device.queue_submit2(self.ctx.queue, &[submit], frame.done)?;
        }

        // 5. Показываем картинку в окне.
        let present_start = Instant::now();
        let presented = unsafe {
            self.ctx.swapchain_loader.queue_present(
                self.ctx.queue,
                &vk::PresentInfoKHR::default()
                    .wait_semaphores(&[target.render_finished])
                    .swapchains(&[swapchain.handle])
                    .image_indices(&[image_index]),
            )
        };
        self.waiting += present_start.elapsed();
        match presented {
            Ok(suboptimal) => self.needs_resize |= suboptimal,
            Err(vk::Result::ERROR_OUT_OF_DATE_KHR) => self.needs_resize = true,
            Err(error) => return Err(error.into()),
        }

        self.current_frame = (self.current_frame + 1) % FRAMES_IN_FLIGHT;
        Ok(())
    }
}

impl Drop for Renderer {
    fn drop(&mut self) {
        // Нельзя уничтожать то, чем видеокарта ещё пользуется.
        self.ctx.wait_idle();
        let ctx = &mut self.ctx;
        for frame in &mut self.frames {
            frame.destroy(ctx);
        }
        for mesh in &mut self.meshes {
            mesh.destroy(ctx);
        }
        if let Some(terrain) = &mut self.terrain {
            terrain.destroy(ctx);
        }
        if let Some(grass) = &mut self.grass {
            grass.destroy(ctx);
        }
        if let Some(screen) = &mut self.screen {
            screen.targets.destroy(ctx);
            screen.swapchain.destroy(ctx);
        }
        unsafe {
            ctx.device
                .destroy_descriptor_pool(self.descriptor_pool, None);
            ctx.device.destroy_command_pool(self.command_pool, None);
        }
        self.timer.destroy(ctx);
        self.text.destroy(ctx);
        self.post.destroy(ctx);
        self.roofs.destroy(ctx);
        self.rain.destroy(ctx);
        self.smoke.destroy(ctx);
        self.fire.destroy(ctx);
        self.scene_pass.destroy(ctx);
        self.water.destroy(ctx);
        self.cover_mask.destroy(ctx);
        self.gloom.destroy(ctx);
        self.light_mask.destroy(ctx);
        self.shadow.destroy(ctx);
        // Дальше Rust сам уничтожит `ctx` (см. Drop в context.rs), затем `window`.
    }
}
