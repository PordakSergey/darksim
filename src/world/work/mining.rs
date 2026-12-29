//! Копание скал: клетка скалы превращается в каменный пол и груду камня или руды.

use std::collections::BTreeSet;

use super::{Job, Work};
use crate::world::{
    area::{Area, SIDES, TilePos, offset},
    construction::Plan,
    items::Item,
    map::{PLAIN_HEIGHT, Tile, TileKind, tile_center},
    scene::Scene,
    settlers::Settler,
    sounds::Sound,
};

/// На каком расстоянии от середины клетки удобно бить киркой, метры. Больше
/// половины клетки: в саму скалу не войти.
const PICKAXE_REACH: f32 = 0.82;

impl Work {
    /// Скалы, которые игрок велел выкопать.
    pub fn marked_rocks(&self) -> &BTreeSet<TilePos> {
        &self.rocks
    }
}

impl Scene {
    pub fn is_rock_marked(&self, tile: TilePos) -> bool {
        self.work.rocks.contains(&tile)
    }

    fn is_rock(&self, tile: TilePos) -> bool {
        let ground = self.map.get(tile.0, tile.1);
        ground.is_some_and(|ground| ground.kind == TileKind::Rock)
    }

    /// Скалы в области, пометка которых изменится: непомеченные, а если
    /// помечены все, то все. Так же, как у деревьев (`Work::affected_by`).
    pub(in crate::world) fn rocks_affected_by(&self, area: Area) -> Vec<TilePos> {
        let is_marked = |tile: &TilePos| self.work.rocks.contains(tile);
        let rocks: Vec<TilePos> = area.tiles().filter(|&tile| self.is_rock(tile)).collect();
        if rocks.iter().all(is_marked) {
            return rocks;
        }
        rocks.into_iter().filter(|tile| !is_marked(tile)).collect()
    }

    pub(in crate::world) fn toggle_rock_marks(&mut self, area: Area) -> usize {
        let affected = self.rocks_affected_by(area);
        for &tile in &affected {
            if !self.work.rocks.remove(&tile) {
                self.work.rocks.insert(tile);
            }
        }
        self.has_cover_changes |= !affected.is_empty();
        affected.len()
    }

    /// Помеченные скалы, к которым можно подойти. Те, что в глубине, откроются,
    /// когда выкопают крайние.
    pub(super) fn mining_places(&self) -> impl Iterator<Item = (TilePos, Job)> {
        let is_open = |&&tile: &&TilePos| {
            let mut beside = SIDES.iter().map(|&side| offset(tile, side));
            beside.any(|next| self.walk_cost(next, next).is_some())
        };
        let rocks = self.work.rocks.iter().filter(is_open);
        rocks.map(|&tile| (tile, Job::Mine(tile)))
    }

    /// Поручает конкретную скалу конкретному поселенцу. `None`, если в клетке
    /// не скала, `Some(false)`, если к ней не подойти.
    pub(in crate::world) fn assign_rock(
        &mut self,
        settler: &mut Settler,
        tile: TilePos,
    ) -> Option<bool> {
        if !self.is_rock(tile) {
            return None;
        }
        let Some(path) = self.path_beside(settler, tile, usize::MAX) else {
            return Some(false);
        };
        self.work.rocks.insert(tile);
        self.has_cover_changes = true;
        settler.start_job(Job::Mine(tile), path);
        Some(true)
    }

    pub(super) fn mine(&mut self, settler: &mut Settler, tile: TilePos, dt: f32) {
        if settler.is_walking() {
            return;
        }
        // Пометку могли снять, скалу выкопать, а дорогу перекрыть.
        if !self.work.rocks.contains(&tile) || !settler.is_beside(tile) {
            settler.stop_job();
            return;
        }
        let rock = tile_center(tile.0, tile.1);
        if !settler.swing_at(rock, PICKAXE_REACH, dt, &self.config.settlers) {
            return; // ещё подходит или поворачивается
        }
        let progress = self.work.progress.entry(tile).or_default();
        *progress += dt;
        if *progress >= self.config.work.mine_seconds(self.map.ore(tile)) {
            self.dig_out(tile);
            settler.stop_job();
        }
    }

    fn dig_out(&mut self, tile: TilePos) {
        self.work.rocks.remove(&tile);
        self.work.progress.remove(&tile);
        let (item, count) = self.found_in(tile);
        let floor = Tile {
            kind: TileKind::Stone,
            height: PLAIN_HEIGHT,
        };
        self.map.set(tile, floor);
        self.map_changes.push(tile);
        // Выкопанная клетка может и открыть комнату, и пропустить в неё свет.
        self.structures.remove_rock(tile);
        self.collapse_roofs();
        self.structures_changed();
        self.sound(Sound::Crumble, tile_center(tile.0, tile.1));
        self.drop_items(tile, item, count);
    }

    /// Что и сколько выйдет из клетки скалы.
    fn found_in(&self, tile: TilePos) -> (Item, u32) {
        let work = &self.config.work;
        match self.map.ore(tile) {
            Some(ore) => (Item::Ore(ore), work.ore(ore).pieces),
            None => (Item::Stone, work.rock.stones),
        }
    }

