//! Короткие звуки: удары, шаги, кнопки. Рецепт каждого собран из `synth`.

use super::synth::{Band, Rng, Track};
use crate::world::{Item, Material, Sound, Surface};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Effect {
    StepGrass,
    StepWood,
    StepStone,
    StepSnow,
    StepWater,
    Axe,
    Pickaxe,
    HammerWood,
    HammerStone,
    Hoe,
    Rustle,
    Bite,
    Splash,
    TreeFall,
    TreeThud,
    Crumble,
    BuiltWood,
    BuiltStone,
    Door,
    PutWood,
    PutStone,
    PutFood,
    Click,
    Accept,
    Refuse,
}

const fn band(low: f32, high: f32) -> Band {
    Band { low, high }
}

impl Effect {
    pub const ALL: [Self; 25] = [
        Self::StepGrass,
        Self::StepWood,
        Self::StepStone,
        Self::StepSnow,
        Self::StepWater,
        Self::Axe,
        Self::Pickaxe,
        Self::HammerWood,
        Self::HammerStone,
        Self::Hoe,
        Self::Rustle,
        Self::Bite,
        Self::Splash,
        Self::TreeFall,
        Self::TreeThud,
        Self::Crumble,
        Self::BuiltWood,
        Self::BuiltStone,
        Self::Door,
        Self::PutWood,
        Self::PutStone,
        Self::PutFood,
        Self::Click,
        Self::Accept,
        Self::Refuse,
    ];

    /// Каким звуком передать то, что случилось в мире.
    pub fn of(sound: Sound) -> Self {
        match sound {
            Sound::Step(Surface::Grass) => Self::StepGrass,
            Sound::Step(Surface::Wood) => Self::StepWood,
            Sound::Step(Surface::Stone) => Self::StepStone,
            Sound::Step(Surface::Snow) => Self::StepSnow,
            Sound::Step(Surface::Water) => Self::StepWater,
            Sound::Axe => Self::Axe,
            Sound::Pickaxe => Self::Pickaxe,
            Sound::Hammer(Material::Wood) => Self::HammerWood,
            Sound::Hammer(Material::Stone) => Self::HammerStone,
            Sound::Hoe => Self::Hoe,
            Sound::Rustle => Self::Rustle,
            Sound::Bite => Self::Bite,
            Sound::Splash => Self::Splash,
            Sound::TreeFall => Self::TreeFall,
            Sound::TreeThud => Self::TreeThud,
            Sound::Crumble => Self::Crumble,
            Sound::Built(Material::Wood) => Self::BuiltWood,
            Sound::Built(Material::Stone) => Self::BuiltStone,
            Sound::Door => Self::Door,
            Sound::PutDown(Item::Logs) => Self::PutWood,
            Sound::PutDown(Item::Stone | Item::Ore(_)) => Self::PutStone,
            Sound::PutDown(Item::Berries | Item::Turnips | Item::Fish) => Self::PutFood,
        }
    }

    /// Сколько есть вариантов. Одинаковые удары подряд звучали бы как пулемёт,
    /// а шаги слышны чаще всего.
    pub fn variants(self) -> u32 {
        match self {
            Self::StepGrass
            | Self::StepWood
            | Self::StepStone
            | Self::StepSnow
            | Self::StepWater => 8,
            _ => 3,
        }
    }

    /// Насколько громко рядом с другими, от 0 до 1.
    pub fn loudness(self) -> f32 {
        match self {
            // Шагов много, они не должны заглушать остальное.
            Self::StepGrass | Self::StepSnow => 0.08,
            Self::StepWood | Self::StepStone | Self::StepWater => 0.11,
            Self::Rustle | Self::Bite => 0.30,
            Self::Splash => 0.22,
            Self::Hoe | Self::PutFood => 0.42,
            Self::PutWood | Self::PutStone | Self::Door => 0.45,
            Self::HammerWood | Self::HammerStone => 0.55,
            Self::Axe | Self::Pickaxe => 0.65,
            Self::BuiltWood | Self::BuiltStone | Self::TreeFall => 0.60,
            Self::TreeThud | Self::Crumble => 0.95,
            Self::Click => 0.25,
            Self::Accept | Self::Refuse => 0.35,
        }
    }

