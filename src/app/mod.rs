//! Приложение: связывает окно, ввод, камеру, сцену и рендер.
//!
//! winit сам крутит главный цикл и вызывает методы `ApplicationHandler`,
//! когда что-то происходит.

mod build_tool;
mod debug_info;
mod duty_table;
mod graphics;
mod input;
mod menu;
mod roster;
mod settings;
mod settler_info;
mod speed;
mod thing_info;
mod title;
mod toolbar;

use std::{sync::Arc, time::Instant};

use anyhow::Result;
use glam::{Vec2, Vec3};
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::{DeviceEvent, DeviceId, ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow},
    keyboard::{KeyCode, PhysicalKey},
    window::{CursorGrabMode, Fullscreen, Window, WindowId},
};

use self::{
    build_tool::{BuildTool, Tool},
    debug_info::{DebugInfo, FrameTimes},
    input::Input,
    menu::{Menu, Outcome},
    settings::Settings,
    speed::Speed,
    thing_info::{date_text, degrees, material_name, moment_text, weather_name},
    title::Title,
    toolbar::{Category, Press, Toolbar, View, capitalized},
};
use crate::{
    audio::{Audio, Effect, Volume},
    config::Config,
    render::Renderer,
    save::{Moment, Saves, Slot, World},
    ui::{Anchor, Look, Panel, Rect, Ui, Widget},
    world::{Activity, Camera, Item, MapSize, Promotion, Ray, RoofView, Scene, Settler, Structure},
};

/// Если кадр длился дольше (например, окно таскали мышью), считаем, что прошло
/// столько. Иначе камера прыгнула бы далеко вперёд.
const MAX_FRAME_TIME: f32 = 0.1;
const FIRST_SEED: i32 = 1;
/// Через сколько секунд игры пора сохраняться самим.
const AUTOSAVE_PERIOD: f32 = 180.0;
/// Сколько секунд висит сообщение вверху экрана.
const NOTICE_TIME: f32 = 6.0;
/// На сколько пикселей нужно сдвинуть мышь с зажатой правой кнопкой, чтобы это
/// был поворот камеры, а не щелчок. Рука при щелчке всегда немного дрожит.
const DRAG_THRESHOLD: f32 = 6.0;

/// Всё, что появляется вместе с окном.
struct Running {
    window: Arc<Window>,
    renderer: Renderer,
    last_frame: Instant,
    /// Раньше этого момента новый кадр не начинаем (см. `Settings::fps_limit`).
    next_frame: Instant,
}

pub struct App {
    /// `None`, пока система не разрешила создать окно.
    running: Option<Running>,
    /// Номер карты: по нему она создаётся.
    seed: i32,
    scene: Scene,
    camera: Camera,
    input: Input,
    /// Кнопки внизу экрана.
    toolbar: Toolbar,
    /// `Some`, когда выбран инструмент на панели.
    build_tool: Option<BuildTool>,
    settings: Settings,
    /// `Some`, пока открыто меню. Игра в это время на паузе.
    menu: Option<Menu>,
    /// `Some`, пока открыто главное меню. Тогда открыто и `menu`.
    title: Option<Title>,
    frame_times: FrameTimes,
    /// `Some`, пока зажата правая кнопка: насколько мышь ушла от места нажатия.
    right_button: Option<Vec2>,
    /// Мышь вращает камеру. Начинается, когда зажатую правую кнопку сдвинули,
    /// а нажатие без движения это приказ поселенцу.
    rotating: bool,
    /// Последний приказ невыполним: туда не дойти.
    order_refused: bool,
    /// Сообщение вверху экрана: строки и когда появилось.
    notice: Option<(Vec<String>, Instant)>,
    audio: Audio,
    saves: Saves,
    /// Сколько секунд прошло с последнего автосохранения.
    since_autosave: f32,
    /// Скорость времени. В сохранение не попадает: новый мир идёт как обычно.
    speed: Speed,
    /// Показывать ли крыши (клавиша R).
    are_roofs_shown: bool,
    /// Методы winit не возвращают ошибок, поэтому запоминаем её здесь.
    result: Result<()>,
}

impl App {
    pub fn new() -> Self {
        let (config, mut problems) = Config::load();
        let config = Arc::new(config);
        let mut saves = Saves::new();
        let world = last_world(&mut saves, &config, &mut problems);
        let is_played = world.is_some();
        let World {
            seed,
            scene,
            camera,
        } = world.unwrap_or_else(|| new_world(FIRST_SEED, MapSize::default(), config));
        let settings = Settings::load();
        let audio = Audio::new(volume(&settings));
        let menu = Some(Menu::title(&saves));
        let title = Some(Title::new(&scene, &camera, is_played));
        let mut app = Self {
            running: None,
            seed,
            scene,
            camera,
            input: Input::default(),
            toolbar: Toolbar::default(),
            build_tool: None,
            settings,
            menu,
            title,
            frame_times: FrameTimes::default(),
            right_button: None,
            rotating: false,
            order_refused: false,
            notice: None,
            audio,
            saves,
            since_autosave: 0.0,
            speed: Speed::default(),
            are_roofs_shown: true,
            result: Ok(()),
        };
        if !problems.is_empty() {
            app.show_notice(problems);
        }
        app
    }

    pub fn into_result(self) -> Result<()> {
        self.result
    }