    /// Задаёт примерку. Скалы под ней красит та же картинка, что и помеченные,
    /// поэтому её нужно обновить.
    pub fn set_plan(&mut self, plan: Option<Plan>) {
        let is_mining = |plan| matches!(plan, Some(Plan::Mine(_)));
        if plan != self.plan && (is_mining(plan) || is_mining(self.plan)) {
            self.has_cover_changes = true;
        }
        self.plan = plan;
    }

    /// Нужно ли заново загрузить `cover_mask`. О постройках сообщает
    /// `take_structure_changes`.
    pub fn take_cover_changes(&mut self) -> bool {
        std::mem::take(&mut self.has_cover_changes)
    }

    /// Клетки, которые выкопали с прошлого вызова.
    pub fn take_map_changes(&mut self) -> Vec<TilePos> {
        std::mem::take(&mut self.map_changes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::Structure;
    use crate::world::{map::Map, scene::Selection, settlers::SettlerId};

    /// Луг, а с клетки x = 64 начинается скала.
    fn cliff() -> Scene {
        let mut scene = Scene::empty(Map::from_fn(|x, _| {
            let (kind, height) = if x < 64 {
                (TileKind::Grass, PLAIN_HEIGHT)
            } else {
                (TileKind::Rock, 1.8)
            };
            Tile { kind, height }
        }));
        for number in 0..2 {
            let tile = (60, 60 + 2 * number as i32);
            scene
                .settlers
                .push(Settler::newcomer(number, tile, PLAIN_HEIGHT));
        }
        scene
    }

    #[test]
    fn tunnel_is_dug_from_the_edge_inwards() {
        let mut scene = cliff();
        let tunnel = Area::between((62, 60), (68, 61));
        assert_eq!(scene.execute(Plan::Mine(tunnel)), 10, "только скала");
        let mut dug = Vec::new();
        for _ in 0..200 * 20 {
            scene.update_settlers(0.05);
            dug.extend(scene.take_map_changes());
            for settler in &scene.settlers {
                assert!(!scene.is_rock(settler.tile()), "вошёл в скалу");
            }
        }
        assert_eq!(dug.len(), 10);
        assert!(dug[0].0 == 64 && dug[9].0 == 68, "с краю вглубь: {dug:?}");
        assert!(scene.work.rocks.is_empty() && scene.work.progress.is_empty());

        let stones = 10 * scene.config.work.rock.stones;
        assert_eq!(scene.piles().count(Item::Stone), stones);
        // Внутри можно ходить и строить.
        assert!(scene.walk_cost((67, 60), (68, 60)).is_some());
        assert!(scene.is_buildable((68, 61)));
        // Закрыли вход дверью и стеной: вышла комната в скале.
        scene.build_now(Plan::walls(Area::between((64, 60), (64, 60))).in_stone());
        scene.build_now(Plan::single(Structure::Door, (64, 61)));
        let room = scene.structures().room_at((67, 60)).expect("пещера");
        assert_eq!((room.tiles.len(), room.doors), (8, 1));
        assert!(!scene.is_buildable((69, 61)));
    }

    #[test]
    fn ore_is_dug_slower_and_gives_itself_instead_of_stone() {
        let mut scene = cliff();
        scene.map.place_ores(1);
        let is_edge = |&(x, z): &TilePos| x == 64 && scene.map.ore((x, z)).is_some();
        let edge = Area::between((64, 0), (64, 190));
        let tile = edge.tiles().find(is_edge).expect("руда у края");
        let ore = scene.map.ore(tile).unwrap();
        for settler in 0..2 {
            let place = (62, tile.1 + settler);
            scene.settlers[settler as usize] =
                Settler::newcomer(settler as usize, place, PLAIN_HEIGHT);
        }
        scene.execute(Plan::Mine(Area::between(tile, tile)));
        for _ in 0..40 * 20 {
            scene.update_settlers(0.05);
        }
        let config = &scene.config.work;
        assert!(config.mine_seconds(Some(ore)) >= config.mine_seconds(None));
        assert_eq!(scene.piles().count(Item::Ore(ore)), config.ore(ore).pieces);
        assert_eq!(scene.piles().count(Item::Stone), 0);
        assert_eq!(scene.map.ore(tile), None);
    }

    #[test]
    fn marks_can_be_removed() {
        let mut scene = cliff();
        let area = Area::between((64, 60), (65, 61));
        let is_marked = |scene: &Scene| scene.cover_mask().contains(&100);
        assert_eq!(scene.execute(Plan::Mine(area)), 4);
        assert!(is_marked(&scene) && scene.take_cover_changes());
        assert_eq!(scene.execute(Plan::Mine(area)), 4);
        assert!(!is_marked(&scene) && scene.take_cover_changes());
        for _ in 0..200 {
            scene.update_settlers(0.05);
        }
        assert!(scene.take_map_changes().is_empty());
    }

    #[test]
    fn player_sends_a_settler_to_a_rock() {
        let mut scene = cliff();
        scene.selection = Some(Selection::Settler(SettlerId(1)));
        assert_eq!(scene.order_selected((66, 60)), Some(false), "в глубине");
        assert_eq!(scene.order_selected((64, 58)), Some(true));
        assert_eq!(scene.settlers[1].job(), Some(Job::Mine((64, 58))));
        for _ in 0..30 * 20 {
            scene.update_settlers(0.05);
        }
        assert_eq!(scene.take_map_changes(), [(64, 58)]);
    }
}
