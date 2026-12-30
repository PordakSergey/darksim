//! Погода: ясно, пасмурно, туман, дождь или снег, жара. Сменяется сама, а как часто,
//! зависит от времени года.

mod snowfall;

use serde::{Deserialize, Serialize};

use super::{area::TilePos, random::random, scene::Scene, seasons::seasonal_temperature};
use crate::config::ChancesConfig;

/// Погода словами: её видит игрок.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Conditions {
    Clear,
    Overcast,
    Rain,
    Snow,
    Heat,
    Fog,
}

/// Что задумала погода. Дождь это будет или снег, решает мороз.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug, Serialize, Deserialize)]
enum Spell {
    #[default]
    Clear,
    Overcast,
    Wet,
    Heat,
    Fog,
}

/// Снег. Накапливается в мороз и тает в тепло, поэтому его нельзя просто
/// вычислить по часам, как положение солнца.
#[derive(Clone, Copy, Default, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Snow {
    /// Сколько лежит: 0 нисколько, 1 сплошь.
    pub cover: f32,
    /// Насколько сильно идёт, от 0 до 1.
    pub falling: f32,
}

/// Всё, что ниже, кроме расписания, от 0 до 1 и меняется плавно.
#[derive(Clone, Copy, Default, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Weather {
    /// `None`: погода не меняется, в мороз всегда идёт снег. Так живут миры в
    /// тестах, которые проверяют не её.
    seed: Option<i32>,
    /// Какая по счёту погода и сколько часов ей осталось.
    number: u32,
    hours_left: f32,
    spell: Spell,
    pub clouds: f32,
    pub rain: f32,
    pub heat: f32,
    pub fog: f32,
    /// Насколько земля мокрая и насколько выгорела трава.
    pub wet: f32,
    pub dry: f32,
}

/// Новая игра начинается с ясной погоды: осмотреться.
const CALM_START: f32 = 8.0;
/// Ливень, а не последние капли.
const REAL_RAIN: f32 = 0.3;

impl Weather {
    pub(super) fn begin(&mut self, seed: i32) {
        self.seed = Some(seed);
        self.hours_left = CALM_START;
    }

    pub(super) fn has_begun(&self) -> bool {
        self.seed.is_some()
    }

    /// Выбирает следующую погоду. Зависит только от карты и номера по счёту.
    fn change(&mut self, seed: i32, chances: &ChancesConfig, [from, to]: [f32; 2]) {
        self.number += 1;
        let chance = |salt| random(seed ^ 0x5EA7, self.number as usize, 3, salt).min(0.999);
        let all = [
            (Spell::Clear, chances.clear),
            (Spell::Overcast, chances.overcast),
            (Spell::Wet, chances.rain),
            (Spell::Heat, chances.heat),
            (Spell::Fog, chances.fog),
        ];
        let total: u32 = all.iter().map(|(_, weight)| weight).sum();
        let mut place = chance(0) * total as f32;
        for (spell, weight) in all {
            self.spell = spell;
            place -= weight as f32;
            if place < 0.0 {
                break;
            }
        }
        self.hours_left += from + (to - from) * chance(1);
    }
}

/// Приближает `value` к `goal` не быстрее чем на `step`.
fn approach(value: &mut f32, goal: f32, step: f32) {
    *value += (goal - *value).clamp(-step, step);
}

impl Scene {
    pub fn conditions(&self) -> Conditions {
        let is_frost = seasonal_temperature(self.time, &self.config.seasons) < 0.0;
        match self.weather.spell {
            Spell::Clear if self.weather.has_begun() || !is_frost => Conditions::Clear,
            Spell::Clear => Conditions::Snow,
            Spell::Overcast => Conditions::Overcast,
            Spell::Wet if is_frost => Conditions::Snow,
            Spell::Wet => Conditions::Rain,
            Spell::Heat => Conditions::Heat,
            Spell::Fog => Conditions::Fog,
        }
    }

    pub fn is_raining(&self) -> bool {
        self.weather.rain > REAL_RAIN
    }

    /// Мокнет ли тот, кто здесь стоит.
    pub fn is_soaked(&self, tile: TilePos) -> bool {
        self.is_raining() && self.structures().roof(tile).is_none()
    }

    /// Так жарко, что работать тяжело.
    pub fn is_sweltering(&self, tile: TilePos) -> bool {
        self.temperature_at(tile) > self.config.weather.heat.hard_above
    }

    /// Во сколько раз быстрее обычного здесь всё растёт: дождь поливает, а
    /// жара сушит.
    pub(super) fn growth(&self, temperature: f32, is_open: bool) -> f32 {
        let config = &self.config.weather;
        if temperature > config.heat.wither_above {
            0.0
        } else if is_open && self.is_raining() {
            config.rain.growth as f32 / 100.0
        } else {
            1.0
        }
    }

