//! Умения и характер: чем поселенцы отличаются друг от друга.

use serde::{Deserialize, Serialize};

use crate::{
    config::SkillsConfig,
    world::{random::random, work::Job},
};

/// Выше этого уровня не бывает.
pub const MASTER: u32 = 10;
/// Уровень того, кто ничем не выделяется: работает с обычной скоростью.
const ORDINARY: u32 = 5;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Skill {
    Chopping,
    Mining,
    Building,
    /// Всё, что кормит: грядки, ягоды и рыба.
    Farming,
}

impl Skill {
    pub const ALL: [Self; 4] = [Self::Chopping, Self::Mining, Self::Building, Self::Farming];

    /// Какое умение нужно для дела. `None`: любой справится одинаково.
    pub fn of(job: Job) -> Option<Self> {
        match job {
            Job::Chop(_) => Some(Self::Chopping),
            Job::Mine(_) => Some(Self::Mining),
            Job::Build(_) => Some(Self::Building),
            Job::Gather(_) | Job::Fish(_) | Job::Till(_) | Job::Sow(_) | Job::Harvest(_) => {
                Some(Self::Farming)
            }
            Job::Fetch(_)
            | Job::Deliver(_)
            | Job::Haul(_)
            | Job::Store(_)
            | Job::Eat(_)
            | Job::Sleep(_)
            | Job::Warm(_)
            | Job::Refuel(_) => None,
        }
    }
}

/// Черта характера. Стоят парами, противоположные рядом: в одном человеке
/// они не уживаются.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Trait {
    HardWorker,
    Lazy,
    Swift,
    Slow,
    Glutton,
    LightEater,
    Sleepyhead,
    Tireless,
    Chilly,
    Hardy,
    Strong,
}

impl Trait {
    pub const ALL: [Self; 11] = [
        Self::HardWorker,
        Self::Lazy,
        Self::Swift,
        Self::Slow,
        Self::Glutton,
        Self::LightEater,
        Self::Sleepyhead,
        Self::Tireless,
        Self::Chilly,
        Self::Hardy,
        Self::Strong,
    ];
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
struct Ability {
    level: u32,
    /// Сколько секунд уже упражнялся на этом уровне.
    practice: f32,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Character {
    /// В порядке `Skill::ALL`.
    skills: [Ability; Skill::ALL.len()],
    pub traits: Vec<Trait>,
}

impl Default for Character {
    /// Ничем не примечательный: всё делает с обычной скоростью.
    fn default() -> Self {
        let ability = Ability {
            level: ORDINARY,
            practice: 0.0,
        };
        Self {
            skills: [ability; Skill::ALL.len()],
            traits: Vec::new(),
        }
    }
}

impl Character {
    /// Придумывает характер. Зависит только от карты и номера поселенца.
    pub fn roll(seed: i32, number: usize) -> Self {
        let chance = |salt: u32| random(seed ^ 0x3C1D, number, 7, salt).min(0.999);
        let pick = |salt: u32, count: usize| (chance(salt) * count as f32) as usize;
        // Любимые дела идут по кругу: иначе все могли бы оказаться лесорубами.
        let shift = (random(seed ^ 0x3C1D, 99, 7, 0).min(0.999) * 4.0) as usize;
        let favourite = (number + shift) % Skill::ALL.len();
        let skills = std::array::from_fn(|index| {
            let salt = 10 + index as u32;
            let level = if index == favourite {
                7 + pick(salt, 2)
            } else {
                2 + pick(salt, 4)
            };
            Ability {
                level: level as u32,
                practice: 0.0,
            }
        });
        // Две черты из разных пар.
        let pairs = Trait::ALL.len().div_ceil(2);
        let first = pick(1, pairs);
        let second = (first + 1 + pick(2, pairs - 1)) % pairs;
        let one_of = |pair: usize, salt: u32| {
            let pair = &Trait::ALL[pair * 2..(pair * 2 + 2).min(Trait::ALL.len())];
            pair[pick(salt, pair.len())]
        };
        Self {
            skills,
            traits: vec![one_of(first, 3), one_of(second, 4)],
        }
    }

    pub fn level(&self, skill: Skill) -> u32 {
        self.skills[skill as usize].level
    }

    /// Во сколько раз быстрее обычного делает такую работу.
    pub fn work_speed(&self, skill: Skill, config: &SkillsConfig) -> f32 {
        let share = self.level(skill).min(MASTER) as f32 / MASTER as f32;
        let (low, high) = (config.novice_speed as f32, config.master_speed as f32);
        let skilled = (low + (high - low) * share) / 100.0;
        skilled * self.factor(&[Trait::HardWorker, Trait::Lazy], config)
    }

    /// Набирается опыта. Возвращает новый уровень, если дорос до него.
    pub fn practise(&mut self, skill: Skill, seconds: f32, config: &SkillsConfig) -> Option<u32> {
        let ability = &mut self.skills[skill as usize];
        if ability.level >= MASTER {
            return None;
        }
        ability.practice += seconds;
        let needed = config.practice_seconds * (ability.level + 1) as f32;
        if ability.practice < needed {
            return None;
        }
        ability.level += 1;
        ability.practice = 0.0;
        Some(ability.level)
    }

    /// Во сколько раз эти черты меняют обычное. 1, если их нет.
    pub fn factor(&self, traits: &[Trait], config: &SkillsConfig) -> f32 {
        let own = self.traits.iter().filter(|own| traits.contains(own));
        own.map(|&own| config.traits.percent(own) as f32 / 100.0)
            .product()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;

    #[test]
    fn everyone_is_different_but_repeatable() {
        for seed in 0..30 {
            let crew: Vec<Character> = (0..8).map(|n| Character::roll(seed, n)).collect();
            assert_eq!(crew[2], Character::roll(seed, 2));
            // В любой четвёрке есть мастер каждого дела.
            for skill in Skill::ALL {
                assert!(crew[..4].iter().any(|one| one.level(skill) >= 7), "{seed}");
            }
            for one in &crew {
                let index = |own: &Trait| Trait::ALL.iter().position(|other| other == own);
                let pairs: Vec<_> = one
                    .traits
                    .iter()
                    .map(|own| index(own).unwrap() / 2)
                    .collect();
                assert!(pairs.len() == 2 && pairs[0] != pairs[1], "{:?}", one.traits);
            }
        }
        let all = (0..60).flat_map(|seed| Character::roll(seed, 1).traits);
        let all: Vec<Trait> = all.collect();
        assert!(
            Trait::ALL.iter().all(|name| all.contains(name)),
            "бывают все"
        );
    }

    #[test]
    fn practice_makes_faster() {
        let config = Config::default().skills;
        let mut one = Character::default();
        let speed = |one: &Character| one.work_speed(Skill::Mining, &config);
        assert!((speed(&one) - 1.0).abs() < 1e-6, "обычный");
        let mut seconds = 0;
        let level = loop {
            seconds += 1;
            if let Some(level) = one.practise(Skill::Mining, 1.0, &config) {
                break level;
            }
        };
        assert_eq!((level, seconds), (6, 60));
        assert!(speed(&one) > 1.05);
        assert_eq!(one.level(Skill::Building), 5, "остальное не растёт");
        for _ in 0..100_000 {
            one.practise(Skill::Mining, 1.0, &config);
        }
        assert_eq!(one.level(Skill::Mining), MASTER);

        one.traits = vec![Trait::Lazy];
        let lazy = speed(&one);
        one.traits = vec![Trait::HardWorker];
        assert!(speed(&one) > lazy * 1.3);
    }
}