    fn start(event_loop: &ActiveEventLoop, scene: &Scene, settings: &Settings) -> Result<Running> {
        let attributes = Window::default_attributes()
            .with_title("simrust")
            .with_inner_size(LogicalSize::new(1280, 720));
        let window = Arc::new(event_loop.create_window(attributes)?);
        let mut renderer = Renderer::new(window.clone(), settings.vsync)?;
        renderer.set_map(&scene.map)?;
        renderer.set_structures(scene)?;
        Ok(Running {
            window,
            renderer,
            last_frame: Instant::now(),
            next_frame: Instant::now(),
        })
    }

    /// Один кадр: обновить камеру и нарисовать сцену.
    fn frame(&mut self) -> Result<()> {
        let Some(running) = &mut self.running else {
            return Ok(());
        };

        let now = Instant::now();
        let elapsed = now - running.last_frame;
        self.frame_times.add_frame(elapsed);
        let dt = elapsed.as_secs_f32().min(MAX_FRAME_TIME);
        running.last_frame = now;

        let mouse = self.input.take_mouse_delta() * self.settings.mouse_sensitivity;
        let scroll = self.input.take_scroll();
        if self.menu.is_none() {
            self.update_world(mouse, scroll, dt);
        }
        if let Some(title) = &mut self.title {
            title.advance(dt);
            // Люди за меню замерли, а море, трава и огонь живут.
            self.scene.wind.advance(dt);
        }
        self.update_roof_view();
        let promotions = self.scene.take_promotions();
        if !promotions.is_empty() {
            let text = |one: &Promotion| {
                let skill = settler_info::skill_name(one.skill).to_lowercase();
                format!("{} набрался опыта: {skill} {}", one.name, one.level)
            };
            self.show_notice(promotions.iter().map(text).collect());
        }
        let sounds = self.scene.take_sounds();
        // В главном меню море и ветер слышны в полную силу.
        let is_paused = self.menu.is_some() && self.title.is_none();
        let camera = self.title.as_ref().map_or(&self.camera, |t| &t.camera);
        self.audio
            .update(&self.scene, sounds, camera, is_paused, dt);
        if self.since_autosave > AUTOSAVE_PERIOD {
            self.save(Slot::Auto);
        }
        if let Some(result) = self.saves.take_result() {
            self.report_save(result);
        }
        self.update_plan();

        let mut panels = Vec::new();
        let mut widgets = Vec::new();
        if self.title.is_none() {
            widgets = self.button_widgets();
            panels = self.game_panels();
        }
        widgets.extend(self.notice_widgets());
        if self.settings.debug_panel {
            panels.push(Panel::plain(&self.debug_text()));
        }
        if let Some(menu) = &self.menu {
            panels.push(menu.panel(&self.settings));
        }
        let ui = Ui { widgets, panels };
        if let Some(running) = &mut self.running {
            let dug = self.scene.take_map_changes();
            if !dug.is_empty() {
                running.renderer.update_map(&self.scene.map, &dug)?;
            }
            // Оба вопроса задаём всегда: ответ сбрасывает отметку.
            let is_cover_changed = self.scene.take_cover_changes();
            if self.scene.take_structure_changes() {
                running.renderer.set_structures(&self.scene)?;
            } else if is_cover_changed {
                running.renderer.set_cover(&self.scene)?;
            }
            let camera = self.title.as_ref().map_or(&self.camera, |t| &t.camera);
            running.renderer.draw_frame(&self.scene, camera, &ui)?;
            let busy = now.elapsed().saturating_sub(running.renderer.waiting());
            self.frame_times.add_busy(busy);
        }
        Ok(())
    }

    /// Панели игры: дата, запасы и то, что выбрано.
    fn game_panels(&self) -> Vec<Panel> {
        let mut stock = Panel::plain(&format!("{}\n{}", self.date_text(), self.stock_text()));
        stock.anchor = Anchor::TopRight;
        let mut panels = vec![stock];
        // Таблица занимает это же место.
        if self.toolbar.is_table_open {
            return panels;
        }
        if let Some(settler) = self.scene.selected_settler() {
            panels.push(settler_info::panel(settler, &self.scene));
        }
        panels.extend(thing_info::panel(&self.scene));
        panels
    }

    /// Камера и всё, что движется в мире. Пока открыто меню, не вызывается.
    fn update_world(&mut self, mouse: Vec2, scroll: f32, dt: f32) {
        self.camera.rotate(mouse);
        let map_length = self.scene.map.length();
        self.camera.zoom(scroll, map_length);
        let direction = Vec2::new(
            self.input.axis(KeyCode::KeyD, KeyCode::KeyA),
            self.input.axis(KeyCode::KeyW, KeyCode::KeyS),
        );
        self.camera.pan(direction, dt, map_length);

        // Ветер, море и огонь живут и на паузе, как за главным меню.
        self.scene.wind.advance(dt);
        self.since_autosave += dt;
        if self.speed.is_paused() {
            return;
        }
        let time_speed = if self.input.is_pressed(KeyCode::KeyT) {
            self.scene.config.time.fast_speed
        } else {
            self.speed.factor()
        };
        let day_seconds = self.scene.config.time.day_seconds;
        self.scene.time.advance(dt * time_speed, day_seconds);
        let state = |scene: &Scene| {
            let activity = scene.selected_settler().map(Settler::activity);
            (scene.selection, activity)
        };
        let before = state(&self.scene);
        self.scene.update_settlers(dt * time_speed);
        if state(&self.scene) != before {
            self.update_title();
        }
    }

