//! Сбор ягод впрок с помеченных кустов.

use super::Job;
use crate::world::{
    area::TilePos, items::Item, map::tile_center, needs::PICK_REACH, scene::Scene,
    settlers::Settler,
};

impl Scene {
    pub(super) fn gather(&mut self, settler: &mut Settler, tile: TilePos, dt: f32) {
        if settler.is_walking() {
            return;
        }
        // Пометку могли снять, ягоды съесть, а дорогу перекрыть.
        let is_wanted = self.bushes.to_gather().any(|bush| bush == tile);
        let is_near = settler.is_beside(tile) || settler.tile() == tile;
        if !is_wanted || !is_near {
            settler.stop_job();
            return;
        }
        let bush = tile_center(tile.0, tile.1);
        settler.swing_at(bush, PICK_REACH, dt, &self.config.settlers);
        let berries = &self.config.hunger.berries;
        if settler.swing_time() >= berries.gather_seconds {
            self.bushes.pick(tile, berries.regrow_hours);
            // Остаются в руках: следующим делом отнесёт их на склад, а если
            // его нет, положит здесь.
            settler.pick_up(Item::Berries, berries.bush_yield);
            settler.stop_job();
        }
    }

    /// Помеченные кусты со спелыми ягодами.
    pub(super) fn gathering_places(&self) -> impl Iterator<Item = (TilePos, Job)> {
        let bushes = self.bushes.to_gather();
        bushes.map(|tile| (tile, Job::Gather(tile)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{
        Area, Plan,
        bushes::Bushes,
        map::{Map, Tile, TileKind},
    };

    #[test]
    fn berries_are_gathered_again_and_again() {
        let tile = Tile {
            kind: TileKind::Grass,
            height: 0.3,
        };
        let mut scene = Scene::empty(Map::from_fn(|_, _| tile));
        scene.bushes = Bushes::plant(&scene.map, 1, 6.0);
        scene.settlers.push(Settler::new("Проба", (60, 60), 0.3));
        let run = |scene: &mut Scene, seconds: u32| {
            for _ in 0..seconds * 20 {
                scene.settlers[0].needs = Default::default(); // не отвлекается
                scene.update_settlers(0.05);
            }
        };

        let area = Area::between((55, 55), (65, 65));
        let bushes = scene.execute(Plan::Gather(area)) as u32;
        assert!(bushes > 1);
        scene.execute(Plan::Stock(Area::between((66, 60), (69, 61))));
        run(&mut scene, 60);
        let harvest = bushes * scene.config.hunger.berries.bush_yield;
        assert_eq!(scene.piles().count(Item::Berries), harvest);
        for tile in scene.piles().of(Item::Berries) {
            assert!(scene.stockpile().contains(tile), "{tile:?}");
        }

        // Отросли: пометка осталась, поэтому собирает снова.
        scene.bushes.grow(1000.0);
        run(&mut scene, 60);
        assert_eq!(scene.piles().count(Item::Berries), 2 * harvest);

        // Пометку сняли: больше не трогает.
        assert_eq!(scene.execute(Plan::Gather(area)) as u32, bushes);
        scene.bushes.grow(1000.0);
        run(&mut scene, 30);
        assert_eq!(scene.piles().count(Item::Berries), 2 * harvest);
    }
}
