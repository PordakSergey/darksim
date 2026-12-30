//! Сохранения: весь мир в одном файле.
//!
//! Файл состоит из двух строк JSON. Первая короткая: что это за мир и какой в
//! нём день, её читает меню. Вторая сам мир (`Scene`) и камера.

pub mod pairs;

use std::{
    env,
    ffi::OsStr,
    fs,
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
    sync::Arc,
    thread::{self, JoinHandle},
};

use anyhow::{Context as _, Result, anyhow, ensure};
use glam::Vec3;
use serde::{Deserialize, Serialize};

use crate::{
    config::Config,
    world::{Camera, Date, Scene},
};

/// Увеличивай, только если старые сохранения прочитать уже нельзя.
const VERSION: u32 = 1;

/// Какое из сохранений.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Slot {
    /// Игра пишет его сама, и этот мир виден за главным меню.
    Auto,
    /// Сделанное игроком.
    Manual,
    /// Мир, из которого ушли: создали новый или загрузили другой.
    Previous,
}

impl Slot {
    pub const ALL: [Self; 3] = [Self::Auto, Self::Manual, Self::Previous];

    fn file_name(self) -> &'static str {
        match self {
            Self::Auto => "autosave.json",
            Self::Manual => "save.json",
            Self::Previous => "previous.json",
        }
    }
}

/// Когда сделано сохранение, по игровым часам.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Moment {
    pub date: Date,
    pub hours: f32,
}

impl Moment {
    pub fn of(scene: &Scene) -> Self {
        Self {
            date: scene.date(),
            hours: scene.time.hours(),
        }
    }
}

/// Первая строка файла.
#[derive(Serialize, Deserialize)]
struct Header {
    version: u32,
    moment: Moment,
}

/// Мир вместе с тем, откуда на него смотрят.
pub struct World {
    /// Номер карты, из которого вырос мир.
    pub seed: i32,
    pub scene: Scene,
    pub camera: Camera,
}

/// То же для записи: чтобы сохранить мир, копировать его не нужно.
#[derive(Serialize)]
struct BodyRef<'a> {
    seed: i32,
    from_corner: bool,
    has_ores: bool,
    camera: &'a Camera,
    scene: &'a Scene,
}

#[derive(Deserialize)]
struct Body {
    seed: i32,
    /// Раньше точка (0, 0) была в середине карты, теперь она в углу.
    #[serde(default)]
    from_corner: bool,
    /// Раньше руды в скалах не было. Тогда раскладываем её при чтении.
    #[serde(default)]
    has_ores: bool,
    camera: Camera,
    scene: Scene,
}

/// Папка игры у пользователя: там настройки и сохранения.
pub fn user_folder() -> Option<PathBuf> {
    // Windows: %APPDATA%, остальные системы: ~/.config.
    let base = env::var_os("APPDATA")
        .or_else(|| env::var_os("XDG_CONFIG_HOME"))
        .map(PathBuf::from)
        .or_else(|| Some(PathBuf::from(env::var_os("HOME")?).join(".config")))?;
    Some(base.join("simrust"))
}

/// Пишет сохранения в отдельном потоке: диск бывает медленным, и игра
/// дёргалась бы.
pub struct Saves {
    folder: Option<PathBuf>,
    writing: Option<JoinHandle<Result<()>>>,
}

impl Saves {
    pub fn new() -> Self {
        Self {
            folder: user_folder().map(|folder| folder.join("saves")),
            writing: None,
        }
    }

    fn path(&self, slot: Slot) -> Result<PathBuf> {
        let folder = self.folder.as_ref();
        let folder = folder.context("не найдена папка пользователя")?;
        Ok(folder.join(slot.file_name()))
    }

    /// Начинает запись. Об ошибке диска сообщит `take_result` или `finish`.
    pub fn write(&mut self, slot: Slot, seed: i32, scene: &Scene, camera: &Camera) -> Result<()> {
        // Дожидаемся прошлой записи: два потока не должны писать в один файл.
        self.finish()?;
        let path = self.path(slot)?;
        let text = to_text(seed, scene, camera)?;
        self.writing = Some(thread::spawn(move || write_file(&path, &text)));
        Ok(())
    }

