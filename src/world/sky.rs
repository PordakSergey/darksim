//! Небо и дневной свет в зависимости от времени суток.
//!
//! Главный источник света всегда один: днём солнце, ночью луна. Они сменяют
//! друг друга у горизонта, когда светят слабее всего, поэтому подмены не видно.

use std::f32::consts::PI;

use glam::Vec3;

use super::time::{DayTime, HOURS_IN_DAY};

const SUNRISE: f32 = 5.5;
const SUNSET: f32 = 19.5;

/// Ниже этого угла источник не опускается: тени стали бы бесконечными.
const MIN_ELEVATION: f32 = 12.0_f32.to_radians();
/// До какой высоты (синус угла) источник набирает полную яркость.
const FULL_LIGHT_HEIGHT: f32 = 0.2;

#[derive(Clone, Copy, Debug)]
pub struct Sky {
    /// Направление НА солнце или луну.
    pub to_light: Vec3,
    /// Цвет и яркость солнца или луны.
    pub light: Vec3,
    /// Рассеянный свет неба: он освещает и то, что в тени.
    pub ambient: Vec3,
    /// Цвет неба, он же цвет тумана вдали.
    pub color: Vec3,
    /// Горят ли окна: 0 днём, 1 ночью.
    pub lamps: f32,
}

/// Цвета в определённый час. Между соседними строками они плавно смешиваются.
struct Key {
    hour: f32,
    light: Vec3,
    ambient: Vec3,
    color: Vec3,
}

const fn key(hour: f32, light: Vec3, ambient: Vec3, color: Vec3) -> Key {
    Key {
        hour,
        light,
        ambient,
        color,
    }
}

// Ночь тёмная и синяя, но играть в ней можно. День пасмурный и холодный.
const NIGHT: [Vec3; 3] = [
    Vec3::new(0.22, 0.30, 0.52),
    Vec3::new(0.090, 0.115, 0.20),
    Vec3::new(0.012, 0.017, 0.032),
];
const DAY: [Vec3; 3] = [
    Vec3::new(1.05, 1.03, 1.08),
    Vec3::new(0.24, 0.28, 0.38),
    Vec3::new(0.085, 0.10, 0.13),
];
const DAWN: [Vec3; 3] = [
    Vec3::new(1.00, 0.58, 0.42),
    Vec3::new(0.17, 0.17, 0.25),
    Vec3::new(0.100, 0.075, 0.085),
];
const DUSK: [Vec3; 3] = [
    Vec3::new(1.10, 0.46, 0.26),
    Vec3::new(0.18, 0.15, 0.22),
    Vec3::new(0.120, 0.062, 0.056),
];

/// Расписание суток. Часы идут по порядку, первая и последняя строки одинаковы.
const KEYS: [Key; 8] = [
    key(0.0, NIGHT[0], NIGHT[1], NIGHT[2]),
    key(4.5, NIGHT[0], NIGHT[1], NIGHT[2]),
    key(6.5, DAWN[0], DAWN[1], DAWN[2]),
    key(9.0, DAY[0], DAY[1], DAY[2]),
    key(16.0, DAY[0], DAY[1], DAY[2]),
    key(18.5, DUSK[0], DUSK[1], DUSK[2]),
    key(20.5, NIGHT[0], NIGHT[1], NIGHT[2]),
    key(HOURS_IN_DAY, NIGHT[0], NIGHT[1], NIGHT[2]),
];

impl Sky {
    pub fn at(time: DayTime) -> Self {
        let hours = time.hours();
        let next = KEYS
            .iter()
            .position(|key| hours < key.hour)
            .unwrap_or(KEYS.len() - 1);
        let (from, to) = (&KEYS[next - 1], &KEYS[next]);
        let t = smooth((hours - from.hour) / (to.hour - from.hour));

        let (to_light, strength) = light_direction(hours);
        Self {
            to_light,
            light: from.light.lerp(to.light, t) * strength,
            ambient: from.ambient.lerp(to.ambient, t),
            color: from.color.lerp(to.color, t),
            lamps: lamps(hours),
        }
    }

