//! Поселенцы: кто они, куда идут и чем заняты.

mod body;
mod character;
mod duties;
mod path;

use std::collections::VecDeque;

use glam::{Vec2, Vec3};

use serde::{Deserialize, Serialize};

use super::{
    area::TilePos,
    items::{Item, Pile},
    map::{tile_center, to_tile_space},
    needs::Needs,
    picking::Aabb,
    random::random,
    scene::{MeshKind, Object},
    work::Job,
};
use crate::config::{SettlersConfig, SkillsConfig, Wander};
use body::Pose;

pub use character::{Character, MASTER, Skill, Trait};
pub use duties::{Duties, Duty, LOWEST};
pub use path::find as find_path;

/// Радианы в секунду.
const TURN_SPEED: f32 = 9.0;
/// Как быстро разгоняются и останавливаются руки и ноги, в секунду.
const PACE_CHANGE: f32 = 6.0;
/// Как быстро поднимается и опускается на уступах, метры в секунду.
const CLIMB_SPEED: f32 = 2.0;

/// Сколько клеток проверить, выбирая прогулку. Немного: если туда не дойти,
/// просто выберет другое место.
const WANDER_SEARCH: usize = 200;
/// Передышка между делами, секунды.
const BREATHER: f32 = 1.0;

/// Один удар топором, секунды.
pub const BLOW_PERIOD: f32 = 1.0;

/// Имена по порядку прибытия.
pub const NAMES: [&str; 8] = [
    "Освальд",
    "Бранд",
    "Гуннар",
    "Эдрик",
    "Торвальд",
    "Альрик",
    "Кнут",
    "Рагнар",
];
/// Цвета накидок в том же порядке: приглушённые, но с высоты различимые.
const CLOAKS: [Vec3; NAMES.len()] = [
    Vec3::new(0.87, 0.97, 0.92),
    Vec3::new(2.10, 0.70, 0.60),
    Vec3::new(2.10, 1.45, 0.60),
    Vec3::new(0.60, 1.05, 1.90),
    Vec3::new(0.80, 1.60, 0.70),
    Vec3::new(2.40, 2.20, 1.90),
    Vec3::new(1.40, 0.95, 0.70),
    Vec3::new(0.35, 0.35, 0.40),
];

/// Номер в `Scene::settlers`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SettlerId(pub usize);

/// Что поселенец делает, словами для игрока.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Activity {
    Resting,
    Wandering,
    FollowingOrder,
    GoingToChop,
    Chopping,
    GoingToMine,
    Mining,
    FetchingWood,
    DeliveringWood,
    GoingToBuild,
    Building,
    GoingToGather,
    Gathering,
    GoingToFish,
    Fishing,
    GoingToField,
    Tilling,
    Sowing,
    Harvesting,
    FetchingCargo,
    Storing,
    GoingToEat,
    Eating,
    GoingToSleep,
    Sleeping,
    GoingToWarm,
    Warming,
    Refueling,
}

/// Где и как лежит спящий.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct SleepingPlace {
    pub is_bed: bool,
    /// Куда направлены ноги: 0 это +Z.
    pub facing: f32,
}

#[derive(Serialize, Deserialize)]
pub struct Settler {
    pub name: String,
    /// Который по счёту. От него зависят цвет накидки и привычки.
    number: usize,
    pub needs: Needs,
    /// `None` у ничем не примечательного и в старых сохранениях.
    #[serde(default)]
    character: Option<Character>,
    /// За какую работу берётся сначала.
    #[serde(default)]
    pub duties: Duties,
    /// С какой скоростью ходит и работает: 1 обычная. Голодный и уставший медленнее.
    pub vigor: f32,
    /// Быстрее или медленнее обычного ходит по своей природе.
    #[serde(skip, default = "ordinary")]
    pub legs: f32,
    /// Место на карте (x, z).
    position: Vec2,
    /// Высота ступней. Меняется плавно, чтобы не прыгать по уступам.
    height: f32,
    facing: f32,
    walked: f32,
    pace: f32,
    /// Клетки, которые осталось пройти.
    path: VecDeque<TilePos>,
    is_order: bool,
    job: Option<Job>,
    /// Что несёт в руках.
    cargo: Option<Pile>,
    /// Сколько секунд уже машет топором или молотком. `None`, если не машет.
    swing: Option<f32>,
    /// `None`, если не спит.
    sleep: Option<SleepingPlace>,
    /// Через сколько секунд снова искать работу.
    job_pause: f32,
    rest: f32,
    /// Сколько решений уже принял: из этого числа получаются случайные.
    decisions: usize,
    /// Сделал ли в этом кадре шаг к месту работы, не по пути.
    is_stepping: bool,
}

