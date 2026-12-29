//! Звуки по кругу: ветер, море, река, огонь, магия, сверчки, птицы и дождь.

use std::f32::consts::TAU;

use super::synth::{Band, Rng, Track};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Loop {
    Wind,
    Sea,
    River,
    Fire,
    Magic,
    Crickets,
    Birds,
    Rain,
}

/// Сколько секунд уходит на незаметный переход конца в начало.
const OVERLAP: f32 = 1.5;

impl Loop {
    pub const ALL: [Self; 8] = [
        Self::Wind,
        Self::Sea,
        Self::River,
        Self::Fire,
        Self::Magic,
        Self::Crickets,
        Self::Birds,
        Self::Rain,
    ];

    /// Насколько громко рядом с другими, от 0 до 1.
    pub fn loudness(self) -> f32 {
        match self {
            Self::Wind => 0.30,
            Self::Sea => 0.34,
            Self::River => 0.22,
            Self::Fire => 0.42,
            Self::Magic => 0.20,
            Self::Crickets => 0.07,
            Self::Birds => 0.13,
            Self::Rain => 0.26,
        }
    }

    /// Длины разные, поэтому вместе они не повторяются по часам.
    fn seconds(self) -> f32 {
        match self {
            Self::Wind => 17.0,
            Self::Sea => 19.0,
            Self::River => 13.0,
            Self::Fire => 11.0,
            Self::Magic => 12.0,
            Self::Crickets => 9.0,
            Self::Birds => 23.0,
            Self::Rain => 14.0,
        }
    }