    /// Чем кончилась запись, если она уже кончилась.
    pub fn take_result(&mut self) -> Option<Result<()>> {
        let is_done = self.writing.as_ref().is_some_and(JoinHandle::is_finished);
        is_done.then(|| self.finish())
    }

    /// Дожидается конца записи.
    pub fn finish(&mut self) -> Result<()> {
        match self.writing.take() {
            Some(thread) => thread
                .join()
                .map_err(|_| anyhow!("запись сохранения прервалась"))?,
            None => Ok(()),
        }
    }

    /// Читает мир. `Ok(None)`, если такого сохранения нет.
    pub fn read(&mut self, slot: Slot, config: Arc<Config>) -> Result<Option<World>> {
        let path = self.locate(slot)?;
        path.map(|path| read_file(&path, config)).transpose()
    }

    /// Где лежит сохранение. `None`, если его нет. Сначала дожидается конца
    /// записи, поэтому файл уже можно читать, хоть и в другом потоке.
    pub fn locate(&mut self, slot: Slot) -> Result<Option<PathBuf>> {
        self.finish()?;
        let path = self.path(slot)?;
        Ok(path.try_exists()?.then_some(path))
    }

    /// Когда сделано сохранение. `None`, если его нет или оно не читается.
    pub fn moment(&self, slot: Slot) -> Option<Moment> {
        let file = fs::File::open(self.path(slot).ok()?).ok()?;
        let mut line = String::new();
        BufReader::new(file).read_line(&mut line).ok()?;
        let header: Header = serde_json::from_str(&line).ok()?;
        Some(header.moment)
    }

    /// Откладывает непрочитанный файл в сторону, чтобы новое автосохранение
    /// его не стёрло. Возвращает новое место.
    pub fn set_aside(&self, slot: Slot) -> Result<PathBuf> {
        let path = self.path(slot)?;
        let number = (1..).find(|number| !broken_name(&path, *number).exists());
        let aside = broken_name(&path, number.unwrap_or(1));
        fs::rename(&path, &aside)?;
        Ok(aside)
    }
}

/// Читает мир из файла, который нашёл `Saves::locate`.
pub fn read_file(path: &Path, config: Arc<Config>) -> Result<World> {
    from_text(&fs::read_to_string(path)?, config)
}

fn broken_name(path: &Path, number: u32) -> PathBuf {
    let stem = path.file_stem().and_then(OsStr::to_str).unwrap_or("save");
    path.with_file_name(format!("{stem}.broken{number}.json"))
}

fn to_text(seed: i32, scene: &Scene, camera: &Camera) -> Result<String> {
    let header = Header {
        version: VERSION,
        moment: Moment::of(scene),
    };
    let body = BodyRef {
        seed,
        from_corner: true,
        has_ores: true,
        camera,
        scene,
    };
    let (header, body) = (
        serde_json::to_string(&header)?,
        serde_json::to_string(&body)?,
    );
    Ok(format!("{header}\n{body}\n"))
}

fn from_text(text: &str, config: Arc<Config>) -> Result<World> {
    let (header, body) = text.split_once('\n').context("файл обрывается")?;
    let header: Header = serde_json::from_str(header).context("не похоже на сохранение")?;
    ensure!(
        header.version == VERSION,
        "сохранение версии {}, а игра читает {VERSION}",
        header.version
    );
    let body: Body = serde_json::from_str(body).context("файл повреждён")?;
    let mut scene = body.scene;
    let mut camera = body.camera;
    if !body.from_corner {
        let half = scene.map.length() / 2.0;
        let shift = Vec3::new(half, 0.0, half);
        scene.shift(shift);
        camera.shift(shift);
    }
    if !body.has_ores {
        scene.map.place_ores(body.seed);
    }
    scene.restore(config)?;
    Ok(World {
        seed: body.seed,
        scene,
        camera,
    })
}

