//! Звук. Файлов нет: всё синтезируется при запуске, в отдельном потоке.
//!
//! Мир о звуке не знает, он лишь сообщает, что и где случилось
//! (`Scene::take_sounds`). Нет колонок: игра работает молча.

mod ambience;
mod effects;
mod loops;
mod synth;

use std::{
    collections::BTreeMap,
    sync::Arc,
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use glam::Vec3;
use kira::{
    AudioManager, AudioManagerSettings, Decibels, DefaultBackend, Frame, Panning, Tween,
    sound::static_sound::{StaticSoundData, StaticSoundHandle, StaticSoundSettings},
};

use crate::world::{Camera, Scene, SoundEvent};
pub use effects::Effect;
use loops::Loop;

/// С такого расстояния звук слышен в полную силу, метры.
const NEAR: f32 = 9.0;
/// Дальше этого не слышно совсем.
const FAR: f32 = 75.0;
/// Одинаковые звуки не чаще этого: при ускоренном времени их сотни в секунду.
const REPEAT: Duration = Duration::from_millis(55);
/// Как часто пересчитывать фон.
const AMBIENCE_PERIOD: f32 = 0.2;
/// На паузе фон становится тише во столько раз.
const PAUSED: f32 = 0.25;

/// Насколько громко слышно из `ears` то, что в `place`: от 0 до 1.
fn heard_at(ears: Vec3, place: Vec3) -> f32 {
    let distance = ears.distance(place);
    let edge = ((FAR - distance) / (FAR - NEAR)).clamp(0.0, 1.0);
    (NEAR / distance.max(NEAR)) * edge
}

/// Готовые звуки.
struct Bank {
    effects: BTreeMap<Effect, Vec<StaticSoundData>>,
    loops: Vec<StaticSoundData>,
}

impl Bank {
    fn build() -> Self {
        let started = Instant::now();
        let effects = Effect::ALL.map(|effect| {
            let variants = (0..effect.variants()).map(|variant| to_sound(&effect.render(variant)));
            (effect, variants.collect())
        });
        let bank = Self {
            effects: effects.into(),
            loops: Loop::ALL.map(|sound| to_sound(&sound.render())).into(),
        };
        log::debug!("Звуки синтезированы за {:.0?}", started.elapsed());
        bank
    }
}

fn to_sound(samples: &[f32]) -> StaticSoundData {
    StaticSoundData {
        sample_rate: synth::RATE,
        frames: samples.iter().map(|&v| Frame::from_mono(v)).collect(),
        settings: StaticSoundSettings::new(),
        slice: None,
    }
}

/// Громкость от 0 до 1 в децибелы, которые ждёт `kira`.
fn decibels(volume: f32) -> Decibels {
    if volume < 0.001 {
        Decibels::SILENCE
    } else {
        Decibels(20.0 * volume.log10())
    }
}

fn tween(seconds: f32) -> Tween {
    Tween {
        duration: Duration::from_secs_f32(seconds),
        ..Tween::default()
    }
}

/// Громкости из настроек игрока, от 0 до 1.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Volume {
    pub master: f32,
    pub ambience: f32,
}

pub struct Audio {
    /// `None`, если звуковой карты нет.
    manager: Option<AudioManager<DefaultBackend>>,
    building: Option<JoinHandle<Bank>>,
    bank: Option<Arc<Bank>>,
    /// Играющий фон, в порядке `Loop::ALL`.
    ambience: Vec<StaticSoundHandle>,
    since_ambience: f32,
    volume: Volume,
    /// Когда каждый звук играл в последний раз.
    last_played: BTreeMap<Effect, Instant>,
    /// Сколько звуков уже сыграно: из этого числа выбирается вариант.
    played: u32,
}

