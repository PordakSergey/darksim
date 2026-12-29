//! Работа поселенцев: что игрок поручил и кто этим занят.
//!
//! Сам поселенец умеет только ходить и махать топором. Куда идти и когда
//! дерево срублено, решает этот модуль: у него есть доступ ко всей сцене.

mod building;
mod chopping;
mod farming;
mod fishing;
mod gathering;
mod hauling;
mod mining;
mod refueling;

use std::collections::{BTreeMap, BTreeSet};

use glam::Mat4;
use serde::{Deserialize, Serialize};

use super::{
    area::{Area, SIDES, TilePos, offset},
    blueprints::Site,
    items::{Item, Pile},
    scene::{ObjectId, Scene},
    settlers::{Duty, LOWEST, Settler, SettlerId, Skill, Trait, find_path},
};
use chopping::FallingTree;

/// Дело, которым занят поселенец.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Job {
    /// Рубить дерево в этой клетке.
    Chop(TilePos),
    /// Копать скалу в этой клетке.
    Mine(TilePos),
    /// Поднять материал для стройки в этой клетке.
    Fetch(TilePos),
    /// Отнести их к чертежу.
    Deliver(Site),
    /// Строить по чертежу.
    Build(Site),
    /// Собрать ягоды впрок с куста в этой клетке.
    Gather(TilePos),
    /// Ловить рыбу в этой клетке воды, стоя рядом.
    Fish(TilePos),
    /// Вскопать грядку, засеять её и собрать урожай.
    Till(TilePos),
    Sow(TilePos),
    Harvest(TilePos),
    /// Поднять кучу, чтобы унести на склад.
    Haul(TilePos),
    /// Положить ношу в эту клетку склада.
    Store(TilePos),
    /// Есть ягоды в этой клетке, с куста или из корзины (см. `needs`).
    Eat(TilePos),
    /// Спать в этой клетке: в кровати или на земле.
    Sleep(TilePos),
    /// Греться у огня в этой клетке.
    Warm(TilePos),
    /// Подбросить дров в очаг.
    Refuel(TilePos),
}

/// Чем заняты остальные поселенцы: чтобы не хвататься за одно и то же.
#[derive(Default)]
pub struct Others {
    jobs: Vec<Job>,
    /// Что уже несут.
    cargo: Vec<Pile>,
    tiles: Vec<TilePos>,
}

impl Others {
    /// Все, кроме поселенца с номером `index`.
    pub fn new(settlers: &[Settler], index: usize) -> Self {
        let mut others = Self::default();
        for (other, settler) in settlers.iter().enumerate() {
            if other != index {
                others.jobs.extend(settler.job());
                others.cargo.extend(settler.cargo());
                others.tiles.push(settler.tile());
            }
        }
        others
    }

    /// Сколько таких предметов уже несут.
    fn carried(&self, item: Item) -> u32 {
        let cargo = self.cargo.iter().filter(|cargo| cargo.item == item);
        cargo.map(|cargo| cargo.count).sum()
    }

    pub fn has_taken(&self, job: Job) -> bool {
        self.jobs.contains(&job)
    }

    pub fn stand_at(&self, tile: TilePos) -> bool {
        self.tiles.contains(&tile)
    }
}

/// Сколько ближайших мест проверить, прежде чем решить, что дойти нельзя.
const CANDIDATES: usize = 4;
/// А если дорога до ближайшего идёт в обход озера или скал, то смотрим и на
/// столько следующих: до них может оказаться ближе.
const DETOUR_CANDIDATES: usize = 10;
/// Во сколько раз дорога длиннее прямой, чтобы считаться обходом.
const DETOUR: f32 = 1.8;
/// Через сколько секунд снова искать работу, если ничего не нашлось. Поиск
/// пути недёшев, каждый кадр его повторять нельзя.
pub(super) const SEARCH_PAUSE: f32 = 1.5;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Work {
    /// Деревья на карте. Через их клетки идти медленно, а строить нельзя.
    #[serde(with = "crate::save::pairs")]
    pub trees: BTreeMap<TilePos, ObjectId>,
    /// Деревья, которые игрок велел срубить.
    marked: BTreeSet<TilePos>,
    /// Скалы, которые игрок велел выкопать.
    rocks: BTreeSet<TilePos>,
    /// Сколько секунд каждое начатое дерево или скалу уже рубили. Работу можно бросить
    /// и продолжить позже.
    #[serde(with = "crate::save::pairs")]
    progress: BTreeMap<TilePos, f32>,
    falling: Vec<FallingTree>,
}