impl Settler {
    pub fn new(name: &str, tile: TilePos, height: f32) -> Self {
        Self {
            name: name.to_owned(),
            number: 0,
            needs: Needs::default(),
            vigor: 1.0,
            legs: ordinary(),
            character: None,
            duties: Duties::default(),
            sleep: None,
            position: flat(tile_center(tile.0, tile.1)),
            height,
            facing: 0.0,
            walked: 0.0,
            pace: 0.0,
            path: VecDeque::new(),
            is_order: false,
            job: None,
            cargo: None,
            swing: None,
            job_pause: 0.0,
            rest: BREATHER,
            decisions: 0,
            is_stepping: false,
        }
    }

    /// Поселенец с именем и цветом по номеру.
    pub fn newcomer(number: usize, tile: TilePos, height: f32) -> Self {
        let number = number % NAMES.len();
        Self {
            number,
            ..Self::new(NAMES[number], tile, height)
        }
    }

    pub(in crate::world) fn shift(&mut self, by: Vec3) {
        self.position += flat(by);
    }

    pub fn tile(&self) -> TilePos {
        let tile = to_tile_space(self.place()).floor();
        (tile.x as i32, tile.y as i32)
    }

    /// Точка между ступнями.
    pub fn place(&self) -> Vec3 {
        Vec3::new(self.position.x, self.height, self.position.y)
    }

    pub fn activity(&self) -> Activity {
        if let Some(job) = self.job {
            return match (job, self.is_swinging()) {
                (Job::Chop(_), false) => Activity::GoingToChop,
                (Job::Chop(_), true) => Activity::Chopping,
                (Job::Mine(_), false) => Activity::GoingToMine,
                (Job::Mine(_), true) => Activity::Mining,
                (Job::Fetch(_), _) => Activity::FetchingWood,
                (Job::Deliver(_), _) => Activity::DeliveringWood,
                (Job::Build(_), false) => Activity::GoingToBuild,
                (Job::Build(_), true) => Activity::Building,
                (Job::Gather(_), false) => Activity::GoingToGather,
                (Job::Gather(_), true) => Activity::Gathering,
                (Job::Fish(_), false) => Activity::GoingToFish,
                (Job::Fish(_), true) => Activity::Fishing,
                (Job::Till(_) | Job::Sow(_) | Job::Harvest(_), false) => Activity::GoingToField,
                (Job::Till(_), true) => Activity::Tilling,
                (Job::Sow(_), true) => Activity::Sowing,
                (Job::Harvest(_), true) => Activity::Harvesting,
                (Job::Haul(_), _) => Activity::FetchingCargo,
                (Job::Store(_), _) => Activity::Storing,
                (Job::Eat(_), false) => Activity::GoingToEat,
                (Job::Eat(_), true) => Activity::Eating,
                (Job::Sleep(_), _) if self.sleep.is_some() => Activity::Sleeping,
                (Job::Sleep(_), _) => Activity::GoingToSleep,
                (Job::Warm(_), _) if self.is_walking() => Activity::GoingToWarm,
                (Job::Warm(_), _) => Activity::Warming,
                (Job::Refuel(_), _) => Activity::Refueling,
            };
        }
        match (self.path.is_empty(), self.is_order) {
            (true, _) => Activity::Resting,
            (false, true) => Activity::FollowingOrder,
            (false, false) => Activity::Wandering,
        }
    }

    pub fn path(&self) -> impl Iterator<Item = TilePos> {
        self.path.iter().copied()
    }

    /// Блок, по которому поселенца выбирают мышью. Немного больше фигуры:
    /// по маленькому и движущемуся трудно попасть.
    pub fn pick_box(&self) -> Aabb {
        let half = Vec3::new(0.3, 0.0, 0.3);
        Aabb {
            min: self.place() - half,
            max: self.place() + half + Vec3::Y,
        }
    }