    pub fn render(self) -> Vec<f32> {
        let length = self.seconds();
        let mut rng = Rng::new(500 + self as u32);
        let rng = &mut rng;
        let mut track = Track::new(length + OVERLAP);
        // Волна, которая укладывается в круг целое число раз.
        let wave =
            |t: f32, times: f32, shift: f32| (TAU * (t / length * times + shift)).sin() * 0.5 + 0.5;
        match self {
            Self::Wind => {
                // Порывы: шум становится громче и выше.
                track.hiss(rng, |t| {
                    let gust =
                        0.5 * wave(t, 2.0, 0.0) + 0.3 * wave(t, 5.0, 0.3) + 0.2 * wave(t, 9.0, 0.7);
                    let high = 260.0 + 620.0 * gust;
                    (0.35 + 0.65 * gust, Band { low: 90.0, high })
                });
                // Тихий свист в ветвях.
                track.hiss(rng, |t| {
                    let gust = wave(t, 3.0, 0.15) * wave(t, 7.0, 0.5);
                    let low = 900.0 + 500.0 * gust;
                    (
                        0.16 * gust,
                        Band {
                            low,
                            high: low + 500.0,
                        },
                    )
                });
            }
            Self::Sea => {
                // Волны накатывают вразнобой: гул воды и шипение пены.
                for (times, shift, loud) in [(3.0, 0.0, 1.0), (4.0, 0.35, 0.7), (7.0, 0.6, 0.4)] {
                    track.hiss(rng, |t| {
                        let swell = wave(t, times, shift).powi(3);
                        let high = 350.0 + 900.0 * swell;
                        (loud * (0.18 + 0.82 * swell), Band { low: 70.0, high })
                    });
                    track.hiss(rng, |t| {
                        // Пена отстаёт от самой волны.
                        let foam = wave(t, times, shift - 0.12).powi(5);
                        (
                            0.30 * loud * foam,
                            Band {
                                low: 1200.0,
                                high: 5000.0,
                            },
                        )
                    });
                }
            }
            Self::River => {
                // Ровный шум струи, а поверх него бульканье между камнями.
                track.hiss(rng, |t| {
                    let rush = 0.6 * wave(t, 5.0, 0.0) + 0.4 * wave(t, 11.0, 0.3);
                    let high = 1100.0 + 500.0 * rush;
                    (0.45 + 0.20 * rush, Band { low: 260.0, high })
                });
                for _ in 0..240 {
                    let at = rng.range(0.0, length + OVERLAP - 0.2);
                    let loud = rng.range(0.02, 0.10);
                    let pitch = rng.range(330.0, 1050.0);
                    let long = rng.range(0.03, 0.09);
                    track.add(at, |t| {
                        if t > long {
                            return 0.0;
                        }
                        // Пузырёк лопается: звук коротко взлетает вверх.
                        let shape = (t / long * std::f32::consts::PI).sin();
                        loud * shape * (TAU * pitch * (t + 3.0 * t * t)).sin()
                    });
                }
            }
            Self::Rain => {
                // Ровный шелест, а в нём отдельные капли: короткие шлепки без
                // высоты, иначе получилась бы капель в пещере.
                track.hiss(rng, |t| {
                    let gust = 0.6 * wave(t, 3.0, 0.1) + 0.4 * wave(t, 7.0, 0.6);
                    let high = 5200.0 + 1200.0 * gust;
                    (0.40 + 0.08 * gust, Band { low: 700.0, high })
                });
                for _ in 0..420 {
                    let at = rng.range(0.0, length + OVERLAP - 0.2);
                    let low = rng.range(500.0, 1800.0);
                    let loud = rng.range(0.05, 0.22);
                    let band = Band {
                        low,
                        high: low * 2.4,
                    };
                    track.burst(rng, at, band, loud, 0.002, 0.012);
                }
            }
            Self::Fire => {
                track.hiss(rng, |t| {
                    let breath = 0.6 * wave(t, 5.0, 0.0) + 0.4 * wave(t, 13.0, 0.4);
                    (
                        0.30 + 0.25 * breath,
                        Band {
                            low: 60.0,
                            high: 420.0,
                        },
                    )
                });
                // Треск поленьев: редкие громкие щелчки и частые тихие.
                for (count, strength) in [(14, 0.55), (120, 0.16)] {
                    for _ in 0..count {
                        let at = rng.range(0.0, length + OVERLAP - 0.1);
                        let loud = strength * rng.range(0.3, 1.0);
                        let low = rng.range(700.0, 1800.0);
                        let crack = Band {
                            low,
                            high: low * 3.5,
                        };
                        let fade = rng.range(0.003, 0.010);
                        track.burst(rng, at, crack, loud, 0.0005, fade);
                    }
                }
            }
            Self::Magic => {
                // Холодный гул: несколько почти созвучных голосов, каждый дышит
                // по-своему. Частоты кратны кругу, поэтому стыкуются сами.
                for (frequency, loud, times, shift) in [
                    (98.0, 1.0, 1.0, 0.0),
                    (146.5, 0.7, 2.0, 0.3),
                    (147.25, 0.7, 2.0, 0.8),
                    (233.0, 0.40, 3.0, 0.5),
                    (587.5, 0.10, 5.0, 0.1),
                    (932.0, 0.05, 7.0, 0.6),
                ] {
                    let cycles = (frequency * length).round() / length;
                    track.add(0.0, |t| {
                        loud * (0.35 + 0.65 * wave(t, times, shift)) * (TAU * cycles * t).sin()
                    });
                }
            }
            Self::Crickets => {
                for (pitch, rest, loud) in [
                    (4150.0, 0.62, 1.0),
                    (4480.0, 0.83, 0.55),
                    (3890.0, 1.07, 0.4),
                ] {
                    let mut at = rng.range(0.0, 0.5);
                    while at < length + OVERLAP - 0.3 {
                        // Трель из четырёх коротких «цр».
                        for pulse in 0..4 {
                            track.add(at + pulse as f32 * 0.034, |t| {
                                if t > 0.026 {
                                    return 0.0;
                                }
                                let shape = (t / 0.026 * std::f32::consts::PI).sin();
                                loud * shape * (TAU * pitch * t).sin()
                            });
                        }
                        at += rest * rng.range(0.9, 1.15);
                    }
                }
            }
            Self::Birds => {
                // Редкие посвисты: высота скользит вниз или вверх.
                let mut at = 0.6;
                while at < length + OVERLAP - 1.2 {
                    let base = rng.range(2100.0, 3600.0);
                    let slide = rng.range(-900.0, 700.0);
                    let loud = rng.range(0.35, 1.0);
                    let notes = rng.range(2.0, 5.9) as u32;
                    for note in 0..notes {
                        let long = rng.range(0.06, 0.13);
                        track.add(at, |t| {
                            if t > long {
                                return 0.0;
                            }
                            let shape = (t / long * std::f32::consts::PI).sin().powi(2);
                            let phase = base * t + slide * t * t / (2.0 * long);
                            loud * shape * (TAU * phase).sin()
                        });
                        at += long + rng.range(0.03, 0.09) + 0.01 * note as f32;
                    }
                    at += rng.range(1.0, 3.6);
                }
            }
        }
        track.finish_loop(OVERLAP, 0.9)
    }
}