    fn debug_text(&self) -> String {
        let Some(running) = &self.running else {
            return String::new();
        };
        let tile = self.cursor_ray().and_then(|ray| self.scene.tile_under(ray));
        DebugInfo {
            times: &self.frame_times,
            stats: running.renderer.stats(),
            scene: &self.scene,
            camera: &self.camera,
            seed: self.seed,
            tile,
        }
        .text()
    }

    /// Начинает заново на следующей карте. Прежний мир можно вернуть из меню.
    fn next_map(&mut self, size: MapSize) -> Result<()> {
        let kept = self.save(Slot::Previous);
        let seed = self.seed.wrapping_add(1);
        log::info!("Карта: seed {seed}, {size:?}");
        self.enter(new_world(seed, size, self.scene.config.clone()))?;
        if kept {
            self.show_notice(vec![
                "Новый мир. Прежний можно вернуть: Esc, «Вернуть прежний мир»".to_owned(),
            ]);
        }
        Ok(())
    }

    /// «Новая игра» в главном меню.
    fn new_game(&mut self, size: MapSize) -> Result<()> {
        if self.title.as_ref().is_some_and(|title| title.is_played) {
            return self.next_map(size);
        }
        // За меню виден новый остров, в который ещё не играли. Если размер
        // подходит, в нём и начинаем.
        if self.scene.map.side() != size.side() {
            return self.enter(new_world(self.seed, size, self.scene.config.clone()));
        }
        self.speed = Speed::default();
        self.title = None;
        self.menu = None;
        Ok(())
    }

    /// Сохраняется и выходит в главное меню.
    fn leave_to_title(&mut self) {
        self.menu = None;
        // Меню покажет дату сохранения, поэтому ждём, пока файл запишется.
        if !self.save(Slot::Auto) {
            return;
        }
        let result = self.saves.finish();
        if !self.report_save(result) {
            return;
        }
        self.notice = None;
        self.toolbar.open = None;
        self.toolbar.is_table_open = false;
        self.select_tool(None);
        self.title = Some(Title::new(&self.scene, &self.camera, true));
        self.menu = Some(Menu::title(&self.saves));
    }

    /// Переходит в другой мир.
    fn enter(&mut self, world: World) -> Result<()> {
        self.title = None;
        self.menu = None;
        self.seed = world.seed;
        self.scene = world.scene;
        self.camera = world.camera;
        self.since_autosave = 0.0;
        self.speed = Speed::default();
        self.select_tool(None);
        if let Some(running) = &mut self.running {
            running.renderer.set_map(&self.scene.map)?;
            running.renderer.set_structures(&self.scene)?;
        }
        Ok(())
    }

    /// Сохраняет мир. Возвращает `false` и показывает почему, если не вышло.
    fn save(&mut self, slot: Slot) -> bool {
        let started = Instant::now();
        let result = self.saves.write(slot, self.seed, &self.scene, &self.camera);
        log::debug!("Сохранение {slot:?}: {:.1?}", started.elapsed());
        if slot == Slot::Auto {
            self.since_autosave = 0.0;
        }
        self.report_save(result)
    }

    fn save_by_hand(&mut self) {
        if self.save(Slot::Manual) {
            self.show_notice(vec![format!("Сохранено: {}", date_text(self.scene.date()))]);
        }
    }

    fn report_save(&mut self, result: Result<()>) -> bool {
        if let Err(error) = &result {
            log::error!("Не сохранилось: {error:#}");
            self.show_notice(vec![format!("Не сохранилось: {error:#}")]);
        }
        result.is_ok()
    }

    fn load(&mut self, slot: Slot) -> Result<()> {
        let world = match self.saves.read(slot, self.scene.config.clone()) {
            Ok(Some(world)) => world,
            Ok(None) => {
                self.show_notice(vec!["Такого сохранения нет".to_owned()]);
                return Ok(());
            }
            Err(error) => {
                log::error!("Не загрузилось: {error:#}");
                self.show_notice(vec!["Сохранение испорчено или от другой версии".to_owned()]);
                return Ok(());
            }
        };
        // Чтобы случайная загрузка ничего не стоила, нынешний мир тоже оставляем.
        // В главном меню за спиной автосохранение: его откладываем, только если
        // загружают не его само, и не откладываем остров, где ещё не играли.
        let is_kept = match &self.title {
            Some(title) => title.is_played && slot != Slot::Auto,
            None => true,
        };
        if is_kept {
            self.save(Slot::Previous);
        }
        self.enter(world)?;
        self.show_notice(vec![format!(
            "Загружено: {}",
            moment_text(Moment::of(&self.scene))
        )]);
        Ok(())
    }

    /// Включает и выключает вращение камеры мышью: курсор прячется и не покидает окно.
    fn set_rotating(&mut self, rotating: bool) {
        self.rotating = rotating;
        let Some(running) = &self.running else { return };
        let window = &running.window;

        window.set_cursor_visible(!rotating);
        let grabbed = if rotating {
            // Не каждая система умеет Locked, запасной вариант: Confined.
            window
                .set_cursor_grab(CursorGrabMode::Locked)
                .or_else(|_| window.set_cursor_grab(CursorGrabMode::Confined))
        } else {
            window.set_cursor_grab(CursorGrabMode::None)
        };
        if let Err(error) = grabbed {
            log::warn!("Не удалось изменить захват курсора: {error}");
        }
    }