    pub fn objects(&self) -> Vec<Object> {
        let is_eating = matches!(
            self.job,
            Some(Job::Eat(_) | Job::Gather(_) | Job::Harvest(_))
        );
        // Рыбак держит удочку, а улов у него на поясе.
        let water = match self.job {
            Some(Job::Fish(tile)) => Some(tile_center(tile.0, tile.1)),
            _ => None,
        };
        body::parts(&Pose {
            position: self.place(),
            facing: self.facing,
            walked: self.walked,
            pace: self.pace,
            tool: match self.job {
                Some(Job::Chop(_)) => Some(MeshKind::SettlerAxe),
                Some(Job::Build(_)) => Some(MeshKind::SettlerHammer),
                Some(Job::Mine(_)) => Some(MeshKind::SettlerPickaxe),
                Some(Job::Till(_) | Job::Sow(_)) => Some(MeshKind::SettlerHoe),
                Some(Job::Fish(_)) => Some(MeshKind::SettlerRod),
                _ => None,
            },
            cloak: CLOAKS[self.number],
            cargo: self.cargo.map(|pile| pile.item).filter(|_| water.is_none()),
            water,
            swing: self.swing.filter(|_| !is_eating),
            eating: self.swing.filter(|_| is_eating),
            sleep: self.sleep,
        })
    }

    /// Приказ идти в клетку. Возвращает `false`, если туда не дойти.
    pub fn order(
        &mut self,
        goal: TilePos,
        enter: &impl Fn(TilePos, TilePos) -> Option<f32>,
        config: &SettlersConfig,
    ) -> bool {
        let Some(path) = find_path(self.tile(), goal, usize::MAX, enter) else {
            return false;
        };
        self.stop_job();
        self.path = path.into();
        self.is_order = true;
        self.rest = config.wander.rest_after_order_seconds;
        true
    }

    /// Кто-то стоит на том же месте: не дожидаясь отдыха, отходит. Посланный
    /// сюда игроком остаётся.
    pub fn make_way(&mut self) {
        if self.job.is_none() && self.path.is_empty() && !self.is_order {
            self.rest = 0.0;
        }
    }

    /// Умения и черты.
    pub fn character(&self) -> Character {
        self.character.clone().unwrap_or_default()
    }

    /// Даёт характер, если его ещё нет.
    pub fn give_character(&mut self, seed: i32) {
        let number = self.number;
        self.character
            .get_or_insert_with(|| Character::roll(seed, number));
    }

    /// Набирается опыта в работе. Возвращает новый уровень, если дорос.
    pub fn practise(&mut self, skill: Skill, seconds: f32, config: &SkillsConfig) -> Option<u32> {
        self.character.as_mut()?.practise(skill, seconds, config)
    }

    pub fn job(&self) -> Option<Job> {
        self.job
    }

    pub fn start_job(&mut self, job: Job, path: Vec<TilePos>) {
        self.sleep = None;
        self.job = Some(job);
        self.path = path.into();
        self.is_order = false;
        self.swing = None;
    }

    pub fn stop_job(&mut self) {
        self.sleep = None;
        self.job = None;
        self.swing = None;
        self.path.clear();
        self.rest = BREATHER;
    }

    /// Переносит в другую клетку. Всё начатое бросает.
    pub fn move_to(&mut self, tile: TilePos, height: f32) {
        self.stop_job();
        self.is_order = false;
        self.position = flat(tile_center(tile.0, tile.1));
        self.height = height;
    }

    /// Можно ли дать ему дело. Прогулку ради дела прервёт, приказ игрока нет.
    pub fn is_ready_for_job(&mut self, dt: f32) -> bool {
        self.job_pause -= dt;
        !self.is_order && self.job_pause <= 0.0
    }

    pub fn postpone_job_search(&mut self, seconds: f32) {
        self.job_pause = seconds;
    }

    pub fn cargo(&self) -> Option<Pile> {
        self.cargo
    }

    /// Сколько таких предметов несёт.
    pub fn carried(&self, item: Item) -> u32 {
        let cargo = self.cargo.filter(|cargo| cargo.item == item);
        cargo.map_or(0, |cargo| cargo.count)
    }

    /// Берёт в руки. Вызывать, только если они пусты или там то же самое.
    pub fn pick_up(&mut self, item: Item, count: u32) {
        debug_assert!(self.cargo.is_none_or(|cargo| cargo.item == item));
        let count = count + self.carried(item);
        self.cargo = (count > 0).then_some(Pile { item, count });
    }

    pub fn put_down(&mut self, count: u32) {
        if let Some(cargo) = &mut self.cargo {
            cargo.count = cargo.count.saturating_sub(count);
        }
        self.cargo = self.cargo.filter(|cargo| cargo.count > 0);
    }

    /// Стоит ли в соседней клетке, в том числе наискосок.
    pub fn is_beside(&self, tile: TilePos) -> bool {
        let (x, z) = self.tile();
        (x - tile.0).abs().max((z - tile.1).abs()) == 1
    }

    pub fn is_walking(&self) -> bool {
        !self.path.is_empty()
    }

