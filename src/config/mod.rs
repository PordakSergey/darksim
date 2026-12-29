//! Настройки игрового баланса из папки `config/`.
//!
//! На каждую сторону игры свой файл: строительство, работа, поселенцы, сон, голод, время.
//! Значения по умолчанию вшиты в программу, поэтому игра запустится и без
//! папки, а в файле можно оставить только то, что хочется поменять.
//!
//! Это не настройки игрока (звук, полный экран): те лежат в `app/settings.rs`.

mod construction;
mod farming;
mod fishing;
mod hunger;
mod seasons;
mod settlers;
mod skills;
mod sleep;
mod time;
mod warmth;
mod weather;
mod work;

use std::{
    env, fs,
    path::{Path, PathBuf},
};

use anyhow::{Context as _, Result, anyhow};
use serde::de::DeserializeOwned;
use toml::{Table, Value};

pub use construction::ConstructionConfig;
pub use farming::FarmingConfig;
pub use fishing::FishingConfig;
pub use hunger::HungerConfig;
pub use seasons::SeasonsConfig;
pub use settlers::{SettlersConfig, Wander};
pub use skills::SkillsConfig;
pub use sleep::SleepConfig;
pub use time::TimeConfig;
pub use warmth::WarmthConfig;
pub use weather::{ChancesConfig, WeatherConfig};
pub use work::WorkConfig;

const FOLDER: &str = "config";

/// Один файл настроек. Чтобы завести новый, нужна
/// структура с этим типажом, поле в `Config` и строка в `Config::read`.
trait Section: DeserializeOwned {
    /// Имя файла в папке `config/`.
    const FILE: &'static str;
    /// Содержимое этого файла на момент сборки: значения по умолчанию.
    const DEFAULTS: &'static str;

    /// Проверяет числа, с которыми игра сломалась бы.
    fn check(&self) -> Result<()>;
}

#[derive(Clone, Debug)]
pub struct Config {
    pub construction: ConstructionConfig,
    pub work: WorkConfig,
    pub settlers: SettlersConfig,
    pub time: TimeConfig,
    pub skills: SkillsConfig,
    pub sleep: SleepConfig,
    pub hunger: HungerConfig,
    pub farming: FarmingConfig,
    pub fishing: FishingConfig,
    pub seasons: SeasonsConfig,
    pub warmth: WarmthConfig,
    pub weather: WeatherConfig,
}

impl Default for Config {
    /// То, что вшито в программу. Файлы на диске не читаются: так тесты
    /// не зависят от того, что игрок поменял у себя.
    fn default() -> Self {
        Self::read(None).0
    }
}

impl Config {
    /// Читает папку `config/`. Файл с ошибкой целиком заменяется значениями
    /// по умолчанию. Вторым возвращает, что пошло не так, словами для игрока.
    pub fn load() -> (Self, Vec<String>) {
        let folder = find_folder();
        match &folder {
            Some(folder) => log::info!("Настройки баланса: {}", folder.display()),
            None => log::info!("Папки {FOLDER} нет, баланс по умолчанию"),
        }
        let (config, problems) = Self::read(folder.as_deref());
        for problem in &problems {
            log::error!("{problem}");
        }
        (config, problems)
    }

    fn read(folder: Option<&Path>) -> (Self, Vec<String>) {
        let mut problems = Vec::new();
        let config = Self {
            construction: read_section(folder, &mut problems),
            work: read_section(folder, &mut problems),
            settlers: read_section(folder, &mut problems),
            time: read_section(folder, &mut problems),
            skills: read_section(folder, &mut problems),
            sleep: read_section(folder, &mut problems),
            hunger: read_section(folder, &mut problems),
            farming: read_section(folder, &mut problems),
            fishing: read_section(folder, &mut problems),
            seasons: read_section(folder, &mut problems),
            warmth: read_section(folder, &mut problems),
            weather: read_section(folder, &mut problems),
        };
        (config, problems)
    }
}

/// Ищет папку там, откуда запустили игру, а потом рядом с самой программой.
fn find_folder() -> Option<PathBuf> {
    let beside_exe = env::current_exe().ok();
    let beside_exe = beside_exe.as_deref().and_then(Path::parent);
    [env::current_dir().ok().as_deref(), beside_exe]
        .into_iter()
        .flatten()
        .map(|place| place.join(FOLDER))
        .find(|folder| folder.is_dir())
}

fn read_section<T: Section>(folder: Option<&Path>, problems: &mut Vec<String>) -> T {
    if let Some(path) = folder
        .map(|folder| folder.join(T::FILE))
        .filter(|p| p.exists())
    {
        let text = fs::read_to_string(&path).context("файл не читается");
        match text.and_then(|text| parse(&text)) {
            Ok(section) => return section,
            Err(error) => problems.push(format!("{}: {error:#}", T::FILE)),
        }
    }
    // Ошибки здесь быть не может: это проверяет тест `defaults_are_valid`.
    parse("").expect("значения по умолчанию должны читаться")
}