    /// Размер буквы и окна в пикселях: от них зависит раскладка интерфейса.
    fn ui_metrics(&self) -> Option<(Vec2, Vec2)> {
        let running = self.running.as_ref()?;
        let size = running.window.inner_size();
        let screen = Vec2::new(size.width as f32, size.height as f32);
        Some((running.renderer.text_cell(), screen))
    }

    fn button_widgets(&self) -> Vec<Widget> {
        let Some((cell, screen)) = self.ui_metrics() else {
            return Vec::new();
        };
        let active = self.build_tool.as_ref().map(|tool| tool.tool);
        // Пока открыто меню, панель под ним не отзывается на мышь.
        let cursor = self.input.cursor.filter(|_| self.menu.is_none());
        let mut widgets = self.toolbar.widgets(&View {
            active,
            cursor,
            note: self.cost_note(),
            costs: &self.scene.config.construction,
            cell,
            screen,
        });
        widgets.extend(roster::widgets(&self.scene, cursor, cell, screen));
        if let Some(layout) = self.speed_layout() {
            widgets.extend(layout.widgets(self.speed, cursor));
        }
        if let Some(table) = self.duty_table() {
            widgets.extend(table.widgets(&self.scene, cursor));
        }
        widgets
    }

    /// Где стоят кнопки скорости.
    fn speed_layout(&self) -> Option<speed::Layout> {
        let (cell, screen) = self.ui_metrics()?;
        Some(speed::Layout {
            cell,
            screen,
            toolbar_right: self.toolbar.right(cell, screen),
            toolbar_top: self.toolbar.top(cell, screen),
        })
    }

    /// Где стоит таблица приоритетов. `None`, если она закрыта.
    fn duty_table(&self) -> Option<duty_table::Layout> {
        let (cell, screen) = self.ui_metrics()?;
        self.toolbar.is_table_open.then(|| duty_table::Layout {
            cell,
            screen,
            bottom: self.toolbar.top(cell, screen),
        })
    }

    /// Щелчок по таблице: `step` 1 делает работу важнее, -1 наоборот.
    /// Возвращает `false`, если курсор не над клеткой.
    fn press_table(&mut self, step: i32) -> bool {
        let pressed = self.input.cursor.zip(self.duty_table());
        let pressed = pressed.and_then(|(cursor, table)| table.press_at(&self.scene, cursor));
        if let Some((id, duty)) = pressed {
            self.scene.change_duty(id, duty, step);
        }
        pressed.is_some()
    }

    /// Наводит камеру на только что выбранного поселенца.
    fn show_settler(&mut self, place: Option<Vec3>) {
        if let Some(place) = place {
            self.camera.look_at(place);
            self.order_refused = false;
            self.update_title();
        }
    }

    fn show_notice(&mut self, lines: Vec<String>) {
        self.notice = Some((lines, Instant::now()));
    }

    /// Строки сообщения одна под другой, вверху посередине.
    fn notice_widgets(&self) -> Vec<Widget> {
        let (Some((lines, since)), Some((cell, screen))) = (&self.notice, self.ui_metrics()) else {
            return Vec::new();
        };
        if since.elapsed().as_secs_f32() > NOTICE_TIME {
            return Vec::new();
        }
        let line = |(row, text): (usize, &String)| {
            let size = (Vec2::new(text.chars().count() as f32 + 2.0, 1.4) * cell).round();
            let top = cell.y + row as f32 * size.y;
            Widget {
                rect: Rect {
                    min: Vec2::new(((screen.x - size.x) / 2.0).max(0.0), top).round(),
                    size,
                },
                hotkey: String::new(),
                text: text.clone(),
                look: Look::Label,
            }
        };
        lines.iter().enumerate().map(line).collect()
    }

    /// Перечитывает папку `config/`, не прерывая игру.
    fn reload_config(&mut self) {
        let (config, problems) = Config::load();
        self.scene.config = Arc::new(config);
        let mut lines = problems;
        if lines.is_empty() {
            lines.push("Баланс перечитан из папки config".to_owned());
        }
        self.show_notice(lines);
    }

    /// Какой сегодня день, сколько градусов на улице и какая погода.
    fn date_text(&self) -> String {
        let date = date_text(self.scene.date());
        let temperature = degrees(self.scene.outdoor_temperature());
        let days = self.scene.config.seasons.season_days;
        let weather = weather_name(self.scene.conditions());
        format!("{date} из {days}, {temperature}, {weather}")
    }

    /// Сколько чего лежит на карте и сколько ещё нужно строителям.
    fn stock_text(&self) -> String {
        let lines = Item::ALL.map(|item| {
            let (count, missing) = (self.scene.piles().count(item), self.scene.missing(item));
            let mut line = format!("{:<9} {count}", capitalized(material_name(item)));
            if missing > 0 {
                line += &format!(", нужно {missing}");
            }
            line
        });
        lines.join("\n")
    }

