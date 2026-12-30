//! Где можно ходить: связывает поселенцев с картой и постройками.

use glam::Vec3;

use super::{
    area::{Area, SIDES, TilePos, offset},
    bushes::Bush,
    map::{self, TileKind},
    picking::Ray,
    scene::{Mark, Object, Scene, Selection},
    settlers::{Settler, SettlerId, find_path},
    sounds::Before,
    structures::Structure,
    work::{Job, Others},
};

/// Уступ выше этого не перешагнуть: на скалу не забраться.
const MAX_STEP: f32 = 0.2;

/// Самый большой шаг времени для поселенцев, секунды.
const MAX_STEP_TIME: f32 = 0.1;

/// Сколько клеток должно быть доступно пешком от места высадки.
const ROOM_TO_LIVE: usize = 300;

impl Scene {
    /// Можно ли шагнуть из клетки в соседнюю и насколько это медленно.
    pub(super) fn walk_cost(&self, from: TilePos, to: TilePos) -> Option<f32> {
        let ground = self.map.get(to.0, to.1)?;
        let has_bridge = |tile| self.structures().bridge(tile).is_some();
        // В брод спускаются по пологому берегу, это не уступ, а мост с берегом
        // вровень.
        let level = |tile: TilePos| match self.map.get(tile.0, tile.1)?.kind {
            TileKind::Ford => Some(map::PLAIN_HEIGHT),
            _ if has_bridge(tile) => Some(map::PLAIN_HEIGHT),
            _ => Some(self.tile_height(tile)),
        };
        if (ground.kind.is_water() && !has_bridge(to))
            || (level(to)? - level(from)?).abs() > MAX_STEP
        {
            return None;
        }
        let slowness = &self.config.settlers.slowness;
        match self.structures().standing(to) {
            Some(Structure::Door) => return Some(slowness.door),
            Some(Structure::Bed) => return Some(slowness.bed),

            Some(Structure::Wall | Structure::Window | Structure::Torch | Structure::Hearth) => {
                return None;
            }
            Some(Structure::Floor | Structure::Bridge | Structure::Roof | Structure::WallTorch)
            | None => {}
        }
        let ground = if has_bridge(to) {
            1.0
        } else if ground.kind == TileKind::Ford {
            slowness.ford
        } else if self.work.has_tree(to) {
            slowness.tree
        } else if self.bushes.get(to).is_some() {
            slowness.bush
        } else if ground.kind == TileKind::Forest {
            slowness.forest
        } else {
            1.0
        };
        let has_snow = self.snow.cover > 0.0 && self.structures().roof(to).is_none();
        let snow = if has_snow { self.snow.cover } else { 0.0 };
        Some(ground * (1.0 + (slowness.snow - 1.0) * snow))
    }

    /// Всё, чем заняты поселенцы.
    pub fn update_settlers(&mut self, dt: f32) {
        // При ускоренном времени шаг большой, делим его на части: иначе
        // поселенец не успевал бы ничего начать и закончить за один раз.
        let steps = (dt / MAX_STEP_TIME).ceil().max(1.0);
        let dt = dt / steps;
        for _ in 0..steps as u32 {
            self.step_settlers(dt);
            self.update_falling(dt);
            self.update_weather(self.game_hours(dt));
        }
        self.forget_missing_selection();
    }

    fn step_settlers(&mut self, dt: f32) {
        // Забираем поселенцев из сцены на время: им нужно её читать,
        // а Rust не разрешает читать и менять одно и то же сразу.
        let mut settlers = std::mem::take(&mut self.settlers);
        for index in 0..settlers.len() {
            let others = Others::new(&settlers, index);
            let settler = &mut settlers[index];
            let before = Before::new(settler);
            self.update_needs(settler, dt);
            if others.stand_at(settler.tile()) {
                settler.make_way();
            }
            self.update_job(settler, &others, dt * settler.vigor);
            settler.update(
                dt,
                &|from, to| self.walk_cost(from, to),
                |tile| self.floor_height(tile),
                &self.config.settlers,
            );
            self.settler_sounds(settler, &before);
        }
        self.settlers = settlers;
    }

