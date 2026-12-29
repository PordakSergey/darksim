//! Ветер: сила и направление медленно меняются сами.
//! Сами деревья качает видеокарта, формула в `shaders/wind.glsl`.

use glam::Vec2;

/// Самый слабый ветер. Не ноль: лес никогда не замирает полностью.
use serde::{Deserialize, Serialize};

const CALM: f32 = 0.08;

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Wind {
    /// Сколько секунд дует. f64: за часы игры f32 потерял бы точность.
    time: f64,
    /// Растёт быстрее, когда ветер сильнее. Копится отдельно: если умножать
    /// время на скорость, при её изменении деревья дёргались бы.
    phase: f64,
}

impl Wind {
    pub fn new() -> Self {
        Self {
            time: 0.0,
            phase: 0.0,
        }
    }

    /// `seconds`: реальные секунды. Ускорение времени суток ветер не ускоряет,
    /// иначе лес трясло бы.
    pub fn advance(&mut self, seconds: f32) {
        self.time += f64::from(seconds);
        self.phase += f64::from(seconds * (0.8 + 0.9 * self.strength()));
    }

    /// Сила от `CALM` до 1.
    pub fn strength(self) -> f32 {
        // Волны разной длины: затишья и порывы не повторяются по часам.
        let wave =
            |period: f64, shift: f64| ((self.time / period + shift).sin() * 0.5 + 0.5) as f32;
        let sum = 0.5 * wave(9.0, 0.0) + 0.3 * wave(3.7, 2.0) + 0.2 * wave(23.0, 1.0);
        CALM + (1.0 - CALM) * sum
    }

    /// Куда дует: единичный вектор (x, z).
    pub fn direction(self) -> Vec2 {
        // Чаще всего на северо-восток, но направление понемногу гуляет.
        let turn = 0.6 * (self.time / 31.0).sin() + 0.3 * (self.time / 13.0).sin();
        Vec2::from_angle(-0.6 + turn as f32)
    }

    /// Сколько секунд дует. По этому времени бегут волны.
    pub fn seconds(self) -> f32 {
        self.time as f32
    }

    pub fn phase(self) -> f32 {
        self.phase as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Час ветра: без рывков, с затишьями и порывами.
    #[test]
    fn wind_varies_smoothly() {
        const STEP: f32 = 0.05;
        let mut wind = Wind::new();
        let (mut weakest, mut strongest) = (1.0f32, 0.0f32);
        for _ in 0..(3600.0 / STEP) as u32 {
            let before = wind;
            wind.advance(STEP);
            let strength = wind.strength();
            assert!((CALM..=1.0).contains(&strength));
            assert!((strength - before.strength()).abs() < 0.02);
            assert!(wind.direction().is_normalized());
            assert!(wind.direction().angle_to(before.direction()).abs() < 0.01);
            assert!(wind.phase() > before.phase());
            weakest = weakest.min(strength);
            strongest = strongest.max(strength);
        }
        assert!(weakest < 0.25 && strongest > 0.85, "{weakest} {strongest}");
    }
}
