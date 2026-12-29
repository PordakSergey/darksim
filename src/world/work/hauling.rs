//! Переноска на склад всего, что лежит где попало.

use super::{Job, Others, SEARCH_LIMIT};
use crate::world::{area::TilePos, items::Item, scene::Scene, settlers::Settler, sounds::Sound};

impl Scene {
    /// Находит кучу, которую есть куда унести.
    pub(super) fn find_hauling_job(
        &self,
        settler: &Settler,
        others: &Others,
    ) -> Option<(Job, Vec<TilePos>)> {
        let has_place = |item: &Item| self.free_stock(*item, others).next().is_some();
        let fitting: Vec<Item> = Item::ALL.into_iter().filter(has_place).collect();
        let piles = self.piles().iter().filter(|&(tile, pile)| {
            let is_taken = others.has_taken(Job::Haul(tile))
                || others.has_taken(Job::Fetch(tile))
                || others.has_taken(Job::Eat(tile));
            fitting.contains(&pile.item) && !self.stockpile().contains(tile) && !is_taken
        });
        let piles = piles.map(|(tile, pile)| (tile, (tile, pile.item)));
        let ((tile, item), path) = self.nearest(settler, piles, |tile| {
            self.path_to(settler, tile, SEARCH_LIMIT)
        })?;
        // Склад может быть за водой: тогда незачем и поднимать.
        self.find_storing_job(settler, item, others)?;
        Some((Job::Haul(tile), path))
    }

    /// Находит, куда положить то, что уже в руках.
    pub(super) fn find_storing_job(
        &self,
        settler: &Settler,
        item: Item,
        others: &Others,
    ) -> Option<(Job, Vec<TilePos>)> {
        // Сначала дополняем начатые кучи, иначе склад заняли бы огрызки.
        let find = |is_started: bool| {
            let tiles = self.free_stock(item, others);
            let tiles = tiles.filter(|&tile| self.piles().get(tile).is_some() == is_started);
            self.nearest(settler, tiles.map(|tile| (tile, tile)), |tile| {
                self.path_to(settler, tile, SEARCH_LIMIT)
            })
        };
        let (tile, path) = find(true).or_else(|| find(false))?;
        Some((Job::Store(tile), path))
    }

    /// Клетки склада, где есть место и куда никто другой не несёт.
    fn free_stock(&self, item: Item, others: &Others) -> impl Iterator<Item = TilePos> {
        self.stockpile().tiles().filter(move |&tile| {
            self.stock_space(tile, item) > 0 && !others.has_taken(Job::Store(tile))
        })
    }

    /// Поднимает кучу, чтобы унести на склад.
    pub(super) fn haul(&mut self, settler: &mut Settler, tile: TilePos) {
        if settler.is_walking() {
            return;
        }
        if settler.tile() == tile
            && let Some(pile) = self.piles.get(tile)
        {
            let tiles = self.stockpile().tiles();
            let space: u32 = tiles.map(|tile| self.stock_space(tile, pile.item)).sum();
            let wanted = space.min(self.config.work.carry_limit);
            settler.pick_up(pile.item, self.piles.take(tile, pile.item, wanted));
        }
        settler.stop_job();
    }

    pub(super) fn store(&mut self, settler: &mut Settler, tile: TilePos) {
        if settler.is_walking() {
            return;
        }
        if settler.tile() == tile
            && let Some(cargo) = settler.cargo()
        {
            let stored = self.put_in_stock(tile, cargo.item, cargo.count);
            settler.put_down(stored);
            if stored > 0 {
                self.sound(Sound::PutDown(cargo.item), settler.place());
            }
        }
        settler.stop_job();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{
        Area, Plan,
        map::{Map, Tile, TileKind},
        structures::Structure,
    };

    fn meadow() -> Scene {
        let tile = Tile {
            kind: TileKind::Grass,
            height: 0.3,
        };
        let mut scene = Scene::empty(Map::from_fn(|_, _| tile));
        for number in 0..3 {
            let tile = (60, 60 + 2 * number as i32);
            scene.settlers.push(Settler::newcomer(number, tile, 0.3));
        }
        scene
    }

    fn run(scene: &mut Scene, seconds: u32) {
        for _ in 0..seconds * 20 {
            scene.update_settlers(0.05);
        }
    }

    fn total(scene: &Scene, item: Item) -> u32 {
        let carried = scene.settlers.iter().map(|settler| settler.carried(item));
        scene.piles().count(item) + carried.sum::<u32>()
    }

    #[test]
    fn everything_is_carried_to_the_stockpile() {
        let mut scene = meadow();
        for x in 50..56 {
            scene.drop_items((x, 55), Item::Logs, 5);
            scene.drop_items((x, 66), Item::Berries, 4);
        }
        assert_eq!(
            scene.execute(Plan::Stock(Area::between((65, 60), (67, 61)))),
            6
        );
        run(&mut scene, 100);
        assert_eq!(
            (total(&scene, Item::Logs), total(&scene, Item::Berries)),
            (30, 24)
        );
        for (tile, pile) in scene.piles().iter() {
            assert!(scene.stockpile().contains(tile), "{tile:?} {pile:?}");
            assert!(pile.count <= scene.config.work.stack_limit);
        }
        assert!(scene.settlers.iter().all(|settler| settler.job().is_none()));
    }

    /// Склад полон: лишнее лежит спокойно, никто не носит его туда-сюда.
    #[test]
    fn full_stockpile_is_left_alone() {
        let mut scene = meadow();
        for x in 50..55 {
            scene.drop_items((x, 60), Item::Logs, 7);
        }
        scene.execute(Plan::Stock(Area::between((64, 60), (64, 60))));
        run(&mut scene, 90);
        assert_eq!(scene.piles().get((64, 60)).unwrap().count, 12);
        assert_eq!(total(&scene, Item::Logs), 35);
        for _ in 0..200 {
            scene.update_settlers(0.05);
            assert!(scene.settlers.iter().all(|settler| settler.job().is_none()));
        }
    }

    #[test]
    fn builders_take_wood_from_the_stockpile() {
        let mut scene = meadow();
        scene.execute(Plan::Stock(Area::between((64, 60), (65, 60))));
        scene.drop_items((64, 60), Item::Logs, 10);
        scene.execute(Plan::walls(Area::between((70, 60), (72, 60))));
        run(&mut scene, 60);
        assert_eq!(scene.structures().standing((71, 60)), Some(Structure::Wall));
        assert_eq!(scene.piles().count(Item::Logs), 4);
    }

    #[test]
    fn zone_is_toggled_and_gives_way_to_walls() {
        let mut scene = meadow();
        let area = Area::between((64, 60), (66, 61));
        assert_eq!(scene.execute(Plan::Stock(area)), 6);
        let wider = Area::between((64, 60), (67, 61));
        assert_eq!(scene.execute(Plan::Stock(wider)), 2, "только новые");
        assert_eq!(scene.execute(Plan::Stock(area)), 6, "сняли");
        assert_eq!(scene.stockpile().tiles().count(), 2);

        scene.drop_items((67, 60), Item::Berries, 3);
        scene.build_now(Plan::walls(Area::between((67, 60), (67, 60))));
        assert!(!scene.stockpile().contains((67, 60)));
        assert_eq!(scene.piles().get((67, 60)), None);
        assert_eq!(scene.piles().count(Item::Berries), 3, "сдвинулись");
        assert_eq!(
            scene.execute(Plan::Stock(Area::between((67, 60), (67, 60)))),
            0
        );
    }
}
