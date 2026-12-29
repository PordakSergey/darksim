//! Потребности поселенцев: сытость, бодрость и тепло.
//!
//! Здесь решается, когда поселенцу пора поесть, согреться или поспать. Всё это
//! важнее работы. Приказ игрока важнее всего.

mod food;
mod sleep;
mod warmth;

pub use food::PICK_REACH;

use serde::{Deserialize, Serialize};

use super::{
    area::TilePos,
    scene::Scene,
    settlers::{Settler, Trait},
    time::HOURS_IN_DAY,
    work::{Job, Others},
};
use crate::config::Config;

/// Насколько поселенец сыт, бодр и согрет: от 0 (хуже некуда) до 1.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Needs {
    pub food: f32,
    pub rest: f32,
    pub warmth: f32,
}

impl Default for Needs {
    fn default() -> Self {
        Self {
            food: 0.8,
            rest: 1.0,
            warmth: 1.0,
        }
    }
}

impl Needs {
    pub fn is_starving(&self) -> bool {
        self.food <= 0.0
    }

    pub fn is_hungry(&self, config: &Config) -> bool {
        self.food < share(config.hunger.hungry_below)
    }

    pub fn is_exhausted(&self, config: &Config) -> bool {
        self.rest < share(config.sleep.exhausted_below)
    }

    pub fn is_cold(&self, config: &Config) -> bool {
        self.warmth < share(config.warmth.cold_below)
    }

    /// Замёрз совсем.
    pub fn is_freezing(&self) -> bool {
        self.warmth <= 0.0
    }

    /// С какой скоростью ходит и работает: 1 обычная.
    pub fn vigor(&self, config: &Config) -> f32 {
        let mut vigor = 1.0;
        if self.is_starving() {
            vigor *= share(config.hunger.starving_speed);
        }
        if self.is_exhausted(config) {
            vigor *= share(config.sleep.exhausted_speed);
        }
        if self.is_freezing() {
            vigor *= share(config.warmth.freezing_speed);
        }
        vigor
    }
}

/// Проценты из файла настроек в долю от 0 до 1.
fn share(percent: u32) -> f32 {
    percent as f32 / 100.0
}

impl Scene {
    /// Настоящие секунды в игровые часы.
    pub(super) fn game_hours(&self, seconds: f32) -> f32 {
        seconds * HOURS_IN_DAY / self.config.time.day_seconds
    }

    /// Поселенец понемногу голодает и устаёт, во сне отдыхает, на холоде мёрзнет.
    pub(super) fn update_needs(&self, settler: &mut Settler, dt: f32) {
        let hours = self.game_hours(dt);
        let config = &self.config;
        let rest = match settler.sleeping_place() {
            Some(place) if place.is_bed => 1.0 / config.sleep.bed_hours,
            Some(_) => 1.0 / config.sleep.ground_hours,
            None => -1.0 / config.sleep.hours_awake,
        };
        let warmth = self.warmth_change(settler.tile());
        let character = settler.character();
        let factor = |traits: &[Trait]| character.factor(traits, &config.skills);
        let hunger = factor(&[Trait::Glutton, Trait::LightEater]);
        // Во сне отдыхают все одинаково, на жаре и у огня греются тоже.
        let is_sweltering = self.is_sweltering(settler.tile());
        let heat = &config.weather.heat;
        let tiring = if is_sweltering {
            share(heat.tiring)
        } else {
            1.0
        };
        let rest = if rest < 0.0 {
            rest * factor(&[Trait::Sleepyhead, Trait::Tireless]) * tiring
        } else {
            rest
        };
        let warmth = if warmth < 0.0 {
            warmth * factor(&[Trait::Chilly, Trait::Hardy])
        } else {
            warmth
        };
        settler.legs = factor(&[Trait::Swift, Trait::Slow]);
        let needs = &mut settler.needs;
        needs.food = (needs.food - hours * hunger / config.hunger.hours_full).max(0.0);
        needs.rest = (needs.rest + rest * hours).clamp(0.0, 1.0);
        needs.warmth = (needs.warmth + warmth * hours).clamp(0.0, 1.0);
        settler.vigor = settler.needs.vigor(config);
        if is_sweltering {
            settler.vigor *= share(heat.speed);
        }
    }

    /// Чего поселенцу сейчас хочется больше, чем работать.
    pub(super) fn find_need_job(
        &self,
        settler: &Settler,
        others: &Others,
    ) -> Option<(Job, Vec<TilePos>)> {
        // Если ягод нигде нет, голодный всё равно ложится спать или работает.
        self.find_meal(settler, others)
            .or_else(|| self.find_warmth(settler, others))
            .or_else(|| self.find_sleep(settler, others))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hunger_and_fatigue_slow_down() {
        let config = Config::default();
        let warmth = 1.0;
        let vigor = |food, rest| Needs { food, rest, warmth }.vigor(&config);
        assert_eq!(vigor(0.5, 0.5), 1.0);
        assert!(vigor(0.0, 0.5) < 1.0);
        assert!(vigor(0.5, 0.0) < 1.0);
        assert!(vigor(0.0, 0.0) < vigor(0.0, 0.5));
        assert!(vigor(0.0, 0.0) > 0.0, "совсем останавливаться нельзя");
    }
}
