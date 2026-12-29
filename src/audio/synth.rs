//! Из чего собираются звуки: шум, затухающие колебания и огибающие.
//!
//! Почти любой удар это короткий треск (шум) и призвук предмета (несколько
//! колебаний, которые быстро гаснут). У дерева призвук низкий и короткий,
//! у железа высокий и долгий.

use std::f32::consts::TAU;

/// Отсчётов в секунду.
pub const RATE: u32 = 44_100;

/// Повторяемая «случайность»: одинаковое зерно даёт одинаковый звук.
pub struct Rng(u32);

impl Rng {
    pub fn new(seed: u32) -> Self {
        Self(seed.wrapping_mul(0x9E37_79B1) | 1)
    }

    /// От -1 до 1.
    pub fn noise(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as f32 / u32::MAX as f32 * 2.0 - 1.0
    }

    pub fn range(&mut self, from: f32, to: f32) -> f32 {
        from + (to - from) * (self.noise() * 0.5 + 0.5)
    }
}

/// Одно затухающее колебание: частота в герцах, сила, за сколько секунд
/// слабеет втрое.
pub type Mode = (f32, f32, f32);

/// Полоса частот шума, герцы: ниже и выше неё он приглушён.
#[derive(Clone, Copy)]
pub struct Band {
    pub low: f32,
    pub high: f32,
}

/// Пропускает только полосу частот. По два звена на край: иначе срез слишком
/// пологий, и всё звучит одинаково «шшш».
struct BandFilter {
    low: [f32; 2],
    high: [f32; 2],
}

impl BandFilter {
    fn new() -> Self {
        Self {
            low: [0.0; 2],
            high: [0.0; 2],
        }
    }

    fn next(&mut self, input: f32, band: Band) -> f32 {
        let share = |frequency: f32| 1.0 - (-TAU * frequency / RATE as f32).exp();
        let mut value = input;
        for state in &mut self.high {
            *state += (value - *state) * share(band.high);
            value = *state;
        }
        for state in &mut self.low {
            *state += (value - *state) * share(band.low);
            value -= *state;
        }
        value
    }
}

/// Звук в работе: на пустую дорожку накладываются части.
pub struct Track {
    samples: Vec<f32>,
}

impl Track {
    pub fn new(seconds: f32) -> Self {
        Self {
            samples: vec![0.0; (seconds * RATE as f32) as usize],
        }
    }

    /// Накладывает `voice(t)`, где `t` секунды от `start`.
    pub fn add(&mut self, start: f32, mut voice: impl FnMut(f32) -> f32) {
        let first = (start.max(0.0) * RATE as f32) as usize;
        for (index, sample) in self.samples.iter_mut().skip(first).enumerate() {
            *sample += voice(index as f32 / RATE as f32);
        }
    }

    /// Призвук предмета от удара в момент `start`.
    pub fn ring(&mut self, start: f32, modes: &[Mode]) {
        for &(frequency, strength, fade) in modes {
            self.add(start, |t| {
                // Первые полмиллисекунды нарастает: резкое начало щёлкало бы.
                let attack = (t / 0.0005).min(1.0);
                strength * attack * (-t / fade).exp() * (TAU * frequency * t).sin()
            });
        }
    }

    /// Всплеск шума: нарастает за `attack` секунд, потом слабеет втрое за `fade`.
    pub fn burst(
        &mut self,
        rng: &mut Rng,
        start: f32,
        band: Band,
        strength: f32,
        attack: f32,
        fade: f32,
    ) {
        let mut filter = BandFilter::new();
        // Чем уже полоса, тем тише вышел бы шум. Выравниваем.
        let gain = strength * (RATE as f32 / 2.0 / (band.high - band.low)).sqrt();
        self.add(start, |t| {
            if t > attack + fade * 7.0 {
                return 0.0;
            }
            let shape = (t / attack).min(1.0) * (-(t - attack).max(0.0) / fade).exp();
            filter.next(rng.noise(), band) * shape * gain
        });
    }

    /// Шум во всю длину. `shape(t)`: громкость и полоса в этот момент.
    pub fn hiss(&mut self, rng: &mut Rng, shape: impl Fn(f32) -> (f32, Band)) {
        let mut filter = BandFilter::new();
        self.add(0.0, |t| {
            let (strength, band) = shape(t);
            filter.next(rng.noise(), band) * strength
        });
    }

    /// Хруст: россыпь крошечных щелчков за `length` секунд.
    pub fn crunch(
        &mut self,
        rng: &mut Rng,
        start: f32,
        length: f32,
        grains: u32,
        band: Band,
        strength: f32,
    ) {
        for _ in 0..grains {
            let at = start + rng.range(0.0, length);
            let loud = strength * rng.range(0.25, 1.0);
            let fade = rng.range(0.002, 0.007);
            self.burst(rng, at, band, loud, 0.0006, fade);
        }
    }

    /// Готовый звук: самое громкое место приведено к `peak`, конец сведён к нулю.
    pub fn finish(mut self, peak: f32) -> Vec<f32> {
        let tail = (RATE as usize / 100).min(self.samples.len());
        for (index, sample) in self.samples.iter_mut().rev().take(tail).enumerate() {
            *sample *= index as f32 / tail as f32;
        }
        normalize(&mut self.samples, peak);
        self.samples
    }

    /// То же для звука по кругу. Последние `overlap` секунд плавно переходят
    /// в начало, поэтому стык не слышно.
    pub fn finish_loop(mut self, overlap: f32, peak: f32) -> Vec<f32> {
        let overlap = (overlap * RATE as f32) as usize;
        let length = self.samples.len() - overlap;
        for index in 0..overlap {
            // Корни, а не прямые: сумма двух разных шумов не проседает.
            let share = index as f32 / overlap as f32;
            let tail = self.samples[length + index];
            let head = &mut self.samples[index];
            *head = *head * share.sqrt() + tail * (1.0 - share).sqrt();
        }
        self.samples.truncate(length);
        normalize(&mut self.samples, peak);
        self.samples
    }
}

fn normalize(samples: &mut [f32], peak: f32) {
    let loudest = samples.iter().fold(0.0_f32, |max, v| max.max(v.abs()));
    if loudest > 0.0 {
        for sample in samples {
            *sample *= peak / loudest;
        }
    }
}