    /// То же небо в такую погоду. Тучи закрывают солнце, и тени бледнеют, а в
    /// жару свет желтее.
    pub fn in_weather(self, clouds: f32, heat: f32) -> Self {
        let grey = |color: Vec3| Vec3::splat(color.element_sum() / 3.0);
        let hot = Vec3::new(1.16, 1.02, 0.80);
        Self {
            light: self.light.lerp(grey(self.light) * 0.42, clouds) * Vec3::ONE.lerp(hot, heat),
            ambient: self.ambient.lerp(grey(self.ambient) * 1.45, clouds * 0.8),
            color: self.color.lerp(grey(self.color) * 1.1, clouds * 0.8)
                * Vec3::ONE.lerp(hot, heat),
            ..self
        }
    }
}

/// Огни гаснут на рассвете и зажигаются перед закатом.
fn lamps(hours: f32) -> f32 {
    let after_dawn = smooth((hours - 6.5) / 1.5);
    let before_dusk = smooth((18.5 - hours) / 1.5);
    1.0 - after_dawn * before_dusk
}

/// Направление на солнце или луну и сила света: 0 у горизонта, 1 высоко в небе.
fn light_direction(hours: f32) -> (Vec3, f32) {
    // Какую часть пути по небу прошёл источник: 0 восход, 1 закат.
    let day_length = SUNSET - SUNRISE;
    let progress = if (SUNRISE..SUNSET).contains(&hours) {
        (hours - SUNRISE) / day_length
    } else {
        (hours - SUNSET).rem_euclid(HOURS_IN_DAY) / (HOURS_IN_DAY - day_length)
    };

    // Дуга с востока (+X) на запад (-X). Она наклонена к югу (+Z), поэтому
    // даже в полдень тени есть, и источник не бывает строго над головой.
    let (height, east) = (progress * PI).sin_cos();
    let direction = Vec3::new(east, height * 1.1, 0.5).normalize();
    let strength = smooth(direction.y / FULL_LIGHT_HEIGHT);

    let flat = direction.with_y(0.0).normalize();
    let elevation = direction.y.asin().max(MIN_ELEVATION);
    let direction = flat * elevation.cos() + Vec3::Y * elevation.sin();
    (direction, strength)
}

/// Плавный переход от 0 к 1 без рывка в начале и в конце.
fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(hours: f32) -> Sky {
        Sky::at(DayTime::new(hours))
    }

    #[test]
    fn sun_moves_from_east_to_west() {
        assert!(at(7.0).to_light.x > 0.5);
        assert!(at(12.5).to_light.x.abs() < 0.01);
        assert!(at(18.0).to_light.x < -0.5);
        assert!(at(12.5).to_light.y > at(8.0).to_light.y);
    }

    #[test]
    fn night_is_darker_than_day() {
        let (night, day) = (at(0.5), at(12.5));
        assert!(night.light.length() < day.light.length() * 0.6);
        assert!(night.ambient.length() < day.ambient.length() * 0.6);
        assert!(night.light.length() > 0.1, "ночью светит луна");
    }

    #[test]
    fn clouds_hide_the_sun_but_not_the_sky() {
        let day = at(12.5);
        let cloudy = day.in_weather(1.0, 0.0);
        assert!(cloudy.light.length() < 0.5 * day.light.length());
        assert!(cloudy.ambient.length() > 0.9 * day.ambient.length());
        assert_eq!(day.in_weather(0.0, 0.0).light, day.light);
    }

    #[test]
    fn lamps_burn_at_night() {
        for hours in [0.0, 5.0, 19.0, 23.9] {
            assert_eq!(at(hours).lamps, 1.0, "{hours}");
        }
        for hours in [8.5, 12.0, 16.5] {
            assert_eq!(at(hours).lamps, 0.0, "{hours}");
        }
    }

    /// За всю ночь и день ничего не мигает: каждую игровую минуту свет
    /// меняется лишь чуть-чуть. Направление скачет, только когда света нет.
    #[test]
    fn light_changes_smoothly() {
        const MINUTES: i32 = 24 * 60;
        for minute in 0..MINUTES {
            let now = at(minute as f32 / 60.0);
            let next = at((minute + 1) as f32 / 60.0);
            assert!(now.to_light.is_normalized());
            assert!(now.to_light.y >= MIN_ELEVATION.sin() - 1e-4);
            assert!((next.light - now.light).length() < 0.05, "{minute}");
            assert!((next.ambient - now.ambient).length() < 0.01, "{minute}");
            assert!((next.color - now.color).length() < 0.01, "{minute}");
            let turned = now.to_light.angle_between(next.to_light) > 0.05;
            assert!(!turned || now.light.length() < 0.01, "{minute}");
        }
    }
}