    /// Сколько материала уйдёт на то, что сейчас протягивают.
    fn cost_note(&self) -> Option<String> {
        let cost = self.scene.plan_cost(self.scene.plan?)?;
        let stock = self.scene.piles().count(cost.item);
        let name = capitalized(material_name(cost.item));
        (cost.count > 0).then(|| format!("{name}: нужно {}, есть {stock}", cost.count))
    }

    /// Курсор над кнопками, а не над миром.
    fn is_cursor_on_ui(&self) -> bool {
        let (Some(cursor), Some((cell, screen))) = (self.input.cursor, self.ui_metrics()) else {
            return false;
        };
        self.toolbar.covers(cursor, cell, screen)
            || roster::press_at(&self.scene, cursor, cell, screen).is_some()
            || self.speed_layout().is_some_and(|it| it.covers(cursor))
            || self
                .duty_table()
                .is_some_and(|table| table.covers(&self.scene, cursor))
    }

    fn press_ui(&mut self) {
        let (Some(cursor), Some((cell, screen))) = (self.input.cursor, self.ui_metrics()) else {
            return;
        };
        if self.press_table(1) {
            return;
        }
        if let Some(speed) = self.speed_layout().and_then(|it| it.press_at(cursor)) {
            self.speed.set(speed);
            return;
        }
        if let Some(id) = roster::press_at(&self.scene, cursor, cell, screen) {
            self.select_tool(None);
            let place = self.scene.select_settler(id);
            self.show_settler(place);
            return;
        }
        match self.toolbar.press_at(cursor, cell, screen) {
            Some(Press::Category(category)) => self.toggle_category(category),
            Some(Press::Duties) => self.toggle_table(),
            Some(Press::Material(material)) => self.toolbar.material = material,
            // Повторное нажатие на выбранный инструмент убирает его.
            Some(Press::Tool(tool)) => {
                let is_active = self.build_tool.as_ref().is_some_and(|t| t.tool == tool);
                self.select_tool((!is_active).then_some(tool));
            }
            None => {}
        }
    }

    fn toggle_table(&mut self) {
        // Инструмент убираем, а выбранного поселенца нет.
        if self.build_tool.is_some() {
            self.select_tool(None);
        }
        self.toolbar.toggle_table();
    }

    fn toggle_category(&mut self, category: Category) {
        self.toolbar.toggle(category);
        if self.build_tool.is_some() {
            self.select_tool(None);
        }
    }

    /// Луч из камеры через курсор.
    fn cursor_ray(&self) -> Option<Ray> {
        let cursor = self.input.cursor?;
        let size = self.running.as_ref()?.window.inner_size();
        if size.width == 0 || size.height == 0 {
            return None;
        }
        let size = Vec2::new(size.width as f32, size.height as f32);
        // Из пикселей (y вниз) в координаты экрана от -1 до 1 (y вверх).
        let screen = (cursor / size * 2.0 - 1.0) * Vec2::new(1.0, -1.0);
        Some(self.camera.ray(screen, size.x / size.y))
    }

    /// Решает, какие крыши спрятать: пока строят внутри, все, а обычно только над
    /// тем домом, куда смотрит игрок.
    fn update_roof_view(&mut self) {
        let tool = self.build_tool.as_ref().map(|tool| tool.tool);
        let is_roofing = tool == Some(Tool::Build(Structure::Roof));
        let mut peeked = Vec::new();
        if !is_roofing && self.title.is_none() {
            peeked.extend(self.scene.selected_settler().map(Settler::tile));
            peeked.extend(self.scene.selected_tile());
            if !self.is_cursor_on_ui()
                && let Some(ray) = self.cursor_ray()
            {
                peeked.extend(self.scene.tile_under(ray));
                // Скат закрывает собой землю за домом: навели на него, значит
                // навели на дом.
                peeked.extend(self.scene.roof_under(ray));
            }
        }
        self.scene.roof_view = RoofView {
            is_shown: self.are_roofs_shown && (tool.is_none() || is_roofing),
            peeked,
        };
    }

    /// Примеряет постройку под курсором.
    fn update_plan(&mut self) {
        let on_toolbar = self.is_cursor_on_ui();
        let plan = self.build_tool.as_ref().and_then(|tool| {
            // Над кнопками ничего не примеряем, если только уже не тянем.
            if on_toolbar && !tool.is_dragging() {
                return None;
            }
            let tile = self.scene.tile_under(self.cursor_ray()?)?;
            Some(tool.plan(tile, self.toolbar.material))
        });
        self.scene.set_plan(plan);
    }

    /// Левая кнопка нажата: начинает протягивать постройку или, вне режима
    /// строительства, выбирает поселенца, объект либо комнату.
    fn left_pressed(&mut self) {
        if self.is_cursor_on_ui() {
            self.audio.play(Effect::Click);
            self.press_ui();
            return;
        }
        let Some(ray) = self.cursor_ray() else { return };
        if let Some(tool) = &mut self.build_tool {
            if let Some(tile) = self.scene.tile_under(ray) {
                tool.start_drag(tile);
            }
            return;
        }
        self.scene.selection = self.scene.pick(ray);
        self.order_refused = false;
        log::debug!("Выбрано: {:?}", self.scene.selection);
        self.update_title();
    }

