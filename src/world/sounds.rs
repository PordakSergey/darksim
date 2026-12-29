//! Что в мире прозвучало. Как это звучит, решает `src/audio/`.

use glam::Vec3;

use super::{
    items::Item,
    scene::Scene,
    settlers::{Activity, Settler},
    structures::{Material, Structure},
};

/// По чему ступают.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Surface {
    Grass,
    Wood,
    Stone,
    Snow,
    /// Вброд.
    Water,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sound {
    Step(Surface),
    Axe,
    Pickaxe,
    Hammer(Material),
    Hoe,
    /// Рвут ягоды или репу.
    Rustle,
    Bite,
    /// Забросили удочку или вытащили рыбу.
    Splash,
    /// Дерево начало падать и упало.
    TreeFall,
    TreeThud,
    /// Скала осыпалась.
    Crumble,
    /// Постройка готова.
    Built(Material),
    Door,
    PutDown(Item),
}

#[derive(Clone, Copy, Debug)]
pub struct SoundEvent {
    pub sound: Sound,
    pub place: Vec3,
}

/// Один звук на столько шагов.
const STEPS_PER_SOUND: i32 = 2;
/// Больше за кадр не запоминаем: столько всё равно не расслышать.
const LIMIT: usize = 64;

/// Что поселенец делал в начале шага: по разнице с концом видно, когда
/// ступила нога и ударил топор.
pub struct Before {
    steps: i32,
    blows: i32,
    tile: super::TilePos,
}

impl Before {
    pub fn new(settler: &Settler) -> Self {
        Self {
            steps: settler.steps(),
            blows: settler.blows(),
            tile: settler.tile(),
        }
    }
}

impl Scene {
    pub(super) fn sound(&mut self, sound: Sound, place: Vec3) {
        if self.sounds.len() < LIMIT {
            self.sounds.push(SoundEvent { sound, place });
        }
    }

    /// Всё, что прозвучало с прошлого вызова.
    pub fn take_sounds(&mut self) -> Vec<SoundEvent> {
        std::mem::take(&mut self.sounds)
    }

    /// Звуки одного поселенца за шаг.
    pub(super) fn settler_sounds(&mut self, settler: &Settler, before: &Before) {
        let place = settler.place();
        let tile = settler.tile();
        // Слышно каждый второй шаг: все подряд утомляют.
        if settler.steps() / STEPS_PER_SOUND != before.steps / STEPS_PER_SOUND {
            self.sound(Sound::Step(self.surface_at(tile)), place);
        }
        let is_door = self.structures().standing(tile) == Some(Structure::Door);
        if tile != before.tile && is_door {
            self.sound(Sound::Door, place);
        }
        if settler.blows() > before.blows {
            let sound = match settler.activity() {
                Activity::Chopping => Sound::Axe,
                Activity::Mining => Sound::Pickaxe,
                Activity::Building => Sound::Hammer(self.material_built_by(settler)),
                Activity::Tilling | Activity::Sowing => Sound::Hoe,
                Activity::Gathering | Activity::Harvesting => Sound::Rustle,
                Activity::Eating => Sound::Bite,
                _ => return,
            };
            self.sound(sound, place);
        }
    }

    fn surface_at(&self, tile: super::TilePos) -> Surface {
        let is_indoors = self.structures().roof(tile).is_some();
        let ground = self.map.get(tile.0, tile.1).map(|tile| tile.kind);
        let bridge = self.structures().bridge(tile);
        let is_ford = ground == Some(super::map::TileKind::Ford);
        match self.structures().floor(tile).or(bridge) {
            None if is_ford => Surface::Water,
            _ if !is_indoors && self.snow.cover > 0.5 => Surface::Snow,
            Some(Material::Wood) => Surface::Wood,
            Some(Material::Stone) => Surface::Stone,
            None if ground == Some(super::map::TileKind::Stone) => Surface::Stone,
            None => Surface::Grass,
        }
    }

    fn material_built_by(&self, settler: &Settler) -> Material {
        let site = match settler.job() {
            Some(super::work::Job::Build(site)) => self.blueprints().get(site),
            _ => None,
        };
        site.map_or(Material::Wood, |blueprint| blueprint.design.material)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{Area, Plan};

    /// На карте 13 рядом с поселенцами есть и лес, и скалы, и луг.
    /// За две минуты работы слышно всё, чем занимались.
    #[test]
    fn work_can_be_heard() {
        let mut scene = Scene::generate(13, Default::default(), Default::default());
        let (x, z) = scene.settlers[0].tile();
        scene.execute(Plan::Chop(Area::between((x - 12, z - 12), (x - 2, z + 2))));
        scene.execute(Plan::Mine(Area::between((x - 4, z - 10), (x + 4, z - 4))));
        scene.execute(Plan::walls(Area::between((x + 4, z), (x + 6, z))));
        scene.execute(Plan::Farm(Area::between((x, z + 3), (x + 2, z + 4))));
        let mut heard = Vec::new();
        for _ in 0..1800 {
            scene.update_settlers(0.1);
            for event in scene.take_sounds() {
                if !heard.contains(&event.sound) {
                    heard.push(event.sound);
                }
            }
        }
        for sound in [
            Sound::Step(Surface::Grass),
            Sound::Axe,
            Sound::TreeFall,
            Sound::TreeThud,
            Sound::Pickaxe,
            Sound::Crumble,
            Sound::Hammer(Material::Wood),
            Sound::Built(Material::Wood),
            Sound::Hoe,
        ] {
            assert!(heard.contains(&sound), "не слышно {sound:?}: {heard:?}");
        }
    }

    #[test]
    fn blows_and_steps_sound_once_each() {
        let mut scene = Scene::generate(1, Default::default(), Default::default());
        let (x, z) = scene.settlers[0].tile();
        scene.settlers.truncate(1);
        scene.execute(Plan::Farm(Area::between((x + 1, z), (x + 1, z))));
        let mut hoes = 0;
        let mut steps = 0;
        let start = scene.settlers[0].steps();
        // 6 секунд копать и 3 сеять, удар раз в секунду.
        for _ in 0..140 {
            scene.update_settlers(0.1);
            for event in scene.take_sounds() {
                hoes += i32::from(event.sound == Sound::Hoe);
                steps += i32::from(event.sound == Sound::Step(Surface::Grass));
            }
        }
        assert!((6..=9).contains(&hoes), "{hoes}");
        let walked = scene.settlers[0].steps() / STEPS_PER_SOUND - start / STEPS_PER_SOUND;
        assert!(walked > 0);
        assert_eq!(steps, walked);
    }
}