    /// Приказ выбранному поселенцу по щелчку в мир (см. `order_selected`).
    pub fn order_at(&mut self, ray: Ray) -> Option<bool> {
        let tree = self.pick_object(ray).and_then(|id| self.tree_of(id));
        match tree {
            Some(tree) => self.order_selected(tree),
            None => self.order_selected(self.tile_under(ray)?),
        }
    }

    /// Приказывает выбранному поселенцу идти в клетку, а если там скала,
    /// вода у берега, дерево, спелый куст или кровать, то копать, рыбачить,
    /// рубить, поесть или лечь. `None`, если
    /// никто не выбран, `Some(false)`, если туда не дойти.
    pub fn order_selected(&mut self, goal: TilePos) -> Option<bool> {
        let Some(Selection::Settler(SettlerId(index))) = self.selection else {
            return None;
        };
        let mut settlers = std::mem::take(&mut self.settlers);
        let others = Others::new(&settlers, index);
        let accepted = settlers.get_mut(index).map(|settler| {
            if let Some(accepted) = self.assign_rock(settler, goal) {
                return accepted;
            }
            if let Some(accepted) = self.assign_fishing(settler, goal) {
                return accepted;
            }
            if self.work.has_tree(goal) {
                self.assign_tree(settler, goal)
            } else if self.bushes.get(goal).is_some_and(Bush::is_ripe) {
                self.assign_meal(settler, goal)
            } else if self.structures().standing(goal) == Some(Structure::Bed) {
                // Занятую кровать не отбирает.
                !others.has_taken(Job::Sleep(goal)) && self.assign_bed(settler, goal)
            } else {
                settler.order(
                    goal,
                    &|from, to| self.walk_cost(from, to),
                    &self.config.settlers,
                )
            }
        });
        self.settlers = settlers;
        accepted
    }

    /// Выбирает следующего поселенца, а после последнего снова первого.
    /// Возвращает его место.
    pub fn select_next_settler(&mut self) -> Option<Vec3> {
        let next = match self.selection {
            Some(Selection::Settler(SettlerId(index))) => (index + 1) % self.settlers.len(),
            _ => 0,
        };
        self.select_settler(SettlerId(next))
    }

    /// Возвращает место выбранного.
    pub fn select_settler(&mut self, id: SettlerId) -> Option<Vec3> {
        let place = self.settlers.get(id.0)?.place();
        self.selection = Some(Selection::Settler(id));
        Some(place)
    }

    pub fn is_selected(&self, id: SettlerId) -> bool {
        self.selection == Some(Selection::Settler(id))
    }

    pub fn selected_settler(&self) -> Option<&Settler> {
        match self.selection {
            Some(Selection::Settler(SettlerId(index))) => self.settlers.get(index),
            _ => None,
        }
    }

    /// Поселенец под курсором. Деревья его не заслоняют: в лесу по нему
    /// иначе было бы не попасть.
    pub(super) fn pick_settler(&self, ray: Ray) -> Option<SettlerId> {
        let ground = self.map.raycast(ray).unwrap_or(f32::INFINITY);
        self.settlers
            .iter()
            .enumerate()
            .filter_map(|(index, settler)| {
                Some((SettlerId(index), ray.hit_aabb(settler.pick_box())?))
            })
            .filter(|&(_, distance)| distance < ground)
            .min_by(|(_, a), (_, b)| a.total_cmp(b))
            .map(|(id, _)| id)
    }

    /// Поселенцы, а для выбранного ещё и клетка, куда он идёт.
    pub(super) fn settler_objects(&self) -> Vec<(Object, Mark)> {
        let mut objects = Vec::new();
        for (index, settler) in self.settlers.iter().enumerate() {
            let selected = self.selection == Some(Selection::Settler(SettlerId(index)));
            objects.extend(settler.objects().into_iter().map(|part| (part, Mark::None)));
            if let Some(goal) = settler.path().last().filter(|_| selected) {
                objects.push((self.tile_highlight(goal), Mark::Allowed));
            }
        }
        objects
    }

    /// Насколько открыта дверь: 0 закрыта, 1 распахнута. Открывается сама
    /// перед тем, кто подошёл.
    pub(super) fn door_opening(&self, tile: TilePos) -> f32 {
        const FAR: f32 = 1.1;
        const NEAR: f32 = 0.6;
        let door = map::tile_center(tile.0, tile.1);
        let nearest = self
            .settlers
            .iter()
            .map(|settler| settler.place().with_y(0.0).distance(door))
            .fold(f32::INFINITY, f32::min);
        ((FAR - nearest) / (FAR - NEAR)).clamp(0.0, 1.0)
    }