impl Work {
    pub fn shift(&mut self, shift: Mat4) {
        for tree in &mut self.falling {
            tree.shift(shift);
        }
    }

    pub fn has_tree(&self, tile: TilePos) -> bool {
        self.trees.contains_key(&tile)
    }

    pub fn is_marked(&self, tile: TilePos) -> bool {
        self.marked.contains(&tile)
    }

    /// Деревья в области, судьба которых изменится, если её протянуть.
    /// Обычно это непомеченные, а если помечены все, то все: пометка снимется.
    pub fn affected_by(&self, area: Area) -> Vec<TilePos> {
        let trees = || area.tiles().filter(|&tile| self.has_tree(tile));
        let new: Vec<TilePos> = trees().filter(|&tile| !self.is_marked(tile)).collect();
        if new.is_empty() {
            trees().collect()
        } else {
            new
        }
    }

    /// Помечает деревья в области или снимает пометку. Возвращает, сколько.
    pub fn toggle_marks(&mut self, area: Area) -> usize {
        let affected = self.affected_by(area);
        for &tile in &affected {
            if !self.marked.remove(&tile) {
                self.marked.insert(tile);
            }
        }
        affected.len()
    }
}

/// Поселенец чему-то научился: об этом стоит сказать игроку.
pub struct Promotion {
    pub name: String,
    pub skill: Skill,
    pub level: u32,
}

impl Scene {
    /// Сколько клеток проверить, выбирая дело: четверть карты. Приказ игрока
    /// ищет дорогу без предела.
    pub(in crate::world) fn search_limit(&self) -> usize {
        self.map.grid().len() / 4
    }

    /// Кто и чему научился с прошлого вызова.
    pub fn take_promotions(&mut self) -> Vec<Promotion> {
        std::mem::take(&mut self.promotions)
    }

    /// Сколько штук уносит за раз этот поселенец.
    fn carry_limit(&self, settler: &Settler) -> u32 {
        let limit = self.config.work.carry_limit as f32;
        let strength = settler
            .character()
            .factor(&[Trait::Strong], &self.config.skills);
        (limit * strength).round() as u32
    }

    pub fn is_tree_marked(&self, tile: TilePos) -> bool {
        self.work.is_marked(tile)
    }

    /// Дерево под лучом: его клетка.
    pub fn tree_of(&self, id: ObjectId) -> Option<TilePos> {
        let mut trees = self.work.trees.iter();
        trees.find(|(_, tree)| **tree == id).map(|(&tile, _)| tile)
    }

    /// Поручает конкретное дерево конкретному поселенцу.
    pub(super) fn assign_tree(&mut self, settler: &mut Settler, tile: TilePos) -> bool {
        let Some(path) = self.path_beside(settler, tile, usize::MAX) else {
            return false;
        };
        self.work.marked.insert(tile);
        settler.start_job(Job::Chop(tile), path);
        true
    }

    /// Один шаг работы.
    pub(super) fn update_job(&mut self, settler: &mut Settler, others: &Others, dt: f32) {
        let config = self.config.clone();
        let skill = settler.job().and_then(Skill::of);
        let speed = skill.map_or(1.0, |skill| {
            settler.character().work_speed(skill, &config.skills)
        });
        self.do_job(settler, others, dt * speed);
        // Учится, пока работает, а не пока идёт. Опыт считаем по времени, а не
        // по сделанному: неумелый не должен учиться медленнее мастера.
        if let Some(skill) = skill
            && settler.is_swinging()
            && let Some(level) = settler.practise(skill, dt, &config.skills)
        {
            self.promotions.push(Promotion {
                name: settler.name.clone(),
                skill,
                level,
            });
        }
    }