/// Сначала пишем рядом, потом переименовываем. Если компьютер выключится
/// посередине, прежнее сохранение останется целым.
fn write_file(path: &Path, text: &str) -> Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let draft = path.with_extension("tmp");
    fs::write(&draft, text)?;
    fs::rename(&draft, path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{Area, Duty, MapSize, Plan, SettlerId, Structure};

    /// Мир, в котором происходит всё сразу.
    fn busy_world() -> Scene {
        let mut scene = Scene::generate(13, Default::default(), Default::default());
        let (x, z) = scene.settlers[0].tile();
        let near = |a: i32, b: i32, c: i32, d: i32| Area::between((x + a, z + b), (x + c, z + d));
        scene.execute(Plan::Chop(near(-12, -12, -2, 2)));
        scene.execute(Plan::Mine(near(-8, -14, 8, -4)));
        scene.execute(Plan::Gather(near(-20, -20, 20, 20)));
        scene.execute(Plan::Stock(near(2, 5, 5, 6)));
        scene.execute(Plan::Farm(near(-6, 4, -3, 6)));
        assert!(scene.execute(Plan::Fish(near(-30, -30, 30, 30))) > 0);
        scene.build_now(Plan::walls(near(3, -2, 7, 2)));
        scene.build_now(Plan::single(Structure::Door, (x + 3, z)));
        scene.build_now(Plan::single(Structure::Hearth, (x + 5, z)));
        scene.build_now(Plan::single(Structure::WallTorch, (x + 4, z - 1)));
        assert!(scene.structures().wall_torch((x + 4, z - 1)).is_some());
        scene.execute(Plan::single(Structure::WallTorch, (x + 6, z + 1)));
        scene.build_now(Plan::roof(near(3, -2, 5, 2)));
        scene.execute(Plan::roof(near(6, -2, 7, 2)));
        scene.execute(Plan::floor(near(4, -1, 6, 1)).in_stone());
        scene.change_duty(SettlerId(0), Duty::Mine, 1);
        scene.change_duty(SettlerId(1), Duty::Build, -1);
        advance(&mut scene, 150);
        scene
    }

    fn advance(scene: &mut Scene, seconds: u32) {
        for _ in 0..seconds * 10 {
            scene.time.advance(0.1, scene.config.time.day_seconds);
            scene.update_settlers(0.1);
        }
    }

    /// Загруженный мир не просто похож, а живёт дальше точно так же.
    #[test]
    fn loaded_world_goes_on_exactly_like_the_original() {
        let camera = Camera::new();
        let mut original = busy_world();
        let text = to_text(7, &original, &camera).unwrap();
        let mut loaded = from_text(&text, Default::default()).unwrap();
        assert_eq!(loaded.seed, 7);
        assert_eq!(to_text(7, &loaded.scene, &loaded.camera).unwrap(), text);

        let room = |scene: &Scene| scene.structures().rooms().count();
        assert_eq!(room(&loaded.scene), room(&original));
        assert!(room(&original) > 0);
        assert!(loaded.scene.light_mask() == original.light_mask());

        advance(&mut original, 120);
        advance(&mut loaded.scene, 120);
        let after = |scene| to_text(7, scene, &camera).unwrap();
        assert!(after(&original) != text, "мир изменился");
        assert!(after(&original) == after(&loaded.scene), "миры разошлись");
    }

    #[test]
    fn old_worlds_get_their_ores() {
        let scene = Scene::generate(1, MapSize::Small, Default::default());
        let text = to_text(1, &scene, &Camera::new()).unwrap();
        let (start, _) = text.split_once(",\"ores\":").unwrap();
        let rest = &text[start.len()..];
        let end = rest.find("]]").map_or(0, |end| end + 2);
        let old = format!("{start}{}", &rest[end..]).replace("\"has_ores\":true,", "");
        assert!(old.len() < text.len());
        let loaded = from_text(&old, Default::default()).unwrap().scene;
        for (x, z, _) in scene.map.tiles() {
            let tile = (x as i32, z as i32);
            assert_eq!(loaded.map.ore(tile), scene.map.ore(tile));
        }
    }

    #[test]
    fn bad_files_are_refused_not_crashed() {
        let scene = Scene::generate(1, Default::default(), Default::default());
        let text = to_text(1, &scene, &Camera::new()).unwrap();
        let read = |text: &str| from_text(text, Default::default());
        assert!(read(&text).is_ok());
        assert!(read("").is_err());
        assert!(read(&text[..text.len() / 2]).is_err());
        let newer = text.replacen("\"version\":1", "\"version\":99", 1);
        let error = read(&newer).err().unwrap().to_string();
        assert!(error.contains("99"), "{error}");
        // Поля, которого в старом сохранении ещё не было, ошибкой не считаем.
        let older = text.replacen("\"warmth\":1.0", "\"ignored\":1.0", 1);
        assert!(older != text, "нечего убирать");
        assert!(read(&older).is_ok(), "{:#}", read(&older).err().unwrap());
        // Чертежи из времён, когда крыш ещё не было.
        let mut scene = busy_world();
        let (x, z) = scene.settlers[0].tile();
        let near = Area::between((x - 4, z - 4), (x + 4, z + 4));
        assert!(scene.execute(Plan::floor(near)) > 0);
        let text = to_text(1, &scene, &Camera::new()).unwrap();
        let older = text.replace(",\"is_roof\":false", "");
        let older = older.replace(",\"is_mounted\":false", "");
        assert!(older != text, "нечего убирать");
        assert!(read(&older).is_ok(), "{:#}", read(&older).err().unwrap());
    }

    /// Сохранение из времён, когда все карты были 128×128, а точка (0, 0) лежала
    /// в середине: размер прежний, и каждый остаётся в своей клетке.
    #[test]
    fn old_saves_keep_their_map_and_places() {
        let scene = Scene::generate(1, MapSize::Small, Default::default());
        let text = to_text(1, &scene, &Camera::new()).unwrap();
        let mut older = text.replacen("\"from_corner\":true,", "", 1);
        assert!(older != text, "нечего убирать");
        let place = |tile: (i32, i32)| (tile.0 as f32 + 0.5, tile.1 as f32 + 0.5);
        let (x, z) = place(scene.settlers[0].tile());
        let (old, new) = (
            format!("[{:?},{:?}]", x - 64.0, z - 64.0),
            format!("[{x:?},{z:?}]"),
        );
        assert!(older.contains(&new), "{new}");
        older = older.replace(&new, &old);
        let world = from_text(&older, Default::default()).unwrap();
        assert_eq!(world.scene.map.side(), 128);
        assert_eq!(world.scene.settlers[0].tile(), scene.settlers[0].tile());
        assert_eq!(world.camera.target(), Vec3::new(64.0, 0.0, 64.0));
        // Второй раз мир уже не сдвинется.
        let again = to_text(1, &world.scene, &world.camera).unwrap();
        let again = from_text(&again, Default::default()).unwrap();
        assert_eq!(again.scene.settlers[0].tile(), scene.settlers[0].tile());
    }

    /// Сохранение из времён, когда поселенцы были одинаковыми.
    #[test]
    fn settlers_from_old_saves_get_a_character() {
        let scene = Scene::generate(1, Default::default(), Default::default());
        let text = to_text(1, &scene, &Camera::new()).unwrap();
        let (header, body) = text.split_once('\n').unwrap();
        let mut body: serde_json::Value = serde_json::from_str(body).unwrap();
        for settler in body["scene"]["settlers"].as_array_mut().unwrap() {
            assert!(
                settler
                    .as_object_mut()
                    .unwrap()
                    .remove("character")
                    .is_some()
            );
        }
        let world = from_text(&format!("{header}\n{body}"), Default::default()).unwrap();
        let settlers = &world.scene.settlers;
        assert!(
            settlers
                .iter()
                .all(|settler| settler.character().traits.len() == 2)
        );
    }

    #[test]
    fn files_are_written_found_and_set_aside() {
        let folder = env::temp_dir().join(format!("simrust-saves-{}", std::process::id()));
        let mut saves = Saves {
            folder: Some(folder.clone()),
            writing: None,
        };
        let scene = Scene::generate(1, Default::default(), Default::default());
        assert!(
            saves
                .read(Slot::Auto, Default::default())
                .unwrap()
                .is_none()
        );
        assert_eq!(saves.moment(Slot::Auto), None);

        saves.write(Slot::Auto, 3, &scene, &Camera::new()).unwrap();
        let world = saves.read(Slot::Auto, Default::default()).unwrap().unwrap();
        assert_eq!(world.seed, 3);
        assert_eq!(saves.moment(Slot::Auto), Some(Moment::of(&scene)));
        assert_eq!(saves.moment(Slot::Manual), None);

        let aside = saves.set_aside(Slot::Auto).unwrap();
        assert!(aside.exists() && saves.moment(Slot::Auto).is_none());
        fs::remove_dir_all(&folder).unwrap();
    }
}