    /// Высота, на которой стоят ступни: земля, мост, пол или кровать.
    pub(super) fn floor_height(&self, tile: TilePos) -> f32 {
        const FLOOR: f32 = 0.038;
        // Верх тюфяка, как у модели в `assets/blender/structures.py`.
        const BED: f32 = 0.24;
        let on_floor = if self.structures().has_floor(tile) {
            FLOOR
        } else {
            0.0
        };
        match self.structures().standing(tile) {
            Some(Structure::Bed) => self.tile_height(tile) + BED,
            _ => self.surface_height(tile) + on_floor,
        }
    }

    /// Мост разобрали прямо под ногами: кто оказался в воде, выбирается на
    /// ближайший берег.
    pub(super) fn bring_ashore(&mut self) {
        let mut settlers = std::mem::take(&mut self.settlers);
        for settler in &mut settlers {
            let (x, z) = settler.tile();
            if self.walk_cost((x, z), (x, z)).is_some() {
                continue;
            }
            let land = self.map.land().map(|(x, z, _)| (x as i32, z as i32));
            let open = land.filter(|&tile| {
                // На скалу из воды не залезть.
                let is_low = self.tile_height(tile) <= map::PLAIN_HEIGHT + MAX_STEP;
                is_low && self.walk_cost(tile, tile).is_some()
            });
            let nearest = open.min_by_key(|tile| (tile.0 - x).pow(2) + (tile.1 - z).pow(2));
            if let Some(tile) = nearest {
                settler.move_to(tile, self.floor_height(tile));
            }
        }
        self.settlers = settlers;
    }

    /// Высаживает первых поселенцев: поближе к середине карты, но не на
    /// крошечный островок, откуда никуда не уйти.
    pub(super) fn add_settlers(&mut self, seed: i32) {
        let middle = self.map.side() as i32 / 2;
        let mut tiles: Vec<TilePos> = self
            .map
            .land()
            .map(|(x, z, _)| (x as i32, z as i32))
            .filter(|&tile| self.is_open_place(tile))
            .collect();
        tiles.sort_by_key(|&(x, z)| (x - middle).pow(2) + (z - middle).pow(2));
        // Скала тоже суша, но с неё не спуститься. Это отсеет проверка места.
        let Some(tile) = tiles
            .into_iter()
            .find(|&tile| self.reachable_from(tile, ROOM_TO_LIVE) >= ROOM_TO_LIVE)
        else {
            log::warn!("На карте нет места для поселенца");
            return;
        };
        for (number, tile) in self.landing_places(tile).into_iter().enumerate() {
            let height = self.floor_height(tile);
            let mut settler = Settler::newcomer(number, tile, height);
            settler.give_character(seed);
            self.settlers.push(settler);
        }
    }

    /// Места для высадки вокруг `start`: рядом, но не вплотную друг к другу.
    fn landing_places(&self, start: TilePos) -> Vec<TilePos> {
        const RADIUS: i32 = 6;
        let (x, z) = start;
        let distance = |a: TilePos, b: TilePos| (a.0 - b.0).abs().max((a.1 - b.1).abs());
        let near = Area::between((x - RADIUS, z - RADIUS), (x + RADIUS, z + RADIUS));
        let is_free = |tile: TilePos| {
            let path = find_path(start, tile, 500, |from, to| self.walk_cost(from, to));
            self.bushes.get(tile).is_none() && !self.work.has_tree(tile) && path.is_some()
        };
        let mut tiles: Vec<TilePos> = near.tiles().collect();
        tiles.sort_by_key(|&tile| (tile.0 - x).pow(2) + (tile.1 - z).pow(2));
        let mut places = vec![start];
        for tile in tiles {
            if places.len() == self.config.settlers.count {
                break;
            }
            if places.iter().all(|&place| distance(place, tile) >= 2) && is_free(tile) {
                places.push(tile);
            }
        }
        places
    }

