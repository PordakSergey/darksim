//! Переход в другой мир: новая игра и загрузка сохранения.
//!
//! Мир готовится в отдельном потоке, иначе окно замерло бы и система решила бы,
//! что игра зависла. Прежний мир остаётся на месте, пока новый не готов: если
//! сохранение не прочитается, игрок просто вернётся туда, где был.

use std::{
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
    },
    thread::{self, JoinHandle},
};

use anyhow::{Result, anyhow};

use super::{App, new_world, speed::Speed, thing_info::moment_text};
use crate::{
    render::MapData,
    save::{self, Moment, Slot, World},
    ui::Curtain,
    world::MapSize,
};

/// За сколько секунд экран загрузки появляется и исчезает.
const FADE_IN: f32 = 0.15;
const FADE_OUT: f32 = 0.45;
/// Какую часть полосы занимает сам мир. Остальное: земля, трава и отправка
/// всего этого в видеокарту.
const WORLD_SHARE: f32 = 0.3;
const MAP_SHARE: f32 = 0.6;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Goal {
    NewGame,
    Save(Slot),
}

impl Goal {
    fn title(self) -> &'static str {
        match self {
            Goal::NewGame => "Новая игра",
            Goal::Save(_) => "Загрузка",
        }
    }

    /// Что делается, когда готова такая часть.
    fn step(self, progress: f32) -> &'static str {
        match self {
            _ if progress >= 1.0 => "Готово",
            Goal::NewGame if progress < WORLD_SHARE => "Поднимаем остров из моря",
            Goal::Save(_) if progress < WORLD_SHARE => "Читаем сохранение",
            _ if progress < WORLD_SHARE + MAP_SHARE => "Раскладываем землю, скалы и траву",
            _ => "Зажигаем свет",
        }
    }
}

/// Какая часть готова. Пишет поток, читает экран.
#[derive(Clone, Default)]
struct Progress(Arc<AtomicU32>);

impl Progress {
    // Атомарных дробей в Rust нет, поэтому храним биты числа.
    fn set(&self, share: f32) {
        self.0.store(share.to_bits(), Ordering::Relaxed);
    }

    fn get(&self) -> f32 {
        f32::from_bits(self.0.load(Ordering::Relaxed))
    }
}

/// Мир и всё, что для него пора отправить в видеокарту.
struct Loaded {
    world: World,
    map: MapData,
}

pub struct Loading {
    goal: Goal,
    progress: Progress,
    /// `None`, когда всё готово и экран исчезает.
    task: Option<JoinHandle<Result<Loaded>>>,
    opacity: f32,
}

impl Loading {
    fn start(goal: Goal, make: impl FnOnce() -> Result<World> + Send + 'static) -> Self {
        let progress = Progress::default();
        let report = progress.clone();
        let task = thread::spawn(move || {
            let world = make()?;
            report.set(WORLD_SHARE);
            let map = MapData::new(&world.scene.map, &|share| {
                report.set(WORLD_SHARE + MAP_SHARE * share);
            });
            Ok(Loaded { world, map })
        });
        Self {
            goal,
            progress,
            task: Some(task),
            opacity: 0.0,
        }
    }

    /// Готовить нечего: экран сразу начинает исчезать.
    fn done(goal: Goal) -> Self {
        let progress = Progress::default();
        progress.set(1.0);
        Self {
            goal,
            progress,
            task: None,
            opacity: 1.0,
        }
    }

    /// Мир ещё не готов: игра стоит, а клавиши и мышь не действуют.
    fn is_busy(&self) -> bool {
        self.task.is_some()
    }

    fn advance(&mut self, dt: f32) {
        self.opacity = if self.is_busy() {
            (self.opacity + dt / FADE_IN).min(1.0)
        } else {
            (self.opacity - dt / FADE_OUT).max(0.0)
        };
    }

    /// Отдаёт готовый мир. Менять миры можно, только когда игры не видно.
    fn take_result(&mut self) -> Option<Result<Loaded>> {
        let is_ready = self.task.as_ref().is_some_and(JoinHandle::is_finished);
        if !is_ready || self.opacity < 1.0 {
            return None;
        }
        let result = self.task.take()?.join();
        Some(result.unwrap_or_else(|_| Err(anyhow!("загрузка прервалась"))))
    }

    pub fn curtain(&self) -> Curtain {
        let progress = self.progress.get();
        Curtain {
            title: self.goal.title().to_owned(),
            step: self.goal.step(progress).to_owned(),
            progress,
            opacity: self.opacity,
        }
    }
}

impl App {
    pub(super) fn is_loading(&self) -> bool {
        self.loading.as_ref().is_some_and(Loading::is_busy)
    }

    /// Начинает заново на следующей карте. Прежний мир можно вернуть из меню.
    pub(super) fn next_map(&mut self, size: MapSize) {
        self.create(self.seed.wrapping_add(1), size);
    }

    /// «Новая игра» в главном меню.
    pub(super) fn new_game(&mut self, size: MapSize) {
        if self.title.as_ref().is_some_and(|title| title.is_played) {
            return self.next_map(size);
        }
        // За меню виден новый остров, в который ещё не играли. Если размер
        // подходит, в нём и начинаем.
        if self.scene.map.side() != size.side() {
            return self.create(self.seed, size);
        }
        self.speed = Speed::default();
        self.title = None;
        self.menu = None;
        self.loading = Some(Loading::done(Goal::NewGame));
    }