    /// Левая кнопка отпущена: строит то, что протянули.
    fn left_released(&mut self) -> Result<()> {
        // Курсор мог сдвинуться после прошлого кадра.
        self.update_plan();
        let dragged = self.build_tool.as_mut().is_some_and(BuildTool::stop_drag);
        if let (true, Some(plan)) = (dragged, self.scene.plan) {
            let changed = self.scene.execute(plan);
            log::debug!("{plan:?}: изменено {changed}");
            self.audio.play(if changed > 0 {
                Effect::Accept
            } else {
                Effect::Refuse
            });
        }
        Ok(())
    }

    /// Правая кнопка отпущена. Если камеру не вращали, это щелчок: отменяет
    /// строительство или отправляет выбранного поселенца к курсору
    /// (или рубить дерево под ним).
    fn right_released(&mut self) {
        let pressed = self.right_button.take().is_some();
        if self.rotating {
            self.set_rotating(false);
        } else if pressed && self.build_tool.is_some() {
            self.select_tool(None);
        } else if pressed && self.press_table(-1) {
            self.audio.play(Effect::Click);
        } else if pressed
            && !self.is_cursor_on_ui()
            && let Some(ray) = self.cursor_ray()
            && let Some(accepted) = self.scene.order_at(ray)
        {
            log::debug!("Приказ: {accepted}");
            self.audio.play(if accepted {
                Effect::Accept
            } else {
                Effect::Refuse
            });
            self.order_refused = !accepted;
            self.update_title();
        }
    }

    fn select_tool(&mut self, tool: Option<Tool>) {
        self.build_tool = tool.map(BuildTool::new);
        if let Some(tool) = tool {
            self.toolbar.show(tool);
        }
        self.scene.selection = None;
        self.update_title();
    }

    /// Пока в игре нет своего текста, подсказки выводим в заголовок окна.
    fn update_title(&self) {
        let Some(running) = &self.running else { return };
        let title = if let Some(tool) = &self.build_tool {
            format!("simrust: {}", tool.tool.name())
        } else if let Some(settler) = self.scene.selected_settler() {
            let state = if self.order_refused {
                "не получится: не дойти или занято"
            } else {
                activity_name(settler.activity())
            };
            format!("simrust: {}, {state}", settler.name)
        } else if let Some((name, _)) = thing_info::describe(&self.scene) {
            format!("simrust: {name}")
        } else {
            "simrust".to_owned()
        };
        running.window.set_title(&title);
    }

    /// Действия по нажатию клавиши. Движение камеры сюда не относится:
    /// для него важно, что клавиша зажата, а не момент нажатия.
    fn key_pressed(&mut self, event_loop: &ActiveEventLoop, key: KeyCode) {
        match key {
            // Esc отменяет по шагам: протягивание, инструмент, открытую
            // категорию, и только потом открывает меню.
            KeyCode::Escape if self.build_tool.is_some() => {
                let dragged = self.build_tool.as_mut().is_some_and(BuildTool::stop_drag);
                if !dragged {
                    self.select_tool(None);
                }
            }
            KeyCode::Escape if self.toolbar.open.is_some() => self.toolbar.open = None,
            KeyCode::Escape if self.toolbar.is_table_open => self.toggle_table(),
            KeyCode::KeyP => self.toggle_table(),
            KeyCode::Escape => {
                self.menu = Some(Menu::pause(&self.saves));
                self.input.release_all();
                self.right_button = None;
                self.set_rotating(false);
            }
            KeyCode::F5 => self.reload_config(),
            KeyCode::F6 => self.save_by_hand(),
            KeyCode::F9 => {
                if let Err(error) = self.load(Slot::Manual) {
                    self.fail(event_loop, error);
                }
            }
            KeyCode::F3 => {
                self.settings.debug_panel = !self.settings.debug_panel;
                self.settings.save();
            }
            KeyCode::KeyF => {
                // Инструмент сбрасывает выбор, а нам нужен следующий за выбранным.
                let current = self.scene.selection;
                self.select_tool(None);
                self.scene.selection = current;
                let place = self.scene.select_next_settler();
                self.show_settler(place);
            }
            KeyCode::KeyM if self.toolbar.open == Some(Category::Build) => {
                self.toolbar.material = self.toolbar.material.next();
            }
            KeyCode::KeyR => {
                self.are_roofs_shown = !self.are_roofs_shown;
                let text = if self.are_roofs_shown {
                    "Крыши видны (R)"
                } else {
                    "Крыши спрятаны (R)"
                };
                self.show_notice(vec![text.to_owned()]);
            }
            KeyCode::KeyN => {
                let size = MapSize::of(self.scene.map.side());
                if let Err(error) = self.next_map(size) {
                    self.fail(event_loop, error);
                }
            }
            _ => {
                if self.speed.press_key(key) {
                    self.audio.play(Effect::Click);
                } else if let Some(category) = Category::from_key(key) {
                    self.toggle_category(category);
                } else if let Some(tool) = self.toolbar.tool_for_key(key) {
                    self.select_tool(Some(tool));
                }
            }
        }
    }