    fn do_job(&mut self, settler: &mut Settler, others: &Others, dt: f32) {
        match settler.job() {
            None => self.find_job(settler, others, dt),
            Some(Job::Chop(tile)) if !self.work.is_marked(tile) => settler.stop_job(),
            Some(Job::Chop(tile)) => self.chop(settler, tile, dt),
            Some(Job::Mine(tile)) => self.mine(settler, tile, dt),
            Some(Job::Fetch(tile)) => self.fetch(settler, tile),
            Some(Job::Deliver(site)) => self.deliver(settler, site),
            Some(Job::Build(site)) => self.build(settler, site, others, dt),
            Some(Job::Gather(tile)) => self.gather(settler, tile, dt),
            Some(Job::Fish(tile)) => self.fish(settler, tile, others, dt),
            Some(Job::Till(tile)) => self.till_field(settler, tile, dt),
            Some(Job::Sow(tile)) => self.sow(settler, tile, dt),
            Some(Job::Harvest(tile)) => self.harvest(settler, tile, dt),
            Some(Job::Haul(tile)) => self.haul(settler, tile),
            Some(Job::Store(tile)) => self.store(settler, tile),
            Some(Job::Eat(tile)) => self.eat(settler, tile, dt),
            Some(Job::Sleep(tile)) => self.sleep(settler, tile, others, dt),
            Some(Job::Warm(tile)) => self.warm_up(settler, tile, dt),
            Some(Job::Refuel(tile)) => self.refuel(settler, tile),
        }
    }

    /// Находит дело свободному поселенцу. Еда, тепло и сон важнее работы, а
    /// порядок работ задаёт игрок (см. `Duties`).
    fn find_job(&mut self, settler: &mut Settler, others: &Others, dt: f32) {
        if !settler.is_ready_for_job(dt) {
            return;
        }
        // С ношей в руках не едят и не спят: сначала донесёт или положит.
        let need = || self.find_need_job(settler, others);
        if let Some((job, path)) = (settler.cargo().is_none()).then(need).flatten() {
            settler.start_job(job, path);
            return;
        }
        if let Some((job, path)) = self.find_work(settler, others) {
            settler.start_job(job, path);
            return;
        }
        if let Some(cargo) = settler.cargo() {
            if let Some((job, path)) = self.find_storing_job(settler, cargo.item, others) {
                settler.start_job(job, path);
                return;
            }
            // Склада нет или он полон: кладёт на землю.
            self.drop_items(settler.tile(), cargo.item, cargo.count);
            settler.put_down(cargo.count);
            if let Some((job, path)) = self.find_work(settler, others) {
                settler.start_job(job, path);
                return;
            }
        }
        settler.postpone_job_search(SEARCH_PAUSE);
    }

    /// Самая важная для этого поселенца работа. При равных приоритетах дрова
    /// важнее стройки, стройка важнее грядок, а грядки важнее рубки, сбора ягод,
    /// рыбалки и копания: созревшее может замёрзнуть. На склад носят в последнюю очередь.
    fn find_work(&self, settler: &Settler, others: &Others) -> Option<(Job, Vec<TilePos>)> {
        (1..=LOWEST).find_map(|level| {
            let does = |duty| settler.duties.priority(duty) == Some(level);
            let fuel = || self.find_refueling_job(settler, others);
            let build = || self.find_building_job(settler, others);
            let carrying = does(Duty::Hearth).then(fuel).flatten();
            let carrying = carrying.or_else(|| does(Duty::Build).then(build).flatten());
            // Остальное делают с пустыми руками.
            if carrying.is_some() || settler.cargo().is_some() {
                return carrying;
            }
            let farm = || self.find_farming_job(settler, others);
            let haul = || self.find_hauling_job(settler, others);
            let found = does(Duty::Farm).then(farm).flatten();
            found
                .or_else(|| self.find_marked_job(settler, others, does))
                .or_else(|| does(Duty::Haul).then(haul).flatten())
        })
    }

    /// То, что игрок пометил: деревья, кусты, места для рыбалки и
    /// скалы. `does`: что из этого
    /// сейчас искать.
    fn find_marked_job(
        &self,
        settler: &Settler,
        others: &Others,
        does: impl Fn(Duty) -> bool,
    ) -> Option<(Job, Vec<TilePos>)> {
        let mut places: Vec<(TilePos, Job)> = Vec::new();
        if does(Duty::Chop) {
            let trees = self.work.marked.iter();
            places.extend(trees.map(|&tile| (tile, Job::Chop(tile))));
        }
        if does(Duty::Gather) {
            places.extend(self.gathering_places());
        }
        if does(Duty::Fish) {
            places.extend(self.fishing_places());
        }
        if does(Duty::Mine) {
            places.extend(self.mining_places());
        }
        let free = places
            .into_iter()
            .filter(|&(tile, job)| !others.has_taken(job) && !others.has_taken(Job::Eat(tile)));
        // Каждый тянется к тому, что умеет лучше.
        let character = settler.character();
        let appeal = |job: &Job| {
            let speed = Skill::of(*job).map(|s| character.work_speed(s, &self.config.skills));
            speed.unwrap_or(1.0).powi(2)
        };
        self.most_suitable(settler, free, appeal, |tile| {
            self.path_beside(settler, tile, self.search_limit())
        })
    }