/// Накладывает `text` на значения по умолчанию.
fn parse<T: Section>(text: &str) -> Result<T> {
    let mut values: Table = toml::from_str(T::DEFAULTS)?;
    let changes: Table = toml::from_str(text).map_err(|error| describe(text, &error))?;
    merge(&mut values, changes);
    let section: T = Value::Table(values)
        .try_into()
        .map_err(|error| anyhow!("{}", error.message()))?;
    section.check()?;
    Ok(section)
}

/// Номер строки помогает найти опечатку в файле.
fn describe(text: &str, error: &toml::de::Error) -> anyhow::Error {
    let line = error
        .span()
        .and_then(|span| text.get(..span.start))
        .map_or(1, |before| before.matches('\n').count() + 1);
    anyhow!("строка {line}: {}", error.message())
}

fn merge(values: &mut Table, changes: Table) {
    for (key, change) in changes {
        match (values.get_mut(&key), change) {
            (Some(Value::Table(old)), Value::Table(new)) => merge(old, new),
            (_, change) => {
                values.insert(key, change);
            }
        }
    }
}

/// Ошибка, если число не больше нуля. NaN и бесконечность тоже не годятся.
fn check_positive(name: &str, value: f32) -> Result<()> {
    if value.is_finite() && value > 0.0 {
        Ok(())
    } else {
        Err(anyhow!("{name} = {value}, а должно быть больше нуля"))
    }
}

fn check_percent(name: &str, value: u32) -> Result<()> {
    if value <= 100 {
        Ok(())
    } else {
        Err(anyhow!("{name} = {value}, а больше 100 нельзя"))
    }
}

fn check_hour(name: &str, value: f32) -> Result<()> {
    if (0.0..24.0).contains(&value) {
        Ok(())
    } else {
        Err(anyhow!("{name} = {value}, а нужно от 0 до 24"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_valid() {
        let (config, problems) = Config::read(None);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(config.construction.wall.wood.amount, 2);
        assert_eq!(config.work.spruce.logs, 4);
    }

    #[test]
    fn file_may_hold_only_the_changes() {
        let changed: ConstructionConfig = parse("[wall.wood]\namount = 7").unwrap();
        assert_eq!(changed.wall.wood.amount, 7);
        assert_eq!(
            changed.wall.wood.seconds, 3.0,
            "соседнее число не потерялось"
        );
        assert_eq!(changed.door.wood.amount, 3);
        // Целое число вместо дробного тоже подходит.
        let changed: SettlersConfig = parse("speed = 3").unwrap();
        assert_eq!(changed.speed, 3.0);
    }

    #[test]
    fn mistakes_are_explained() {
        let error = |text| parse::<ConstructionConfig>(text).unwrap_err().to_string();
        assert!(error("[wall]\nwood = = 2").starts_with("строка 2"));
        assert!(error("[wall]\nwod = 2").contains("wod"), "опечатка в имени");
        assert!(error("[wall.wood]\nseconds = 0").contains("wall.wood.seconds"));
        assert!(error("refund_percent = 150").contains("refund_percent"));
        assert!(error("[bed.stone]\namount = 5000").contains("bed.stone.amount"));

        let error = |text| parse::<SettlersConfig>(text).unwrap_err().to_string();
        assert!(error("[slowness]\ntree = 0.5").contains("slowness.tree"));
        assert!(error("speed = nan").contains("speed"));
        assert!(error("count = 0").contains("count"));
        assert!(error("count = 9").contains("count"));
        assert!(parse::<TimeConfig>("start_hour = 30").is_err());
        assert!(parse::<WorkConfig>("carry_limit = 0").is_err());
        assert!(parse::<SeasonsConfig>("start_season = \"winter\"").is_ok());
        assert!(parse::<SeasonsConfig>("start_season = \"monsoon\"").is_err());
        assert!(parse::<SeasonsConfig>("start_day = 9").is_err());
        assert!(parse::<WarmthConfig>("[hearth]\nrefill_below = 50").is_err());
        assert!(parse::<FarmingConfig>("yield = 0").is_err());
        assert!(parse::<FarmingConfig>("frost_below = 20").is_err());
        assert!(parse::<SkillsConfig>("[traits]\nlazy = 0").is_err());
        assert!(parse::<SkillsConfig>("master_speed = 20").is_err());
        assert!(parse::<SleepConfig>("night_end = 24").is_err());
        assert!(parse::<SleepConfig>("sleepy_below = 101").is_err());
        assert!(parse::<HungerConfig>("[berries]\nregrow_hours = 0").is_err());
    }

    #[test]
    fn broken_file_does_not_spoil_the_others() {
        let folder = env::temp_dir().join(format!("simrust-config-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join(ConstructionConfig::FILE), "чепуха").unwrap();
        fs::write(folder.join(TimeConfig::FILE), "day_seconds = 60").unwrap();
        let (config, problems) = Config::read(Some(&folder));
        fs::remove_dir_all(&folder).unwrap();
        assert_eq!(problems.len(), 1);
        assert!(problems[0].starts_with("construction.toml"), "{problems:?}");
        assert_eq!(config.construction.wall.wood.amount, 2);
        assert_eq!(config.time.day_seconds, 60.0);
    }
}