    fn menu_key(&mut self, event_loop: &ActiveEventLoop, key: KeyCode) {
        let Some(menu) = &mut self.menu else { return };
        let settings = &mut self.settings;
        let outcome = match key {
            KeyCode::Escape => menu.back(),
            KeyCode::ArrowUp | KeyCode::KeyW => {
                menu.move_selection(-1);
                Outcome::Nothing
            }
            KeyCode::ArrowDown | KeyCode::KeyS => {
                menu.move_selection(1);
                Outcome::Nothing
            }
            KeyCode::ArrowLeft | KeyCode::KeyA => menu.change(settings, -1),
            KeyCode::ArrowRight | KeyCode::KeyD => menu.change(settings, 1),
            KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space => menu.activate(settings),
            _ => Outcome::Nothing,
        };
        self.finish_menu_action(event_loop, outcome);
    }

    /// Выбирает пункт меню под курсором. Возвращает `false`, если курсор мимо.
    fn point_at_menu(&mut self) -> bool {
        let (Some(menu), Some(running), Some(cursor)) =
            (&mut self.menu, &self.running, self.input.cursor)
        else {
            return false;
        };
        let size = running.window.inner_size();
        let screen = Vec2::new(size.width as f32, size.height as f32);
        menu.panel(&self.settings)
            .line_at(cursor, running.renderer.text_cell(), screen)
            .is_some_and(|line| menu.select_line(line))
    }

    fn menu_click(&mut self, event_loop: &ActiveEventLoop) {
        if self.point_at_menu()
            && let Some(menu) = &mut self.menu
        {
            let outcome = menu.activate(&mut self.settings);
            self.finish_menu_action(event_loop, outcome);
        }
    }

    fn finish_menu_action(&mut self, event_loop: &ActiveEventLoop, outcome: Outcome) {
        if outcome != Outcome::Nothing {
            self.audio.play(Effect::Click);
        }
        match outcome {
            Outcome::Nothing | Outcome::PageTurned => {}
            Outcome::SettingsChanged => {
                self.settings.save();
                if let Err(error) = self.apply_settings() {
                    self.fail(event_loop, error);
                }
            }
            Outcome::Close => self.menu = None,
            Outcome::Save => {
                self.menu = None;
                self.save_by_hand();
            }
            Outcome::NewGame(size) => {
                if let Err(error) = self.new_game(size) {
                    self.fail(event_loop, error);
                }
            }
            Outcome::Leave => self.leave_to_title(),
            Outcome::Load(slot) => {
                // Из главного меню уходим, только если загрузилось.
                if self.title.is_none() {
                    self.menu = None;
                }
                if let Err(error) = self.load(slot) {
                    self.fail(event_loop, error);
                }
            }
            Outcome::Quit => event_loop.exit(),
        }
    }

    /// Передаёт настройки окну и рендеру. Остальные читаются прямо в кадре.
    fn apply_settings(&mut self) -> Result<()> {
        self.audio.set_volume(volume(&self.settings));
        let Some(running) = &mut self.running else {
            return Ok(());
        };
        running.renderer.set_vsync(self.settings.vsync);
        running
            .renderer
            .set_quality(self.settings.graphics.quality())?;
        let window = &running.window;
        if window.fullscreen().is_some() != self.settings.fullscreen {
            // Окно без рамки во весь экран: видеорежим монитора не меняется.
            let mode = self
                .settings
                .fullscreen
                .then_some(Fullscreen::Borderless(None));
            window.set_fullscreen(mode);
        }
        Ok(())
    }

    fn fail(&mut self, event_loop: &ActiveEventLoop, error: anyhow::Error) {
        self.result = Err(error);
        event_loop.exit();
    }
}

/// Мир из автосохранения: он виден за главным меню. `None`, если его нет или оно не читается.
fn last_world(
    saves: &mut Saves,
    config: &Arc<Config>,
    problems: &mut Vec<String>,
) -> Option<World> {
    match saves.read(Slot::Auto, config.clone()) {
        Ok(world) => world,
        Err(error) => {
            log::error!("Автосохранение не прочитано: {error:#}");
            problems.push("Автосохранение испорчено, открыть его не удалось".to_owned());
            match saves.set_aside(Slot::Auto) {
                Ok(path) => log::warn!("Оно отложено в {}", path.display()),
                Err(error) => log::error!("Отложить его не удалось: {error:#}"),
            }
            None
        }
    }
}

fn volume(settings: &Settings) -> Volume {
    Volume {
        master: settings.volume as f32 / 100.0,
        ambience: settings.ambience as f32 / 100.0,
    }
}

fn new_world(seed: i32, size: MapSize, config: Arc<Config>) -> World {
    let started = Instant::now();
    let scene = Scene::generate(seed, size, config);
    log::debug!("Карта {size:?} создана за {:.1?}", started.elapsed());
    let mut camera = Camera::new();
    if let Some(settler) = scene.settlers.first() {
        camera.look_at(settler.place());
    }
    World {
        seed,
        scene,
        camera,
    }
}