    /// Меняет приоритет работы: `step` 1 важнее, -1 менее важно. Начатое дело
    /// бросает, только если за него больше не берётся.
    pub fn change_duty(&mut self, SettlerId(index): SettlerId, duty: Duty, step: i32) {
        let Some(settler) = self.settlers.get_mut(index) else {
            return;
        };
        let job = settler.job();
        let is_allowed = |settler: &Settler| job.is_none_or(|job| settler.duties.allow(job));
        // Порученное приказом могло быть не в его обязанностях и раньше: щелчок по
        // другой работе такое дело не отменяет.
        let was_allowed = is_allowed(settler);
        settler.duties.change(duty, step);
        if was_allowed && !is_allowed(settler) {
            settler.stop_job();
        }
        // Пусть поищет новое дело сразу, а не через полторы секунды.
        settler.postpone_job_search(0.0);
    }

    /// Выбирает ближайшее место, до которого можно дойти. `path` ищет дорогу.
    pub(super) fn nearest<T>(
        &self,
        settler: &Settler,
        places: impl Iterator<Item = (TilePos, T)>,
        path: impl Fn(TilePos) -> Option<Vec<TilePos>>,
    ) -> Option<(T, Vec<TilePos>)> {
        self.most_suitable(settler, places, |_| 1.0, path)
    }

    /// То же, но кому-то одни места милее других: `appeal` 2 значит, что ради
    /// такого места не жаль пройти вдвое дальше.
    fn most_suitable<T>(
        &self,
        settler: &Settler,
        places: impl Iterator<Item = (TilePos, T)>,
        appeal: impl Fn(&T) -> f32,
        path: impl Fn(TilePos) -> Option<Vec<TilePos>>,
    ) -> Option<(T, Vec<TilePos>)> {
        let (x, z) = settler.tile();
        let mut places: Vec<(TilePos, T)> = places.collect();
        let distance = |(tile, place): &(TilePos, T)| {
            let away = (tile.0 - x).pow(2) + (tile.1 - z).pow(2);
            (away as f32).sqrt() / appeal(place)
        };
        places.sort_by(|a, b| distance(a).total_cmp(&distance(b)));
        let mut best: Option<(f32, T, Vec<TilePos>)> = None;
        for (number, candidate) in places.into_iter().take(DETOUR_CANDIDATES).enumerate() {
            let straight = distance(&candidate);
            // Дорога не бывает короче прямой, значит, лучше уже не найти.
            let is_hopeless = best
                .as_ref()
                .is_some_and(|(length, ..)| straight >= *length);
            if is_hopeless || (best.is_none() && number >= CANDIDATES) {
                break;
            }
            let (tile, place) = candidate;
            let Some(path) = path(tile) else { continue };
            let length = path.len() as f32 / appeal(&place);
            if length <= straight * DETOUR + 4.0 && best.is_none() {
                return Some((place, path));
            }
            if best.as_ref().is_none_or(|(least, ..)| length < *least) {
                best = Some((length, place, path));
            }
        }
        best.map(|(_, place, path)| (place, path))
    }

    /// Путь в саму клетку.
    pub(super) fn path_to(
        &self,
        settler: &Settler,
        goal: TilePos,
        limit: usize,
    ) -> Option<Vec<TilePos>> {
        find_path(settler.tile(), goal, limit, |from, to| {
            self.walk_cost(from, to)
        })
    }

    /// Путь до клетки рядом с целью. В саму цель войти может быть и нельзя:
    /// например, там стена, в которую врезают дверь.
    pub(super) fn path_beside(
        &self,
        settler: &Settler,
        goal: TilePos,
        limit: usize,
    ) -> Option<Vec<TilePos>> {
        let start = settler.tile();
        if start == goal {
            // Стоит прямо на месте работы: отходит в сторону.
            let beside = SIDES.into_iter().map(|side| offset(goal, side));
            let mut free = beside.filter(|&tile| self.walk_cost(goal, tile).is_some());
            return free.next().map(|tile| vec![tile]);
        }
        let mut path = find_path(start, goal, limit, |from, to| {
            if to == goal {
                Some(1.0)
            } else {
                self.walk_cost(from, to)
            }
        })?;
        path.pop();
        Some(path)
    }
}