    fn create(&mut self, seed: i32, size: MapSize) {
        log::info!("Карта: seed {seed}, {size:?}");
        let config = self.scene.config.clone();
        self.begin(Loading::start(Goal::NewGame, move || {
            Ok(new_world(seed, size, config))
        }));
    }

    pub(super) fn load(&mut self, slot: Slot) {
        let path = match self.saves.locate(slot) {
            Ok(Some(path)) => path,
            Ok(None) => return self.show_notice(vec!["Такого сохранения нет".to_owned()]),
            Err(error) => {
                self.report_save(Err(error));
                return;
            }
        };
        let config = self.scene.config.clone();
        self.begin(Loading::start(Goal::Save(slot), move || {
            save::read_file(&path, config)
        }));
    }

    fn begin(&mut self, loading: Loading) {
        self.loading = Some(loading);
        self.notice = None;
        // Отпускание кнопок придёт уже в другом мире.
        if let Some(tool) = &mut self.build_tool {
            tool.stop_drag();
        }
        self.right_button = None;
        self.set_rotating(false);
    }

    /// Двигает экран загрузки и меняет мир, когда новый готов.
    pub(super) fn update_loading(&mut self, dt: f32) -> Result<()> {
        let Some(loading) = &mut self.loading else {
            return Ok(());
        };
        loading.advance(dt);
        if !loading.is_busy() && loading.opacity <= 0.0 {
            self.loading = None;
            return Ok(());
        }
        let Some(result) = loading.take_result() else {
            return Ok(());
        };
        let (goal, progress) = (loading.goal, loading.progress.clone());
        match result {
            Ok(loaded) => {
                self.accept(goal, loaded)?;
                progress.set(1.0);
            }
            Err(error) => {
                log::error!("Не загрузилось: {error:#}");
                self.loading = None;
                self.show_notice(vec![
                    match goal {
                        Goal::NewGame => "Не получилось создать мир",
                        Goal::Save(_) => "Сохранение испорчено или от другой версии",
                    }
                    .to_owned(),
                ]);
            }
        }
        Ok(())
    }

    fn accept(&mut self, goal: Goal, loaded: Loaded) -> Result<()> {
        // Чтобы случайная загрузка ничего не стоила, нынешний мир тоже оставляем.
        // В главном меню за спиной автосохранение: его откладываем, только если
        // загружают не его само, и не откладываем остров, где ещё не играли.
        let is_kept = match &self.title {
            Some(title) => title.is_played && goal != Goal::Save(Slot::Auto),
            None => true,
        };
        let is_kept = is_kept && self.save(Slot::Previous);
        self.enter(loaded)?;
        match goal {
            Goal::NewGame if is_kept => self.show_notice(vec![
                "Новый мир. Прежний можно вернуть: Esc, «Вернуть прежний мир»".to_owned(),
            ]),
            Goal::NewGame => {}
            Goal::Save(_) => {
                let moment = moment_text(Moment::of(&self.scene));
                self.show_notice(vec![format!("Загружено: {moment}")]);
            }
        }
        Ok(())
    }

    /// Переходит в другой мир.
    fn enter(&mut self, Loaded { world, map }: Loaded) -> Result<()> {
        self.title = None;
        self.menu = None;
        self.seed = world.seed;
        self.scene = world.scene;
        self.camera = world.camera;
        self.since_autosave = 0.0;
        self.speed = Speed::default();
        self.select_tool(None);
        if let Some(running) = &mut self.running {
            running.renderer.set_map(map)?;
            running.renderer.set_structures(&self.scene)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn wait(loading: &Loading) {
        while !loading.task.as_ref().unwrap().is_finished() {
            thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn world_changes_only_behind_a_closed_curtain() {
        let make = || Ok(new_world(3, MapSize::Small, Default::default()));
        let mut loading = Loading::start(Goal::NewGame, make);
        wait(&loading);
        assert!(loading.take_result().is_none(), "игру ещё видно");
        assert!(loading.is_busy());
        loading.advance(FADE_IN);
        let loaded = loading.take_result().unwrap().unwrap();
        assert_eq!(loaded.world.seed, 3);
        assert!(!loading.is_busy());
        assert_eq!(loading.curtain().opacity, 1.0);
        loading.advance(FADE_OUT);
        assert_eq!(loading.curtain().opacity, 0.0);
    }

    #[test]
    fn broken_save_and_crash_are_errors() {
        let failures: [fn() -> Result<World>; 2] = [
            || Err(anyhow!("файл повреждён")),
            || panic!("так и задумано"),
        ];
        for make in failures {
            let mut loading = Loading::start(Goal::Save(Slot::Manual), make);
            wait(&loading);
            loading.advance(FADE_IN);
            assert!(loading.take_result().unwrap().is_err());
        }
    }

    #[test]
    fn every_step_has_its_words() {
        let words = |goal: Goal| [0.0, 0.5, 0.95, 1.0].map(|share| goal.step(share));
        let new = words(Goal::NewGame);
        let save = words(Goal::Save(Slot::Auto));
        assert_ne!(new[0], save[0]);
        assert_eq!(new[1..], save[1..]);
        assert!(new.windows(2).all(|pair| pair[0] != pair[1]));
    }
}