fn activity_name(activity: Activity) -> &'static str {
    match activity {
        Activity::Resting => "отдыхает",
        Activity::Wandering => "гуляет",
        Activity::FollowingOrder => "идёт по приказу",
        Activity::GoingToChop => "идёт рубить дерево",
        Activity::Chopping => "рубит дерево",
        Activity::GoingToMine => "идёт копать скалу",
        Activity::Mining => "копает скалу",
        Activity::FetchingWood => "идёт за древесиной",
        Activity::DeliveringWood => "несёт древесину",
        Activity::GoingToBuild => "идёт строить",
        Activity::Building => "строит",
        Activity::GoingToGather => "идёт собирать ягоды",
        Activity::Gathering => "собирает ягоды",
        Activity::GoingToFish => "идёт рыбачить",
        Activity::Fishing => "рыбачит",
        Activity::GoingToField => "идёт на грядки",
        Activity::Tilling => "копает грядку",
        Activity::Sowing => "сеет репу",
        Activity::Harvesting => "собирает репу",
        Activity::FetchingCargo => "идёт за грузом",
        Activity::Storing => "несёт на склад",
        Activity::GoingToEat => "идёт поесть",
        Activity::Eating => "ест",
        Activity::GoingToSleep => "идёт спать",
        Activity::Sleeping => "спит",
        Activity::GoingToWarm => "идёт греться",
        Activity::Warming => "греется",
        Activity::Refueling => "несёт дрова",
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.running.is_some() {
            return;
        }
        match Self::start(event_loop, &self.scene, &self.settings) {
            Ok(running) => {
                self.running = Some(running);
                if let Err(error) = self.apply_settings() {
                    self.fail(event_loop, error);
                }
            }
            Err(error) => self.fail(event_loop, error),
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(_) => {
                if let Some(running) = &mut self.running {
                    running.renderer.request_resize();
                }
            }
            WindowEvent::Focused(false) => {
                self.input.release_all();
                if let Some(tool) = &mut self.build_tool {
                    tool.stop_drag();
                }
                self.right_button = None;
                self.set_rotating(false);
            }
            WindowEvent::KeyboardInput { event, .. } => {
                // PhysicalKey: место клавиши, а не буква. Поэтому WASD работает
                // и в русской раскладке.
                if let PhysicalKey::Code(key) = event.physical_key {
                    // repeat: система повторяет нажатие, пока клавишу держат.
                    if event.state == ElementState::Pressed && !event.repeat {
                        if self.menu.is_some() {
                            self.menu_key(event_loop, key);
                        } else {
                            self.key_pressed(event_loop, key);
                        }
                    }
                    self.input
                        .set_key(key, event.state == ElementState::Pressed);
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.input.cursor = Some(Vec2::new(position.x as f32, position.y as f32));
                self.point_at_menu();
            }
            WindowEvent::MouseWheel { delta, .. } => self.input.add_scroll(match delta {
                MouseScrollDelta::LineDelta(_, lines) => lines,
                // Тачпады присылают пиксели. Считаем 50 пикселей одним щелчком.
                MouseScrollDelta::PixelDelta(pixels) => pixels.y as f32 / 50.0,
            }),
            WindowEvent::MouseInput {
                button: MouseButton::Left,
                state,
                ..
            } => match state {
                ElementState::Pressed if self.menu.is_some() => self.menu_click(event_loop),
                ElementState::Pressed if !self.rotating => self.left_pressed(),
                ElementState::Pressed => {}
                ElementState::Released => {
                    if let Err(error) = self.left_released() {
                        self.fail(event_loop, error);
                    }
                }
            },
            WindowEvent::MouseInput {
                button: MouseButton::Right,
                state,
                ..
            } => match state {
                ElementState::Pressed if self.menu.is_none() => {
                    self.right_button = Some(Vec2::ZERO)
                }
                ElementState::Pressed => {}
                ElementState::Released => self.right_released(),
            },
            WindowEvent::RedrawRequested => {
                if let Err(error) = self.frame() {
                    self.fail(event_loop, error);
                }
            }
            _ => {}
        }
    }

    fn device_event(&mut self, _: &ActiveEventLoop, _: DeviceId, event: DeviceEvent) {
        // «Сырое» движение мыши: приходит, даже когда курсор упёрся в край.
        if let DeviceEvent::MouseMotion { delta: (x, y) } = event
            && let Some(moved) = &mut self.right_button
        {
            let delta = Vec2::new(x as f32, y as f32);
            *moved += delta;
            if self.rotating {
                self.input.add_mouse_delta(delta);
            } else if moved.length() > DRAG_THRESHOLD {
                self.set_rotating(true);
            }
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        // Все события обработаны, просим следующий кадр. Свёрнутое окно не рисуем:
        // цикл заснёт до нового события и не будет зря греть процессор.
        event_loop.set_control_flow(ControlFlow::Wait);
        let Some(running) = &mut self.running else {
            return;
        };
        let size = running.window.inner_size();
        if size.width == 0 || size.height == 0 {
            return;
        }
        if let Some(duration) = self.settings.frame_duration() {
            let now = Instant::now();
            if now < running.next_frame {
                // Для предела FPS ещё рано: спим до нужного момента.
                event_loop.set_control_flow(ControlFlow::WaitUntil(running.next_frame));
                return;
            }
            // Отсчёт от прошлого срока, а не от «сейчас», иначе набегали бы
            // опоздания. Но если отстали сильно, догонять не пытаемся.
            running.next_frame = (running.next_frame + duration).max(now);
        }
        running.window.request_redraw();
    }

    fn exiting(&mut self, _: &ActiveEventLoop) {
        // Мир за главным меню уже сохранён, или в него ещё не играли.
        if self.title.is_none() {
            self.save(Slot::Auto);
        }
        if let Err(error) = self.saves.finish() {
            log::error!("Не сохранилось: {error:#}");
        }
        // Освобождаем Vulkan, пока окно ещё существует.
        self.running = None;
    }
}
