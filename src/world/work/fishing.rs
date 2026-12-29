//! Рыбалка в размеченной зоне.

use super::{Job, Others, SEARCH_LIMIT};
use crate::world::{
    area::TilePos, items::Item, map::tile_center, scene::Scene, settlers::Settler, sounds::Sound,
};

/// С какого расстояния до середины клетки ловят, метры: до неё достаёт удочка.
const ROD_REACH: f32 = 1.25;
/// Не дальше стольких клеток переходит на новое место, не относя улов.
const NEAR: usize = 8;

impl Scene {
    pub(super) fn fish(&mut self, settler: &mut Settler, tile: TilePos, others: &Others, dt: f32) {
        if settler.is_walking() {
            return;
        }
        // Зону могли убрать, а мост под ногами разобрать.
        let is_wanted = self.fishery.contains(tile) && self.fishery.has_fish(tile);
        if !is_wanted || !self.is_fishable(tile) || !settler.is_beside(tile) {
            settler.stop_job();
            return;
        }
        let water = tile_center(tile.0, tile.1);
        let has_cast = settler.is_swinging();
        settler.swing_at(water, ROD_REACH, dt, &self.config.settlers);
        if !has_cast && settler.is_swinging() {
            self.sound(Sound::Splash, water);
        }
        let config = self.config.fishing.clone();
        if settler.swing_time() < config.catch_seconds {
            return;
        }
        self.sound(Sound::Splash, water);
        self.fishery.catch(tile, config.return_hours);
        settler.pick_up(Item::Fish, config.catch);
        settler.stop_job();
        // С каждой рыбой на склад не бегает: ловит рядом, пока не наберёт.
        if settler.carried(Item::Fish) < config.basket.min(self.carry_limit(settler)) {
            let spots = self.fishing_spots().map(|tile| (tile, tile));
            let free = spots.filter(|&(tile, _)| !others.has_taken(Job::Fish(tile)));
            let next = self.nearest(settler, free, |tile| {
                self.path_beside(settler, tile, SEARCH_LIMIT)
            });
            if let Some((tile, path)) = next.filter(|(_, path)| path.len() <= NEAR) {
                settler.start_job(Job::Fish(tile), path);
            }
        }
    }

    pub(super) fn fishing_places(&self) -> impl Iterator<Item = (TilePos, Job)> {
        self.fishing_spots().map(|tile| (tile, Job::Fish(tile)))
    }

    /// Приказ игрока порыбачить здесь. `None`, если тут не ловят или рыба ещё
    /// не вернулась.
    pub(in crate::world) fn assign_fishing(
        &mut self,
        settler: &mut Settler,
        tile: TilePos,
    ) -> Option<bool> {
        if !self.is_fishable(tile) || !self.fishery.has_fish(tile) {
            return None;
        }
        let Some(path) = self.path_beside(settler, tile, usize::MAX) else {
            return Some(false);
        };
        // Рыбу класть некуда, если руки заняты другим.
        if let Some(cargo) = settler.cargo().filter(|cargo| cargo.item != Item::Fish) {
            self.drop_items(settler.tile(), cargo.item, cargo.count);
            settler.put_down(cargo.count);
        }
        self.fishery.add(tile);
        settler.start_job(Job::Fish(tile), path);
        Some(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{
        Activity, Area, Plan, Season, Structure,
        map::{Map, Tile, TileKind},
        time::DayTime,
    };

    /// Луг, река при x от 63 до 65, поселенец в (60, 60).
    fn river() -> Scene {
        let mut scene = Scene::empty(Map::from_fn(|x, _| {
            let (kind, height) = match x {
                63..66 => (TileKind::River, 0.0),
                _ => (TileKind::Grass, 0.3),
            };
            Tile { kind, height }
        }));
        scene.settlers.push(Settler::new("Проба", (60, 60), 0.3));
        scene
    }

    fn run(scene: &mut Scene, seconds: u32) {
        for _ in 0..seconds * 20 {
            for settler in &mut scene.settlers {
                settler.needs = Default::default(); // не отвлекается
            }
            scene.update_settlers(0.05);
        }
    }

    #[test]
    fn fish_is_caught_from_the_bank_and_stored() {
        let mut scene = river();
        let area = Area::between((61, 58), (67, 61));
        // Середина реки далека от обоих берегов.
        assert_eq!(scene.execute(Plan::Fish(area)), 8);
        scene.execute(Plan::Stock(Area::between((58, 60), (59, 61))));
        run(&mut scene, 8);
        assert_eq!(scene.settlers[0].activity(), Activity::Fishing);
        run(&mut scene, 112);
        // До дальнего берега не дойти, а на этом по улову с клетки.
        assert_eq!(scene.piles().count(Item::Fish), 4);
        for tile in scene.piles().of(Item::Fish) {
            assert!(scene.stockpile().contains(tile), "{tile:?}");
        }
        assert!(scene.fishery().returns_in((63, 60)) > 0.0);
        // Повторная разметка рыбу не возвращает.
        assert_eq!(scene.execute(Plan::Fish(area)), 8);
        assert_eq!(scene.execute(Plan::Fish(area)), 8);
        assert!(!scene.fishery().has_fish((63, 60)));
        scene.fishery.wait(1000.0);
        run(&mut scene, 100);
        assert_eq!(scene.piles().count(Item::Fish), 8);
    }

    #[test]
    fn bridge_opens_the_middle_of_the_river() {
        let mut scene = river();
        let middle = Area::between((64, 61), (64, 61));
        assert_eq!(scene.execute(Plan::Fish(middle)), 0, "не дотянуться");
        let bridge = Area::between((63, 60), (65, 60));
        scene.build_now(Plan::build(Structure::Bridge, bridge));
        assert_eq!(scene.execute(Plan::Fish(middle)), 1);
        run(&mut scene, 40);
        assert_eq!(scene.piles().count(Item::Fish), 1);
        // На самом мосту рыбу не оставят.
        let place = scene.piles().of(Item::Fish).next().unwrap();
        assert!(!(63..66).contains(&place.0));
    }

    #[test]
    fn player_can_send_someone_fishing() {
        let mut scene = river();
        scene.select_next_settler();
        assert_eq!(scene.order_selected((63, 57)), Some(true));
        assert!(scene.fishery().contains((63, 57)));
        run(&mut scene, 40);
        assert_eq!(scene.piles().count(Item::Fish), 1);
        assert_eq!(scene.order_selected((63, 57)), Some(false), "пусто");
    }

    /// Зима без единой ягоды: четверо кормятся одной рыбой.
    #[test]
    fn fish_feeds_the_settlers_through_the_winter() {
        let mut scene = river();
        let mut config = crate::config::Config::default();
        config.seasons.start_season = Season::Winter;
        scene.config = config.into();
        scene.time = DayTime::new(9.0);
        scene.settlers.clear();
        for number in 0..4 {
            let tile = (58, 56 + 2 * number as i32);
            scene.settlers.push(Settler::newcomer(number, tile, 0.3));
        }
        let area = Area::between((63, 40), (63, 79));
        assert_eq!(scene.execute(Plan::Fish(area)), 40);
        scene.execute(Plan::Stock(Area::between((57, 58), (59, 61))));
        for day in 1..=3 {
            for _ in 0..3000 {
                scene.time.advance(0.1, scene.config.time.day_seconds);
                scene.update_settlers(0.1);
            }
            for settler in &scene.settlers {
                let needs = settler.needs;
                assert!(!needs.is_starving(), "день {day}: {needs:?}");
            }
        }
    }
}