    /// Погода и всё, что от неё зависит: снег, ягоды, рыба, грядки и огонь в
    /// очагах. `hours`: сколько прошло игровых часов.
    pub(super) fn update_weather(&mut self, hours: f32) {
        let config = self.config.clone();
        self.change_weather(hours);
        let outdoors = self.outdoor_temperature();
        let is_frost = outdoors < 0.0;
        if self.conditions() == Conditions::Snow {
            self.snow.cover += hours / config.seasons.snow.cover_hours;
        } else if !is_frost {
            // Дождь смывает снег вдвое быстрее.
            let speed = 1.0 + self.weather.rain;
            self.snow.cover -= hours * speed / config.seasons.snow.melt_hours;
        }
        self.snow.cover = self.snow.cover.clamp(0.0, 1.0);

        let berries = &config.hunger.berries;
        if self.snow.cover > 0.5 {
            self.bushes.freeze(berries.regrow_hours);
        } else if outdoors > berries.grow_above {
            self.bushes.grow(hours * self.growth(outdoors, true));
        }
        let share = if is_frost {
            config.fishing.frost_percent as f32 / 100.0
        } else {
            1.0
        };
        self.fishery.wait(hours * share);
        self.burn_hearths(hours);
        self.grow_fields(hours);
    }

    fn change_weather(&mut self, hours: f32) {
        let config = self.config.clone();
        if let Some(seed) = self.weather.seed {
            self.weather.hours_left -= hours;
            if self.weather.hours_left <= 0.0 {
                let chances = config.weather.chances(self.date().season);
                self.weather.change(seed, chances, config.weather.hours);
            }
        }
        let now = self.conditions();
        let amount = |is_now: bool| if is_now { 1.0 } else { 0.0 };
        let step = hours * 2.0; // начинается и стихает за полчаса
        let weather = &mut self.weather;
        let clouds = match now {
            Conditions::Rain | Conditions::Snow => 1.0,
            Conditions::Overcast => 0.75,
            Conditions::Fog => 0.60,
            Conditions::Clear | Conditions::Heat => 0.0,
        };
        approach(&mut weather.clouds, clouds, step);
        approach(&mut weather.rain, amount(now == Conditions::Rain), step);
        approach(&mut weather.heat, amount(now == Conditions::Heat), step);
        // Туман собирается и тает медленнее, чем находят тучи: часа за два.
        approach(
            &mut weather.fog,
            amount(now == Conditions::Fog),
            hours * 0.5,
        );
        approach(
            &mut self.snow.falling,
            amount(now == Conditions::Snow),
            step,
        );
        // Мокнет земля сразу, а сохнет долго, в жару быстрее.
        let drying = hours * (1.0 + weather.heat) / config.weather.rain.dry_hours;
        weather.wet = (weather.wet + step * weather.rain - drying).clamp(0.0, 1.0);
        // Трава выгорает за полдня жары и потом понемногу зеленеет.
        let withering = weather.heat / 8.0 - weather.rain / 3.0 - 1.0 / 40.0;
        weather.dry = (weather.dry + hours * withering).clamp(0.0, 1.0);
    }
}