#[cfg(test)]
mod tests {
    use glam::{Mat4, Vec3};

    use super::*;
    use crate::world::{
        MeshKind, Object, Plan, Structure,
        map::{Map, Tile, TileKind, tile_center},
        settlers::Activity,
    };

    /// Лес: деревья в указанных клетках, поселенец в (60, 60).
    fn forest(trees: &[TilePos]) -> Scene {
        let tile = Tile {
            kind: TileKind::Forest,
            height: 0.3,
        };
        let mut scene = Scene::empty(Map::from_fn(|_, _| tile));
        for &(x, z) in trees {
            let id = scene.add(Object {
                mesh: MeshKind::Spruce,
                transform: Mat4::from_translation(tile_center(x, z).with_y(0.3)),
                color: Vec3::ONE,
                selectable: true,
                lit: false,
            });
            scene.work.trees.insert((x, z), id);
        }
        scene.settlers.push(Settler::new("Проба", (60, 60), 0.3));
        scene
    }

    fn mark(scene: &mut Scene, a: TilePos, b: TilePos) -> usize {
        scene.execute(Plan::Chop(Area::between(a, b)))
    }

    #[test]
    fn marking_twice_removes_the_mark() {
        let mut scene = forest(&[(65, 60), (66, 60)]);
        assert_eq!(mark(&mut scene, (64, 59), (65, 61)), 1);
        // Одно ещё не помечено: помечается оно, а старая пометка остаётся.
        assert_eq!(mark(&mut scene, (64, 59), (67, 61)), 1);
        assert_eq!(scene.work.marked.len(), 2);
        assert_eq!(mark(&mut scene, (64, 59), (67, 61)), 2);
        assert!(scene.work.marked.is_empty());
        assert_eq!(mark(&mut scene, (10, 10), (20, 20)), 0, "там нет деревьев");
    }

    #[test]
    fn settler_chops_marked_trees_and_leaves_logs() {
        let mut scene = forest(&[(65, 60), (56, 60), (60, 70)]);
        mark(&mut scene, (50, 55), (70, 65));
        assert!(!scene.is_buildable((65, 60)), "на дереве не построить");

        let mut worked = false;
        for _ in 0..2000 {
            scene.update_settlers(0.05);
            worked |= scene.settlers[0].activity() == Activity::Chopping;
        }
        assert!(worked);
        assert_eq!(scene.work.trees.len(), 1, "непомеченное не тронуто");
        assert_eq!(scene.objects.len(), 1);
        assert!(scene.work.marked.is_empty() && scene.work.progress.is_empty());
        assert!(scene.work.falling.is_empty(), "упавшие убраны");
        assert_eq!(scene.piles().iter().count(), 2);
        assert!(scene.piles().count(Item::Logs) >= 4);
        assert_eq!(scene.settlers[0].job(), None);
        // Место расчищено.
        assert_eq!(scene.build_now(Plan::single(Structure::Torch, (65, 60))), 1);
        assert_eq!(
            scene.piles().iter().count(),
            2,
            "брёвна сдвинулись, но не пропали"
        );
        assert!(scene.piles().get((65, 60)).is_none());
    }

    #[test]
    fn removed_mark_stops_the_work_but_keeps_progress() {
        let mut scene = forest(&[(62, 60)]);
        mark(&mut scene, (62, 60), (62, 60));
        while scene.work.progress.is_empty() {
            scene.update_settlers(0.05);
        }
        scene.update_settlers(1.0);
        mark(&mut scene, (62, 60), (62, 60));
        scene.update_settlers(0.05);
        assert_eq!(scene.settlers[0].job(), None);
        assert!(scene.work.progress[&(62, 60)] >= 1.0);
        assert!(scene.work.has_tree((62, 60)));
    }