    /// Синтезирует один из вариантов.
    pub fn render(self, variant: u32) -> Vec<f32> {
        let mut rng = Rng::new(self as u32 * 16 + variant + 1);
        let rng = &mut rng;
        // Каждый вариант чуть выше или ниже.
        let k = rng.range(0.93, 1.07);
        let mut track = Track::new(self.seconds());
        match self {
            Self::StepGrass => {
                // Трава приминается: шорох нарастает плавно, без удара. Стоит сделать
                // начало резким или добавить низов, и выходит шаг по доскам.
                let toe = rng.range(0.085, 0.115);
                for (at, loud) in [(0.0, 1.0), (toe, 0.65)] {
                    track.burst(rng, at, band(320.0, 950.0 * k), 0.50 * loud, 0.028, 0.030);
                    track.crunch(rng, at, 0.095, 48, band(550.0, 1500.0 * k), 0.17 * loud);
                }
                // Земля под травой: едва слышно.
                track.burst(rng, 0.004, band(110.0, 320.0), 0.10, 0.022, 0.024);
            }
            Self::StepWood => {
                track.ring(0.0, &[(118.0 * k, 1.0, 0.045), (236.0 * k, 0.45, 0.025)]);
                track.burst(rng, 0.0, band(200.0, 1400.0), 0.25, 0.002, 0.012);
            }
            Self::StepStone => {
                track.burst(rng, 0.0, band(700.0, 3200.0 * k), 0.9, 0.001, 0.010);
                track.burst(rng, 0.045, band(1200.0, 5000.0), 0.35, 0.004, 0.018);
                track.ring(0.0, &[(170.0 * k, 0.5, 0.018)]);
            }
            Self::StepSnow => {
                track.crunch(rng, 0.0, 0.15, 60, band(1500.0, 6000.0 * k), 0.8);
                track.burst(rng, 0.0, band(250.0, 1100.0), 0.5, 0.030, 0.045);
            }
            Self::StepWater => {
                // Плеск и несколько пузырьков вслед.
                track.burst(rng, 0.0, band(350.0, 2600.0 * k), 0.8, 0.018, 0.050);
                track.burst(rng, 0.07, band(900.0, 4500.0), 0.3, 0.020, 0.040);
                for at in [0.05, 0.11, 0.16] {
                    let pitch = rng.range(420.0, 900.0);
                    track.ring(at, &[(pitch, 0.35, 0.016)]);
                }
            }
            Self::Axe => {
                track.burst(rng, 0.0, band(500.0, 6500.0), 0.8, 0.0008, 0.007);
                track.burst(rng, 0.004, band(200.0, 1300.0), 0.7, 0.002, 0.028);
                track.ring(
                    0.0,
                    &[
                        (152.0 * k, 1.0, 0.050),
                        (405.0 * k, 0.60, 0.030),
                        (890.0 * k, 0.28, 0.016),
                    ],
                );
                // Щепки.
                track.crunch(rng, 0.02, 0.10, 9, band(1500.0, 5500.0), 0.22);
            }
            Self::Pickaxe => {
                track.ring(
                    0.0,
                    &[
                        (1870.0 * k, 0.34, 0.075),
                        (3140.0 * k, 0.26, 0.055),
                        (4720.0 * k, 0.15, 0.035),
                        (240.0 * k, 0.70, 0.020),
                    ],
                );
                track.burst(rng, 0.0, band(900.0, 7000.0), 0.8, 0.0006, 0.009);
                // Осыпаются крошки.
                track.crunch(rng, 0.05, 0.22, 12, band(1400.0, 6000.0), 0.24);
            }
            Self::HammerWood => {
                track.ring(
                    0.0,
                    &[
                        (285.0 * k, 1.0, 0.032),
                        (690.0 * k, 0.55, 0.022),
                        (1480.0 * k, 0.25, 0.012),
                    ],
                );
                track.burst(rng, 0.0, band(600.0, 5000.0), 0.45, 0.0006, 0.005);
            }
            Self::HammerStone => {
                track.ring(
                    0.0,
                    &[
                        (1320.0 * k, 0.40, 0.040),
                        (2480.0 * k, 0.30, 0.032),
                        (320.0 * k, 0.60, 0.016),
                    ],
                );
                track.burst(rng, 0.0, band(1200.0, 6500.0), 0.75, 0.0006, 0.007);
            }
            Self::Hoe => {
                track.ring(0.0, &[(84.0 * k, 0.9, 0.040)]);
                track.burst(rng, 0.0, band(120.0, 900.0), 0.8, 0.004, 0.035);
                // Лезвие тянет землю.
                track.crunch(rng, 0.05, 0.20, 40, band(500.0, 2600.0 * k), 0.40);
            }
            Self::Rustle => {
                for _ in 0..5 {
                    let at = rng.range(0.0, 0.26);
                    let strength = rng.range(0.3, 0.9);
                    track.burst(rng, at, band(1800.0, 7000.0 * k), strength, 0.018, 0.030);
                }
            }
            Self::Bite => {
                track.crunch(rng, 0.0, 0.05, 26, band(900.0, 4200.0 * k), 0.9);
                track.crunch(rng, 0.17, 0.08, 18, band(600.0, 2600.0), 0.5);
            }
            Self::Splash => {
                // Негромкий бульк: грузило уходит под воду, вслед пузырьки.
                track.burst(rng, 0.0, band(400.0, 3000.0 * k), 0.7, 0.006, 0.035);
                track.burst(rng, 0.05, band(900.0, 4200.0), 0.25, 0.030, 0.060);
                for at in [0.03, 0.09, 0.17] {
                    let pitch = rng.range(380.0, 760.0);
                    track.ring(at, &[(pitch, 0.40, 0.020)]);
                }
            }
            Self::TreeFall => {
                // Рвутся волокна: сухой треск вразнобой. Только шум, без призвука:
                // от щелчков одной высоты дерево скрипело бы, как трещотка.
                for _ in 0..7 {
                    let at = rng.range(0.0, 0.34);
                    let loud = rng.range(0.15, 0.45);
                    let low = rng.range(250.0, 700.0);
                    track.burst(rng, at, band(low, low * 7.0), loud, 0.0008, 0.011);
                    track.crunch(rng, at, 0.05, 5, band(900.0, 5000.0), loud * 0.5);
                }
                // Ствол надломился.
                let snap = 0.36 * k;
                track.burst(rng, snap, band(110.0, 900.0), 0.85, 0.001, 0.045);
                track.burst(rng, snap, band(700.0, 5500.0), 0.70, 0.0006, 0.014);
                track.crunch(rng, snap, 0.22, 22, band(500.0, 4200.0), 0.40);
                // Крона рассекает воздух всё быстрее, пока не ляжет на землю.
                track.hiss(rng, |t| {
                    let fall = ((t - snap) / (1.30 - snap)).clamp(0.0, 1.0);
                    let fade = 1.0 - ((t - 1.28) / 0.20).clamp(0.0, 1.0);
                    let air = band(180.0 + 240.0 * fall, 900.0 + 2300.0 * fall);
                    (0.75 * fall * fall * fade, air)
                });
                // Ветки задевают соседей.
                track.crunch(rng, 0.85, 0.45, 20, band(900.0, 5000.0), 0.16);
            }
            Self::TreeThud => {
                // Глухой удар, который проседает по высоте.
                track.add(0.0, |t| {
                    let phase = 62.0 * k * t + 3.2 * (1.0 - (-t * 14.0).exp());
                    (t / 0.002).min(1.0) * (-t / 0.16).exp() * (std::f32::consts::TAU * phase).sin()
                });
                track.burst(rng, 0.0, band(60.0, 480.0), 0.6, 0.003, 0.085);
                // Ветви ложатся на землю.
                track.burst(rng, 0.02, band(900.0, 5200.0), 0.32, 0.030, 0.19);
                track.crunch(rng, 0.03, 0.45, 26, band(900.0, 4800.0), 0.38);
            }
            Self::Crumble => {
                track.burst(rng, 0.0, band(50.0, 420.0), 0.8, 0.012, 0.20);
                // Камни стучат друг о друга, сначала густо, потом редко.
                for _ in 0..26 {
                    let late = rng.range(0.0, 1.0);
                    let at = 0.85 * late * late;
                    let pitch = rng.range(0.7, 1.7);
                    let loud = 0.75 * (1.0 - at).max(0.1) * rng.range(0.3, 1.0);
                    track.ring(
                        at,
                        &[
                            (520.0 * pitch, loud, 0.011),
                            (1310.0 * pitch, loud * 0.5, 0.007),
                        ],
                    );
                    track.burst(rng, at, band(900.0, 5000.0), loud * 0.5, 0.0006, 0.006);
                }
            }
            Self::BuiltWood | Self::BuiltStone => {
                // Два последних удара, второй увереннее.
                let (low, high) = if self == Self::BuiltWood {
                    (300.0, 720.0)
                } else {
                    (640.0, 1650.0)
                };
                for (at, loud) in [(0.0, 0.6), (0.15, 1.0)] {
                    track.ring(at, &[(low * k, loud, 0.055), (high * k, loud * 0.5, 0.034)]);
                    track.burst(rng, at, band(700.0, 5000.0), loud * 0.4, 0.0006, 0.006);
                }
            }
            Self::Door => {
                // Скрип петель, потом стук.
                let mut at = 0.0;
                while at < 0.24 {
                    let pitch = k * (1.0 + 0.9 * at);
                    track.ring(
                        at,
                        &[(560.0 * pitch, 0.22, 0.010), (1120.0 * pitch, 0.12, 0.007)],
                    );
                    at += 0.011 * rng.range(0.8, 1.2);
                }
                track.ring(0.27, &[(132.0 * k, 1.0, 0.045), (355.0 * k, 0.4, 0.022)]);
                track.burst(rng, 0.27, band(200.0, 1600.0), 0.35, 0.001, 0.014);
            }
            Self::PutWood => {
                for at in [0.0, 0.075, 0.13] {
                    let pitch = k * rng.range(0.85, 1.2);
                    let loud = rng.range(0.6, 1.0);
                    track.ring(
                        at,
                        &[
                            (192.0 * pitch, loud, 0.038),
                            (470.0 * pitch, loud * 0.5, 0.020),
                        ],
                    );
                }
            }
            Self::PutStone => {
                for at in [0.0, 0.06, 0.14] {
                    let pitch = k * rng.range(0.8, 1.3);
                    let loud = rng.range(0.5, 1.0);
                    track.ring(
                        at,
                        &[
                            (620.0 * pitch, loud, 0.014),
                            (1540.0 * pitch, loud * 0.5, 0.009),
                        ],
                    );
                    track.burst(rng, at, band(500.0, 3600.0), loud * 0.5, 0.0008, 0.008);
                }
            }
            Self::PutFood => {
                track.burst(rng, 0.0, band(150.0, 900.0), 0.8, 0.006, 0.030);
                track.crunch(rng, 0.02, 0.12, 14, band(400.0, 1800.0), 0.5);
            }
            Self::Click => {
                track.ring(0.0, &[(860.0, 1.0, 0.010), (1720.0, 0.3, 0.005)]);
            }
            Self::Accept => {
                track.ring(0.0, &[(392.0, 0.8, 0.055), (784.0, 0.25, 0.030)]);
                track.ring(0.085, &[(523.0, 1.0, 0.075), (1046.0, 0.25, 0.040)]);
            }
            Self::Refuse => {
                track.ring(0.0, &[(196.0, 1.0, 0.060), (392.0, 0.3, 0.030)]);
                track.ring(0.10, &[(156.0, 1.0, 0.085), (312.0, 0.3, 0.040)]);
            }
        }
        track.finish(0.9)
    }

    fn seconds(self) -> f32 {
        match self {
            Self::StepWood | Self::StepStone | Self::Click => 0.25,
            Self::StepGrass | Self::StepSnow | Self::HammerWood | Self::HammerStone => 0.35,
            Self::StepWater | Self::Splash => 0.40,
            Self::Axe | Self::Pickaxe | Self::Hoe | Self::Bite => 0.45,
            Self::Rustle | Self::PutWood | Self::PutStone | Self::PutFood => 0.45,
            Self::BuiltWood | Self::BuiltStone | Self::Accept | Self::Refuse => 0.55,
            Self::Door => 0.60,
            Self::TreeFall => 1.55,
            Self::TreeThud | Self::Crumble => 1.40,
        }
    }
}