    /// Трава, вокруг которой нет деревьев: поселенца хорошо видно.
    fn is_open_place(&self, (x, z): TilePos) -> bool {
        let is_grass = |tile: TilePos| {
            let ground = self.map.get(tile.0, tile.1);
            ground.is_some_and(|ground| ground.kind == TileKind::Grass)
        };
        Area::between((x - 2, z - 2), (x + 2, z + 2))
            .tiles()
            .all(is_grass)
    }

    /// Сколько клеток доступно пешком, но не больше `limit`.
    fn reachable_from(&self, start: TilePos, limit: usize) -> usize {
        let mut seen = std::collections::BTreeSet::from([start]);
        let mut queue = vec![start];
        while let Some(tile) = queue.pop() {
            for side in SIDES {
                let next = offset(tile, side);
                if seen.len() < limit && self.walk_cost(tile, next).is_some() && seen.insert(next) {
                    queue.push(next);
                }
            }
        }
        seen.len()
    }
}

/// Направляет луч сверху вниз в точку: удобно в тестах.
#[cfg(test)]
fn down_at(point: Vec3) -> Ray {
    Ray {
        origin: point + Vec3::Y * 20.0,
        direction: Vec3::NEG_Y,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::Plan;

    #[test]
    fn every_map_gets_settlers_with_room_to_live() {
        for seed in 1..=20 {
            let scene = Scene::generate(seed, Default::default(), Default::default());
            let count = scene.config.settlers.count;
            let tiles: Vec<TilePos> = scene.settlers.iter().map(Settler::tile).collect();
            let places: std::collections::BTreeSet<TilePos> = tiles.iter().copied().collect();
            assert_eq!(places.len(), count, "seed {seed}: у каждого своё место");
            for tile in tiles {
                let kind = scene.map.get(tile.0, tile.1).unwrap().kind;
                assert!(!kind.is_wet(), "seed {seed}");
            }
        }
    }

    /// Комната с дверью: поселенец снаружи получает приказ войти.
    fn scene_with_house() -> (Scene, TilePos) {
        let grass = map::Tile {
            kind: TileKind::Grass,
            height: 0.3,
        };
        let mut scene = Scene::empty(map::Map::from_fn(|_, _| grass));
        scene.settlers.push(Settler::new("Проба", (60, 60), 0.3));
        scene.build_now(Plan::walls(Area::between((62, 58), (66, 62))));
        scene.build_now(Plan::single(Structure::Door, (66, 60)));
        (scene, (64, 60))
    }

    /// Река поперёк карты: перейти её можно только по броду.
    #[test]
    fn rivers_are_crossed_at_fords() {
        let mut scene = Scene::empty(map::Map::from_fn(|x, z| {
            let (kind, height) = match (x, z) {
                (62..65, 70..72) => (TileKind::Ford, -0.07),
                (62..65, _) => (TileKind::River, 0.0),
                _ => (TileKind::Grass, 0.3),
            };
            map::Tile { kind, height }
        }));
        scene.settlers.push(Settler::new("Проба", (60, 60), 0.3));
        scene.selection = Some(Selection::Settler(SettlerId(0)));
        assert_eq!(scene.order_selected((67, 60)), Some(true));
        let mut has_waded = false;
        for _ in 0..1000 {
            scene.update_settlers(0.05);
            let (x, z) = scene.settlers[0].tile();
            let kind = scene.map.get(x, z).unwrap().kind;
            assert!(!kind.is_water(), "{x} {z}");
            has_waded |= kind == TileKind::Ford;
            if (x, z) == (67, 60) {
                break;
            }
        }
        assert!(has_waded);
        assert_eq!(scene.settlers[0].tile(), (67, 60));
        // В воду ничего не положить.
        scene.drop_items((63, 70), crate::world::Item::Logs, 5);
        let pile = scene.piles().iter().next().unwrap().0;
        assert!(!scene.map.get(pile.0, pile.1).unwrap().kind.is_wet());
    }

    /// Река поперёк карты без единого брода и поселенец на левом берегу.
    fn scene_with_river() -> Scene {
        let mut scene = Scene::empty(map::Map::from_fn(|x, _| {
            let (kind, height) = match x {
                62..66 => (TileKind::River, 0.0),
                _ => (TileKind::Grass, 0.3),
            };
            map::Tile { kind, height }
        }));
        scene.settlers.push(Settler::new("Проба", (60, 60), 0.3));
        scene.selection = Some(Selection::Settler(SettlerId(0)));
        scene
    }

    /// Мост строят с берега, клетка за клеткой, и потом по нему ходят.
    #[test]
    fn bridge_is_built_from_the_bank_and_crossed() {
        for is_stone in [false, true] {
            let mut scene = scene_with_river();
            assert_eq!(scene.order_selected((68, 60)), Some(false), "не перейти");
            let bridge = Plan::build(Structure::Bridge, Area::between((61, 60), (66, 60)));
            let bridge = if is_stone { bridge.in_stone() } else { bridge };
            let cost = scene.plan_cost(bridge).unwrap();
            assert_eq!(scene.execute(bridge), 4, "суша по краям не в счёт");
            assert_eq!(scene.execute(bridge), 0, "уже задумано");
            scene.drop_items((57, 60), cost.item, cost.count);
            for _ in 0..200 * 20 {
                scene.update_settlers(0.05);
                let (x, z) = scene.settlers[0].tile();
                let is_dry = !scene.map.get(x, z).unwrap().kind.is_wet();
                assert!(is_dry || scene.structures().bridge((x, z)).is_some());
            }
            assert_eq!(scene.blueprints().iter().count(), 0, "построен");
            assert_eq!(scene.order_selected((68, 60)), Some(true));
            for _ in 0..30 * 20 {
                scene.update_settlers(0.05);
                if scene.settlers[0].tile() == (64, 60) {
                    break;
                }
            }
            assert!(scene.settlers[0].place().y > 0.33, "идёт по настилу");
            // На мосту ничего не хранят.
            scene.drop_items((63, 60), crate::world::Item::Logs, 5);
            assert!(
                scene
                    .piles()
                    .iter()
                    .all(|(tile, _)| !(62..66).contains(&tile.0))
            );
        }
    }

    /// Если мост разобрать под ногами, никто не останется посреди реки.
    #[test]
    fn demolished_bridge_leaves_nobody_in_the_water() {
        let mut scene = scene_with_river();
        let area = Area::between((62, 60), (65, 60));
        scene.build_now(Plan::build(Structure::Bridge, area));
        assert_eq!(scene.order_selected((63, 60)), Some(true));
        for _ in 0..20 * 20 {
            scene.update_settlers(0.05);
            if scene.settlers[0].tile() == (63, 60) {
                break;
            }
        }
        assert_eq!(scene.settlers[0].tile(), (63, 60));
        assert_eq!(scene.execute(Plan::Demolish(area)), 4);
        assert_eq!(scene.settlers[0].tile(), (61, 60));
        assert_eq!(scene.order_selected((58, 60)), Some(true));
    }

    #[test]
    fn enters_the_house_through_the_door() {
        let (mut scene, inside) = scene_with_house();
        assert_eq!(scene.order_selected(inside), None, "никто не выбран");
        let place = scene.settlers[0].place();
        scene.selection = scene.pick(down_at(place));
        assert_eq!(scene.selection, Some(Selection::Settler(SettlerId(0))));
        assert_eq!(scene.order_selected(inside), Some(true));

        let mut used_door = false;
        for _ in 0..1000 {
            scene.update_settlers(0.05);
            let tile = scene.settlers[0].tile();
            let standing = scene.structures().standing(tile);
            assert!(matches!(standing, None | Some(Structure::Door)), "{tile:?}");
            if standing == Some(Structure::Door) {
                used_door = true;
                assert_eq!(scene.door_opening(tile), 1.0);
            }
            if tile == inside {
                break;
            }
        }
        assert!(used_door);
        assert_eq!(scene.settlers[0].tile(), inside);
        assert_eq!(scene.door_opening((66, 60)), 0.0, "закрылась за ним");
    }

    #[test]
    fn closed_room_is_unreachable() {
        let (mut scene, inside) = scene_with_house();
        scene.selection = Some(Selection::Settler(SettlerId(0)));
        let door = (66, 60);
        scene.execute(Plan::Demolish(Area::between(door, door)));
        scene.build_now(Plan::walls(Area::between(door, door)));
        assert_eq!(scene.order_selected(inside), Some(false));
    }
}