    #[test]
    fn player_order_interrupts_the_work() {
        let mut scene = forest(&[(62, 60)]);
        mark(&mut scene, (62, 60), (62, 60));
        scene.update_settlers(0.05);
        assert!(scene.settlers[0].job().is_some());
        scene.select_next_settler();
        assert_eq!(scene.order_selected((50, 60)), Some(true));
        scene.update_settlers(0.05);
        assert_eq!(scene.settlers[0].job(), None);
        assert_eq!(scene.settlers[0].activity(), Activity::FollowingOrder);
        assert!(scene.work.is_marked((62, 60)), "вернётся к нему позже");
    }

    #[test]
    fn unreachable_tree_does_not_hang_the_game() {
        let mut scene = forest(&[(80, 80)]);
        scene.build_now(Plan::walls(Area::between((78, 78), (82, 82))));
        mark(&mut scene, (80, 80), (80, 80));
        for _ in 0..200 {
            scene.update_settlers(0.05);
        }
        assert!(scene.settlers[0].job().is_none());
        assert!(scene.work.has_tree((80, 80)));
    }

    /// Дерево и скала на одном расстоянии: каждый берётся за то, что умеет.
    #[test]
    fn masters_choose_their_own_work() {
        let mut chosen = Vec::new();
        for number in 0..8 {
            let mut scene = forest(&[(66, 60)]);
            let rock = Tile {
                kind: TileKind::Rock,
                height: 1.3,
            };
            scene.map.set((54, 60), rock);
            mark(&mut scene, (66, 60), (66, 60));
            scene.execute(Plan::Mine(Area::between((54, 60), (54, 60))));
            let mut settler = Settler::newcomer(number, (60, 60), 0.3);
            settler.give_character(3);
            let character = settler.character();
            scene.settlers = vec![settler];
            scene.update_settlers(0.05);
            let (chop, mine) = (
                character.level(Skill::Chopping),
                character.level(Skill::Mining),
            );
            match scene.settlers[0].job() {
                Some(Job::Chop(_)) => assert!(chop >= mine, "{chop} {mine}"),
                Some(Job::Mine(_)) => assert!(mine >= chop, "{chop} {mine}"),
                other => panic!("{other:?}"),
            }
            chosen.push(scene.settlers[0].job());
        }
        chosen.dedup();
        assert!(chosen.len() > 1, "выбирают разное");
    }

    /// Делает работу ненужной поселенцу: три щелчка от обычного приоритета.
    fn forbid(scene: &mut Scene, duty: Duty) {
        for _ in 0..3 {
            scene.change_duty(SettlerId(0), duty, 1);
        }
        assert!(!scene.settlers[0].duties.does(duty));
    }

    #[test]
    fn forbidden_work_is_dropped_and_not_taken_again() {
        let mut scene = forest(&[(64, 60)]);
        mark(&mut scene, (64, 60), (64, 60));
        scene.update_settlers(0.1);
        assert_eq!(scene.settlers[0].job(), Some(Job::Chop((64, 60))));
        forbid(&mut scene, Duty::Chop);
        assert_eq!(scene.settlers[0].job(), None);
        for _ in 0..100 {
            scene.update_settlers(0.1);
            assert_eq!(scene.settlers[0].job(), None);
        }
        // Прямой приказ игрока важнее таблицы.
        scene.selection = Some(crate::world::scene::Selection::Settler(SettlerId(0)));
        assert_eq!(scene.order_selected((64, 60)), Some(true));
        scene.change_duty(SettlerId(0), Duty::Mine, 1);
        scene.update_settlers(0.1);
        assert_eq!(scene.settlers[0].job(), Some(Job::Chop((64, 60))));
    }

    #[test]
    fn important_work_goes_first() {
        let start = |change: &dyn Fn(&mut Scene)| {
            let mut scene = forest(&[(66, 60)]);
            mark(&mut scene, (66, 60), (66, 60));
            // Грядка рядом, и обычно она важнее рубки.
            let field = (58, 60);
            scene.execute(Plan::Farm(Area::between(field, field)));
            change(&mut scene);
            scene.update_settlers(0.1);
            scene.settlers[0].job()
        };
        assert_eq!(start(&|_| {}), Some(Job::Till((58, 60))));
        let chop = Some(Job::Chop((66, 60)));
        assert_eq!(start(&|s| s.change_duty(SettlerId(0), Duty::Chop, 1)), chop);
        assert_eq!(
            start(&|s| s.change_duty(SettlerId(0), Duty::Farm, -1)),
            chop
        );
    }
}
