//! Приоритеты работ: за что поселенец берётся сначала, а за что не берётся
//! совсем. Меняет их игрок в таблице.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::Skill;
use crate::world::work::Job;

/// Вид работы. При равном приоритете первой делают ту, что в `ALL` раньше, но
/// из ягод, рыбы, рубки и копания выбирают по расстоянию и умению.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize)]
pub enum Duty {
    /// Носить дрова в очаги.
    Hearth,
    Build,
    Farm,
    Gather,
    Fish,
    Chop,
    Mine,
    /// Носить на склад.
    Haul,
}

impl Duty {
    pub const ALL: [Self; 8] = [
        Self::Hearth,
        Self::Build,
        Self::Farm,
        Self::Gather,
        Self::Fish,
        Self::Chop,
        Self::Mine,
        Self::Haul,
    ];

    /// К каким работам относится дело. Пусто, если это не работа (еда, сон) или
    /// её нужно закончить в любом случае.
    fn of(job: Job) -> &'static [Self] {
        match job {
            Job::Refuel(_) => &[Self::Hearth],
            // Материал поднимают и для стройки, и для очага.
            Job::Fetch(_) => &[Self::Hearth, Self::Build],
            Job::Deliver(_) | Job::Build(_) => &[Self::Build],
            Job::Till(_) | Job::Sow(_) | Job::Harvest(_) => &[Self::Farm],
            Job::Gather(_) => &[Self::Gather],
            Job::Fish(_) => &[Self::Fish],
            Job::Chop(_) => &[Self::Chop],
            Job::Mine(_) => &[Self::Mine],
            Job::Haul(_) => &[Self::Haul],
            // Взятое в руки донесёт, даже если носить ему больше не велено.
            Job::Store(_) | Job::Eat(_) | Job::Sleep(_) | Job::Warm(_) => &[],
        }
    }

    /// Какое умение здесь пригодится.
    pub fn skill(self) -> Option<Skill> {
        match self {
            Self::Build => Some(Skill::Building),
            Self::Farm | Self::Gather | Self::Fish => Some(Skill::Farming),
            Self::Chop => Some(Skill::Chopping),
            Self::Mine => Some(Skill::Mining),
            Self::Hearth | Self::Haul => None,
        }
    }
}

/// Самый низкий приоритет. Самый высокий: 1.
pub const LOWEST: u8 = 4;
const ORDINARY: u8 = 3;
/// Так в сохранении записано «не делает».
const NEVER: u8 = 0;

/// Приоритеты одного поселенца. Хранятся только те, что менял игрок: так новая
/// работа не испортит старые сохранения.
#[derive(Clone, Default, PartialEq, Debug, Serialize, Deserialize)]
pub struct Duties(BTreeMap<Duty, u8>);

impl Duties {
    /// От 1 до `LOWEST`. `None`, если за такую работу не берётся.
    pub fn priority(&self, duty: Duty) -> Option<u8> {
        let level = self.0.get(&duty).copied().unwrap_or(ORDINARY);
        (level != NEVER).then_some(level.min(LOWEST))
    }

    pub fn does(&self, duty: Duty) -> bool {
        self.priority(duty).is_some()
    }

    /// Можно ли продолжать начатое дело.
    pub fn allow(&self, job: Job) -> bool {
        let duties = Duty::of(job);
        duties.is_empty() || duties.iter().any(|&duty| self.does(duty))
    }

    /// Делает работу важнее (`step` 1) или менее важной (-1). По кругу: после
    /// самой важной идёт «не делает».
    pub fn change(&mut self, duty: Duty, step: i32) {
        let level = i32::from(self.priority(duty).unwrap_or(NEVER));
        let level = (level - step).rem_euclid(i32::from(LOWEST) + 1);
        self.0.insert(duty, level as u8);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clicks_go_around_and_back() {
        let mut duties = Duties::default();
        let mut seen = Vec::new();
        for _ in 0..5 {
            seen.push(duties.priority(Duty::Chop));
            duties.change(Duty::Chop, 1);
        }
        assert_eq!(seen, [Some(3), Some(2), Some(1), None, Some(4)]);
        assert_eq!(duties.priority(Duty::Chop), Some(3));
        assert_eq!(duties.priority(Duty::Build), Some(3), "остальное то же");
        duties.change(Duty::Chop, -1);
        assert_eq!(duties.priority(Duty::Chop), Some(4));
        duties.change(Duty::Chop, -1);
        assert!(!duties.does(Duty::Chop));
    }

    #[test]
    fn wood_is_fetched_for_either_purpose() {
        let mut duties = Duties::default();
        let (fetch, chop) = (Job::Fetch((0, 0)), Job::Chop((0, 0)));
        for _ in 0..3 {
            duties.change(Duty::Build, 1);
        }
        assert!(duties.allow(fetch), "ещё для очага");
        for _ in 0..3 {
            duties.change(Duty::Hearth, 1);
        }
        assert!(!duties.allow(fetch) && duties.allow(chop));
        assert!(duties.allow(Job::Eat((0, 0))));
    }
}