impl Audio {
    pub fn new(volume: Volume) -> Self {
        let manager = AudioManager::new(AudioManagerSettings::default());
        let manager = manager
            .inspect_err(|error| log::warn!("Звука не будет: {error}"))
            .ok();
        let building = manager.is_some().then(|| thread::spawn(Bank::build));
        let mut audio = Self {
            manager,
            building,
            bank: None,
            ambience: Vec::new(),
            since_ambience: AMBIENCE_PERIOD,
            volume,
            last_played: BTreeMap::new(),
            played: 0,
        };
        audio.set_volume(volume);
        audio
    }

    pub fn set_volume(&mut self, volume: Volume) {
        self.volume = volume;
        self.since_ambience = AMBIENCE_PERIOD; // услышать сразу
        if let Some(manager) = &mut self.manager {
            let master = decibels(volume.master);
            manager.main_track().set_volume(master, tween(0.05));
        }
    }

    /// Раз в кадр: что случилось в мире и что слышно вокруг.
    pub fn update(
        &mut self,
        scene: &Scene,
        events: Vec<SoundEvent>,
        camera: &Camera,
        is_paused: bool,
        dt: f32,
    ) {
        self.take_bank();
        let ears = camera.position();
        for event in events {
            let volume = heard_at(ears, event.place);
            if volume > 0.01 {
                let aside = (event.place - ears).normalize_or_zero().dot(camera.right());
                self.play_at(Effect::of(event.sound), volume, aside * 0.8);
            }
        }
        self.since_ambience += dt;
        if self.since_ambience >= AMBIENCE_PERIOD && !self.ambience.is_empty() {
            self.since_ambience = 0.0;
            let pause = if is_paused { PAUSED } else { 1.0 };
            let volumes = ambience::volumes(scene, camera);
            for ((handle, sound), volume) in self.ambience.iter_mut().zip(Loop::ALL).zip(volumes) {
                let volume = volume * sound.loudness() * self.volume.ambience * pause;
                handle.set_volume(decibels(volume), tween(0.35));
            }
        }
    }

    /// Звук кнопки или приказа: не из мира, поэтому без расстояния.
    pub fn play(&mut self, effect: Effect) {
        self.play_at(effect, 1.0, 0.0);
    }

    fn play_at(&mut self, effect: Effect, volume: f32, panning: f32) {
        let (Some(manager), Some(bank)) = (&mut self.manager, &self.bank) else {
            return;
        };
        let now = Instant::now();
        let last = self.last_played.get(&effect);
        if last.is_some_and(|last| now - *last < REPEAT) {
            return;
        }
        self.last_played.insert(effect, now);
        self.played = self.played.wrapping_add(1);
        // Чуть разная высота: так варианты не узнаются.
        let speed = 0.95 + 0.1 * f64::from(self.played.wrapping_mul(37) % 11) / 10.0;
        let sound = &bank.effects[&effect][(self.played % effect.variants()) as usize];
        let sound = sound
            .volume(decibels(volume * effect.loudness()))
            .panning(Panning(panning.clamp(-1.0, 1.0)))
            .playback_rate(speed);
        if let Err(error) = manager.play(sound) {
            // Бывает, когда одновременно звучит слишком много.
            log::debug!("Звук пропущен: {error}");
        }
    }

    /// Забирает готовые звуки у потока и включает фон.
    fn take_bank(&mut self) {
        if !self.building.as_ref().is_some_and(JoinHandle::is_finished) {
            return;
        }
        let bank = self.building.take().and_then(|thread| thread.join().ok());
        let (Some(bank), Some(manager)) = (bank, &mut self.manager) else {
            log::error!("Звуки не синтезировались");
            return;
        };
        for sound in &bank.loops {
            // Начинает с тишины, громкость задаст `update`.
            match manager.play(sound.volume(Decibels::SILENCE).loop_region(..)) {
                Ok(handle) => self.ambience.push(handle),
                Err(error) => log::warn!("Фоновый звук не включился: {error}"),
            }
        }
        self.bank = Some(Arc::new(bank));
    }
}