    pub fn is_swinging(&self) -> bool {
        self.swing.is_some()
    }

    /// Сколько секунд уже машет инструментом или рвёт ягоды.
    pub fn swing_time(&self) -> f32 {
        self.swing.unwrap_or(0.0)
    }

    /// Понемногу поворачивается к точке.
    pub fn face(&mut self, target: Vec3, dt: f32) {
        self.turn_to(flat(target) - self.position, dt);
    }

    pub fn lie_down(&mut self, place: SleepingPlace) {
        self.sleep = Some(place);
        self.facing = place.facing;
    }

    /// Где спит. `None`, если не спит.
    pub fn sleeping_place(&self) -> Option<SleepingPlace> {
        self.sleep
    }

    /// Сколько раз ступил с начала игры.
    pub fn steps(&self) -> i32 {
        (self.walked / (body::STRIDE / 2.0)) as i32
    }

    /// Сколько раз уже ударил на этом месте.
    pub fn blows(&self) -> i32 {
        (self.swing_time() / BLOW_PERIOD) as i32
    }

    /// Подходит к `target` на расстояние `reach`, поворачивается и машет
    /// инструментом. Возвращает `true`, когда уже работает.
    pub fn swing_at(&mut self, target: Vec3, reach: f32, dt: f32, config: &SettlersConfig) -> bool {
        let way = flat(target) - self.position;
        let distance = way.length();
        self.turn_to(way, dt);
        // Небольшой допуск, иначе он топтался бы на месте.
        if distance > reach + 0.03 {
            let step = (config.speed * 0.6 * dt).min(distance - reach);
            self.position += way / distance * step;
            self.walked += step;
            self.is_stepping = true;
            return false;
        }
        let wanted = way.x.atan2(way.y);
        if turn_between(self.facing, wanted).abs() > 0.25 {
            return false;
        }
        *self.swing.get_or_insert(0.0) += dt;
        true
    }

    /// `enter`: см. `path::find`. `ground`: высота земли в клетке.
    pub fn update(
        &mut self,
        dt: f32,
        enter: &impl Fn(TilePos, TilePos) -> Option<f32>,
        ground: impl Fn(TilePos) -> f32,
        config: &SettlersConfig,
    ) {
        if self.path.is_empty() && self.job.is_none() {
            self.rest -= dt;
            if self.rest <= 0.0 {
                self.wander(enter, &config.wander);
            }
        }
        if !self.path.is_empty() {
            self.swing = None;
        }
        let moved = self.walk(dt, enter, config) || self.is_stepping;
        self.is_stepping = false;

        let pace = if moved { 1.0 } else { 0.0 };
        self.pace = approach(self.pace, pace, PACE_CHANGE * dt);
        let ground = ground(self.tile());
        self.height = approach(self.height, ground, CLIMB_SPEED * dt);
    }

    /// Идёт по пути. Возвращает, сдвинулся ли с места.
    fn walk(
        &mut self,
        dt: f32,
        enter: &impl Fn(TilePos, TilePos) -> Option<f32>,
        config: &SettlersConfig,
    ) -> bool {
        let start = self.position;
        let mut time = dt;
        // За один раз можно пройти несколько клеток: при ускоренном времени
        // dt большой.
        let speed = config.speed * self.vigor * self.legs;
        while time > 0.0 {
            let Some(&next) = self.path.front() else {
                break;
            };
            let here = self.tile();
            let slowness = if next == here {
                Some(1.0)
            } else {
                enter(here, next)
            };
            let Some(slowness) = slowness else {
                // Дорогу перекрыли, например построили стену: ищем другую.
                self.find_detour(enter);
                break;
            };

            let target = flat(tile_center(next.0, next.1));
            let way = target - self.position;
            let distance = way.length();
            let step = speed / slowness * time;
            if distance > 1e-4 {
                self.turn_to(way, time);
            }
            if step >= distance {
                self.position = target;
                self.path.pop_front();
                time -= distance * slowness / speed;
            } else {
                self.position += way / distance * step;
                time = 0.0;
            }
        }
        let moved = self.position.distance(start);
        self.walked += moved;
        moved > 0.0
    }

    fn turn_to(&mut self, way: Vec2, dt: f32) {
        let turn = turn_between(self.facing, way.x.atan2(way.y));
        let limit = TURN_SPEED * dt;
        self.facing += turn.clamp(-limit, limit);
    }

    fn find_detour(&mut self, enter: &impl Fn(TilePos, TilePos) -> Option<f32>) {
        let goal = self.path.back().copied();
        let path = goal.and_then(|goal| find_path(self.tile(), goal, usize::MAX, enter));
        self.path = path.unwrap_or_default().into();
    }

