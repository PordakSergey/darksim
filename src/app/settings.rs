//! Настройки игрока. Хранятся в файле и переживают перезапуск.

use std::{fs, path::PathBuf, time::Duration};

use anyhow::{Context as _, Result};
use serde::{Deserialize, Serialize};

use crate::save::user_folder;

/// Варианты предела FPS. `None`: без предела.
const FPS_LIMITS: [Option<u32>; 6] = [None, Some(30), Some(60), Some(120), Some(144), Some(240)];

const MIN_SENSITIVITY: f32 = 0.25;
const MAX_SENSITIVITY: f32 = 3.0;
const SENSITIVITY_STEP: f32 = 0.25;

/// `default`: если в файле чего-то нет (например, он от старой версии игры),
/// берётся значение по умолчанию.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Ждать обновления монитора: картинка не рвётся, но FPS не выше его частоты.
    pub vsync: bool,
    pub fps_limit: Option<u32>,
    pub fullscreen: bool,
    pub mouse_sensitivity: f32,
    pub grass: GrassAmount,
    /// Громкость в процентах: всего и отдельно ветра, моря, огня.
    pub volume: u32,
    pub ambience: u32,
    pub debug_panel: bool,
}

/// Сколько травы рисовать. Меньше: быстрее на слабых видеокартах.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum GrassAmount {
    None,
    Sparse,
    Thick,
}

impl GrassAmount {
    pub fn density(self) -> f32 {
        match self {
            Self::None => 0.0,
            Self::Sparse => 0.4,
            Self::Thick => 1.0,
        }
    }

    /// Следующий вариант (`step` = 1) или предыдущий (-1), по кругу.
    pub fn changed(self, step: i32) -> Self {
        const ALL: [GrassAmount; 3] = [GrassAmount::None, GrassAmount::Sparse, GrassAmount::Thick];
        ALL[(self as i32 + step).rem_euclid(3) as usize]
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            vsync: true,
            fps_limit: None,
            fullscreen: false,
            mouse_sensitivity: 1.0,
            grass: GrassAmount::Thick,
            volume: 70,
            ambience: 70,
            debug_panel: false,
        }
    }
}

impl Settings {
    /// Читает файл. Если его нет или он испорчен, игра всё равно запустится.
    pub fn load() -> Self {
        let Some(path) = path() else {
            return Self::default();
        };
        let Ok(text) = fs::read_to_string(&path) else {
            return Self::default(); // первый запуск
        };
        Self::parse(&text).unwrap_or_else(|error| {
            log::warn!("Настройки не прочитаны ({}): {error}", path.display());
            Self::default()
        })
    }

    pub fn save(&self) {
        if let Err(error) = self.try_save() {
            log::warn!("Настройки не сохранены: {error:#}");
        }
    }

    fn try_save(&self) -> Result<()> {
        let path = path().context("не найдена папка пользователя")?;
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        fs::write(&path, serde_json::to_string_pretty(self)?)?;
        Ok(())
    }

    /// Файл можно править руками, поэтому числа проверяем.
    fn parse(text: &str) -> serde_json::Result<Self> {
        let mut settings: Self = serde_json::from_str(text)?;
        settings.mouse_sensitivity = settings
            .mouse_sensitivity
            .clamp(MIN_SENSITIVITY, MAX_SENSITIVITY);
        settings.volume = settings.volume.min(100);
        settings.ambience = settings.ambience.min(100);
        settings.fps_limit = settings.fps_limit.map(|limit| limit.max(10));
        Ok(settings)
    }

    /// Следующий (`step` = 1) или предыдущий (-1) предел FPS, по кругу.
    pub fn change_fps_limit(&mut self, step: i32) {
        let count = FPS_LIMITS.len() as i32;
        let current = FPS_LIMITS.iter().position(|&limit| limit == self.fps_limit);
        let next = (current.unwrap_or(0) as i32 + step).rem_euclid(count);
        self.fps_limit = FPS_LIMITS[next as usize];
    }

    /// Громкость на шаг больше или меньше.
    pub fn changed_volume(volume: u32, step: i32) -> u32 {
        volume.saturating_add_signed(step * 10).min(100)
    }

    pub fn change_sensitivity(&mut self, step: i32) {
        self.mouse_sensitivity = (self.mouse_sensitivity + step as f32 * SENSITIVITY_STEP)
            .clamp(MIN_SENSITIVITY, MAX_SENSITIVITY);
    }

    /// Сколько должен длиться кадр, если задан предел.
    pub fn frame_duration(&self) -> Option<Duration> {
        self.fps_limit
            .map(|limit| Duration::from_secs_f64(1.0 / f64::from(limit)))
    }
}

fn path() -> Option<PathBuf> {
    Some(user_folder()?.join("settings.json"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn survives_saving_and_loading() {
        let settings = Settings {
            vsync: false,
            fps_limit: Some(144),
            fullscreen: true,
            mouse_sensitivity: 1.75,
            volume: 30,
            ambience: 0,
            grass: GrassAmount::Sparse,
            debug_panel: true,
        };
        let text = serde_json::to_string(&settings).unwrap();
        assert_eq!(Settings::parse(&text).unwrap(), settings);
    }

    #[test]
    fn tolerates_old_and_hand_edited_files() {
        let old = Settings::parse(r#"{"vsync": false, "unknown": 1}"#).unwrap();
        assert!(!old.vsync);
        assert_eq!(old.mouse_sensitivity, 1.0);
        assert_eq!(old.grass, GrassAmount::Thick);
        let odd = Settings::parse(r#"{"mouse_sensitivity": 900, "fps_limit": 0}"#).unwrap();
        assert_eq!(odd.mouse_sensitivity, MAX_SENSITIVITY);
        assert_eq!(odd.fps_limit, Some(10));
        assert!(Settings::parse("чепуха").is_err());
    }

    #[test]
    fn fps_limit_goes_in_a_circle() {
        let mut settings = Settings::default();
        settings.change_fps_limit(-1);
        assert_eq!(settings.fps_limit, Some(240));
        settings.change_fps_limit(1);
        assert_eq!(settings.fps_limit, None);
        assert_eq!(settings.frame_duration(), None);
        settings.fps_limit = Some(50);
        assert_eq!(settings.frame_duration(), Some(Duration::from_millis(20)));
    }
}