#[cfg(test)]
impl Scene {
    /// Включает погоду и больше её не меняет: для проверок.
    pub fn set_weather(&mut self, conditions: Conditions) {
        self.weather.begin(0);
        self.weather.hours_left = f32::MAX;
        self.weather.spell = match conditions {
            Conditions::Clear => Spell::Clear,
            Conditions::Overcast => Spell::Overcast,
            Conditions::Rain | Conditions::Snow => Spell::Wet,
            Conditions::Heat => Spell::Heat,
            Conditions::Fog => Spell::Fog,
        };
        self.change_weather(3.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{
        Plan, Season, Settler, Structure,
        construction::winter_meadow,
        items::Item,
        map::{Map, Tile, TileKind},
        time::DayTime,
    };

    fn meadow(season: Season) -> Scene {
        let mut scene = winter_meadow();
        let mut config = crate::config::Config::default();
        config.seasons.start_season = season;
        scene.config = config.into();
        scene
    }

    /// Проживает год и отдаёт погоду каждого часа.
    fn year(seed: i32) -> Vec<(Season, Conditions, f32)> {
        let tile = Tile {
            kind: TileKind::Grass,
            height: 0.3,
        };
        let mut scene = Scene::empty(Map::from_fn(|_, _| tile));
        scene.time = DayTime::new(9.0);
        scene.weather.begin(seed);
        let hours = 0..scene.config.seasons.season_days * 4 * 24;
        hours
            .map(|_| {
                scene.time.advance(1.0, 24.0);
                scene.update_weather(1.0);
                (scene.date().season, scene.conditions(), scene.snow.cover)
            })
            .collect()
    }

    #[test]
    fn every_year_has_rain_snow_and_heat_in_their_seasons() {
        let (mut hot_years, mut white_winters) = (0, 0);
        for seed in 0..20 {
            let year = year(seed);
            let has = |conditions| year.iter().any(|&(_, now, _)| now == conditions);
            assert!(has(Conditions::Rain) && has(Conditions::Clear), "{seed}");
            assert!(has(Conditions::Snow), "{seed}");
            hot_years += u32::from(has(Conditions::Heat));
            let is_white = |&(season, _, cover): &(Season, Conditions, f32)| {
                season == Season::Winter && cover > 0.9
            };
            white_winters += u32::from(year.iter().any(is_white));
            for &(season, now, _) in &year {
                let is_odd = match season {
                    Season::Winter => now == Conditions::Heat,
                    Season::Summer => now == Conditions::Snow,
                    Season::Spring | Season::Autumn => false,
                };
                assert!(!is_odd, "{seed}: {season:?} {now:?}");
            }
        }
        assert!(hot_years >= 14, "{hot_years} из 20");
        assert!(white_winters >= 17, "{white_winters} из 20");
    }

    #[test]
    fn rain_waters_the_fields_and_heat_dries_them() {
        let grown = |conditions| {
            let mut scene = meadow(Season::Summer);
            scene.set_weather(conditions);
            scene.growth(scene.outdoor_temperature(), true)
        };
        assert_eq!(grown(Conditions::Clear), 1.0);
        assert!(grown(Conditions::Rain) > 1.0);
        assert_eq!(grown(Conditions::Heat), 0.0);
    }

    /// Костёр без крыши дождь заливает, и дрова не тратятся зря.
    #[test]
    fn rain_puts_out_open_fires_only() {
        let mut scene = meadow(Season::Autumn);
        scene.build_now(Plan::single(Structure::Hearth, (60, 60)));
        scene.hearths.refuel((60, 60), 4);
        scene.time = DayTime::new(3.0);
        scene.set_weather(Conditions::Clear);
        assert!(scene.is_burning((60, 60)));
        scene.set_weather(Conditions::Rain);
        assert!(!scene.is_burning((60, 60)));
        scene.update_weather(5.0);
        assert_eq!(scene.hearths.fuel((60, 60)), 4.0);
        assert_eq!(scene.hearth_needs((60, 60)), 0);

        scene.build_now(Plan::walls(crate::world::Area::between((58, 58), (62, 62))));
        let roof = crate::world::Area::between((58, 58), (62, 62));
        scene.build_now(Plan::build(Structure::Roof, roof));
        assert!(scene.is_burning((60, 60)), "под крышей горит");
    }

    #[test]
    fn soaked_settlers_get_cold_and_hot_ones_get_tired() {
        let live = |season, conditions| {
            let mut scene = meadow(season);
            scene.settlers.push(Settler::new("Проба", (60, 60), 0.3));
            scene.set_weather(conditions);
            for _ in 0..600 {
                scene.settlers[0].needs.food = 1.0;
                scene.update_settlers(0.05);
            }
            let settler = &scene.settlers[0];
            (settler.needs.warmth, settler.needs.rest, settler.vigor)
        };
        let dry = live(Season::Spring, Conditions::Clear);
        let soaked = live(Season::Spring, Conditions::Rain);
        assert!(soaked.0 < dry.0, "{soaked:?} {dry:?}");
        let usual = live(Season::Summer, Conditions::Clear);
        let hot = live(Season::Summer, Conditions::Heat);
        assert!(hot.1 < usual.1 && hot.2 < usual.2, "{hot:?} {usual:?}");
    }

    /// От жары прячутся в доме, а каменный прохладнее деревянного.
    #[test]
    fn houses_stay_cool_in_the_heat() {
        let mut scene = meadow(Season::Summer);
        let area = crate::world::Area::between((58, 58), (63, 63));
        scene.build_now(Plan::walls(area));
        scene.build_now(Plan::build(Structure::Roof, area));
        scene.set_weather(Conditions::Heat);
        let outside = scene.temperature_at((50, 50));
        let inside = scene.temperature_at((60, 60));
        assert!(inside < outside - 4.0, "{inside} {outside}");
        assert!(scene.is_sweltering((50, 50)));
        assert_eq!(scene.piles().count(Item::Logs), 0);
    }
}