    /// Выбирает, куда прогуляться.
    fn wander(&mut self, enter: &impl Fn(TilePos, TilePos) -> Option<f32>, config: &Wander) {
        self.decisions += 1;
        let pick = |salt| {
            let value = random(0, self.decisions, self.number, salt);
            ((value * 2.0 - 1.0) * config.radius as f32).round() as i32
        };
        let (x, z) = self.tile();
        let goal = (x + pick(0), z + pick(1));
        self.path = find_path((x, z), goal, WANDER_SEARCH, enter)
            // Близкое место за стеной может оказаться очень далеко. Не пойдёт.
            .filter(|path| path.len() <= 3 * config.radius as usize)
            .unwrap_or_default()
            .into();
        self.is_order = false;
        self.rest = config.rest_seconds * (0.5 + random(0, self.decisions, self.number, 2) * 2.0);
    }
}

fn ordinary() -> f32 {
    1.0
}

fn flat(point: Vec3) -> Vec2 {
    Vec2::new(point.x, point.z)
}

/// Кратчайший поворот от одного угла к другому: от -180° до 180°.
fn turn_between(from: f32, to: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    (to - from + PI).rem_euclid(TAU) - PI
}

/// Приближает `value` к `target` не больше чем на `step`.
fn approach(value: f32, target: f32, step: f32) -> f32 {
    value + (target - value).clamp(-step, step)
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: TilePos = (50, 50);

    fn config() -> SettlersConfig {
        crate::config::Config::default().settlers
    }

    fn settler() -> Settler {
        Settler::new("Проба", START, 0.0)
    }

    /// Идёт, пока не дойдёт. Возвращает, сколько секунд это заняло.
    fn finish(settler: &mut Settler, enter: impl Fn(TilePos, TilePos) -> Option<f32>) -> f32 {
        let config = config();
        let mut seconds = 0.0;
        while !settler.path.is_empty() {
            settler.update(0.05, &enter, |_| 0.0, &config);
            seconds += 0.05;
            assert!(seconds < 60.0, "застрял");
        }
        seconds
    }

    #[test]
    fn follows_the_order_at_the_right_speed() {
        let config = config();
        let mut settler = settler();
        assert!(settler.order((60, 50), &|_, _| Some(1.0), &config));
        assert_eq!(settler.activity(), Activity::FollowingOrder);
        let seconds = finish(&mut settler, |_, _| Some(1.0));
        assert_eq!(settler.tile(), (60, 50));
        assert!((seconds - 10.0 / config.speed).abs() < 0.2, "{seconds}");
        assert!((settler.walked - 10.0).abs() < 0.01);
        assert!(
            (settler.facing - std::f32::consts::FRAC_PI_2).abs() < 0.01,
            "лицом к +X"
        );
    }

    #[test]
    fn big_time_steps_do_not_overshoot() {
        let config = config();
        let mut settler = settler();
        settler.order((53, 50), &|_, _| Some(1.0), &config);
        settler.update(100.0, &|_, _| Some(1.0), |_| 0.0, &config);
        assert_eq!(settler.tile(), (53, 50));
        assert!((settler.walked - 3.0).abs() < 1e-3);
    }

    #[test]
    fn finds_a_detour_when_the_way_is_blocked() {
        let config = config();
        let mut settler = settler();
        settler.order((54, 50), &|_, _| Some(1.0), &config);
        // Уже в пути выросла стена.
        let wall = |_, to: TilePos| (to != (52, 50)).then_some(1.0);
        finish(&mut settler, wall);
        assert_eq!(settler.tile(), (54, 50));
        assert!(settler.walked > 4.5, "обошёл");
    }

    #[test]
    fn stops_when_locked_in() {
        let config = config();
        let mut settler = settler();
        settler.order((54, 50), &|_, _| Some(1.0), &config);
        let locked = |_, _| None;
        settler.update(0.1, &locked, |_| 0.0, &config);
        assert_eq!(settler.activity(), Activity::Resting);
        assert!(!settler.order((54, 50), &locked, &config));
    }

    #[test]
    fn wanders_nearby_when_idle() {
        let config = config();
        let mut settler = settler();
        let mut visited = std::collections::BTreeSet::new();
        for _ in 0..4000 {
            settler.update(0.05, &|_, _| Some(1.0), |_| 0.0, &config);
            visited.insert(settler.tile());
        }
        assert!(visited.len() > 20, "{}", visited.len());
    }
}