impl Drop for Audio {
    fn drop(&mut self) {
        log::debug!("Сыграно звуков: {}", self.played);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn peak(samples: &[f32]) -> f32 {
        samples.iter().fold(0.0, |max, v| max.max(v.abs()))
    }

    /// Средняя высота звука: сколько раз в секунду сигнал меняет знак.
    fn brightness(samples: &[f32]) -> f32 {
        let turns = samples.windows(2).filter(|w| w[0] * w[1] < 0.0).count();
        turns as f32 / samples.len() as f32
    }

    #[test]
    fn effects_are_clean() {
        for effect in Effect::ALL {
            let variants: Vec<Vec<f32>> =
                (0..effect.variants()).map(|v| effect.render(v)).collect();
            for samples in &variants {
                assert!(samples.iter().all(|v| v.is_finite()), "{effect:?}");
                assert!((peak(samples) - 0.9).abs() < 0.01, "{effect:?}");
                // Начало и конец без щелчка.
                assert!(samples[0].abs() < 0.05, "{effect:?} {}", samples[0]);
                assert!(samples.last().unwrap().abs() < 0.001, "{effect:?}");
                // Звук успевает затихнуть, а не обрывается.
                let tail = &samples[samples.len() * 9 / 10..];
                assert!(peak(tail) < 0.12, "{effect:?} {}", peak(tail));
            }
            assert!(
                effect == Effect::Click
                    || effect == Effect::Accept
                    || effect == Effect::Refuse
                    || variants[0] != variants[1],
                "{effect:?}"
            );
        }
    }

    #[test]
    fn wood_is_duller_than_iron_and_stone() {
        let sound = |effect: Effect| brightness(&effect.render(0)[..4000]);
        assert!(sound(Effect::Axe) < sound(Effect::Pickaxe));
        assert!(sound(Effect::HammerWood) < sound(Effect::HammerStone));
        assert!(sound(Effect::StepWood) < sound(Effect::StepSnow));
        // Трава между ними: не стучит, как доски, и не скрипит, как снег.
        assert!(sound(Effect::StepWood) * 3.0 < sound(Effect::StepGrass));
        assert!(sound(Effect::StepGrass) < sound(Effect::StepSnow));
        // И без удара: громче всего не в самом начале.
        let loudest = |effect: Effect| {
            let samples = effect.render(0);
            let energy = |part: &[f32]| part.iter().map(|v| v * v).sum::<f32>();
            let parts = samples.chunks(441).map(energy).collect::<Vec<_>>();
            (0..parts.len())
                .max_by(|&a, &b| parts[a].total_cmp(&parts[b]))
                .unwrap()
        };
        assert!(loudest(Effect::StepWood) == 0 && loudest(Effect::StepGrass) >= 1);
    }

    #[test]
    fn loops_have_no_seam() {
        for sound in Loop::ALL {
            let samples = sound.render();
            assert!(samples.iter().all(|v| v.is_finite()), "{sound:?}");
            assert!(peak(&samples) <= 0.901, "{sound:?}");
            // На стыке скачок не больше, чем бывает внутри.
            let jump = (samples[0] - samples[samples.len() - 1]).abs();
            let steps = samples.windows(2).map(|w| (w[1] - w[0]).abs());
            let usual = steps.fold(0.0, f32::max);
            assert!(jump <= usual * 1.05, "{sound:?}: {jump} и {usual}");
        }
    }

    #[test]
    fn distance_makes_quieter() {
        let ears = Vec3::Y * 10.0;
        let at = |x: f32| heard_at(ears, Vec3::X * x);
        assert!(heard_at(ears, ears) == 1.0);
        assert!(at(5.0) > at(20.0) && at(20.0) > at(50.0) && at(50.0) > 0.0);
        assert_eq!(at(90.0), 0.0);
        assert_eq!(decibels(0.0), Decibels::SILENCE);
        assert_eq!(decibels(1.0), Decibels(0.0));
    }
}
