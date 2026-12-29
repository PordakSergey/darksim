//! Работа на грядках: вскопать, посеять и собрать.

use super::{Job, Others, SEARCH_LIMIT};
use crate::world::{
    area::TilePos, fields::Crop, items::Item, map::tile_center, scene::Scene, settlers::Settler,
};

/// На каком расстоянии от середины грядки удобно работать, метры.
const FIELD_REACH: f32 = 0.62;

impl Scene {
    /// Урожай не ждёт: сначала собрать созревшее, потом посеять на готовом и
    /// только потом копать новое.
    pub(super) fn find_farming_job(
        &self,
        settler: &Settler,
        others: &Others,
    ) -> Option<(Job, Vec<TilePos>)> {
        let nearest = |places: Vec<(TilePos, Job)>| {
            let free = places
                .into_iter()
                .filter(|&(_, job)| !others.has_taken(job));
            self.nearest(settler, free, |tile| {
                self.path_beside(settler, tile, SEARCH_LIMIT)
            })
        };
        let ripe = self.fields.with(Crop::Ripe);
        let empty = self.fields.with(Crop::Empty);
        let empty = empty.filter(|&tile| self.can_sow(tile));
        // Мёрзлую землю не вскопать.
        let wild = self.fields.untilled();
        let wild = wild.filter(|&tile| self.temperature_at(tile) > 0.0);
        nearest(ripe.map(|tile| (tile, Job::Harvest(tile))).collect())
            .or_else(|| nearest(empty.map(|tile| (tile, Job::Sow(tile))).collect()))
            .or_else(|| nearest(wild.map(|tile| (tile, Job::Till(tile))).collect()))
    }

    fn can_sow(&self, tile: TilePos) -> bool {
        self.temperature_at(tile) > self.config.farming.sow_above
    }

    pub(super) fn till_field(&mut self, settler: &mut Settler, tile: TilePos, dt: f32) {
        let is_wanted = matches!(self.fields.get(tile), Some(Crop::Untilled(_)));
        if !self.is_at_the_field(settler, tile, is_wanted, dt) {
            return;
        }
        // Сделанное не пропадает: копать можно бросить и продолжить потом.
        if self.till(tile, dt / self.config.farming.dig_seconds) {
            settler.stop_job();
        }
    }

    pub(super) fn sow(&mut self, settler: &mut Settler, tile: TilePos, dt: f32) {
        let seconds = self.config.farming.sow_seconds;
        if self.work_the_field(settler, tile, Crop::Empty, seconds, dt) {
            self.fields.set(tile, Crop::Growing(0.0));
            settler.stop_job();
        }
    }

    pub(super) fn harvest(&mut self, settler: &mut Settler, tile: TilePos, dt: f32) {
        let seconds = self.config.farming.harvest_seconds;
        if self.work_the_field(settler, tile, Crop::Ripe, seconds, dt) {
            self.fields.set(tile, Crop::Empty);
            // Остаётся в руках: следующим делом отнесёт на склад.
            settler.pick_up(Item::Turnips, self.config.farming.harvest);
            settler.stop_job();
        }
    }

    /// Подходит и работает. Возвращает `true`, когда закончил. `expected`: что
    /// должно быть на грядке, иначе делать тут уже нечего.
    fn work_the_field(
        &self,
        settler: &mut Settler,
        tile: TilePos,
        expected: Crop,
        seconds: f32,
        dt: f32,
    ) -> bool {
        let is_wanted = self.fields.get(tile) == Some(expected);
        self.is_at_the_field(settler, tile, is_wanted, dt) && settler.swing_time() >= seconds
    }

    /// Подходит к грядке и машет мотыгой. Возвращает `true`, когда уже
    /// работает. Если делать там больше нечего, бросает дело.
    fn is_at_the_field(
        &self,
        settler: &mut Settler,
        tile: TilePos,
        is_wanted: bool,
        dt: f32,
    ) -> bool {
        if settler.is_walking() {
            return false;
        }
        let is_near = settler.is_beside(tile) || settler.tile() == tile;
        if !is_wanted || !is_near {
            settler.stop_job();
            return false;
        }
        let center = tile_center(tile.0, tile.1);
        settler.swing_at(center, FIELD_REACH, dt, &self.config.settlers)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{
        Area, Plan,
        map::{Map, Tile, TileKind},
    };

    #[test]
    fn field_is_dug_sown_harvested_and_sown_again() {
        let grass = Tile {
            kind: TileKind::Grass,
            height: 0.3,
        };
        let mut scene = Scene::empty(Map::from_fn(|_, _| grass));
        for number in 0..2 {
            let tile = (60, 60 + 2 * number as i32);
            scene.settlers.push(Settler::newcomer(number, tile, 0.3));
        }
        let run = |scene: &mut Scene, seconds: u32| {
            for _ in 0..seconds * 20 {
                for settler in &mut scene.settlers {
                    settler.needs = Default::default(); // не отвлекаются
                }
                scene.update_settlers(0.05);
            }
        };
        scene.execute(Plan::Stock(Area::between((58, 64), (61, 65))));
        assert_eq!(
            scene.execute(Plan::Farm(Area::between((64, 60), (67, 61)))),
            8
        );
        run(&mut scene, 5);
        assert!(scene.fields.untilled().count() >= 6, "копают не сразу");
        run(&mut scene, 85);
        assert_eq!(scene.fields.untilled().count(), 0, "всё вскопали");
        assert_eq!(scene.fields.with(Crop::Empty).count(), 0, "всё засеяли");
        assert_eq!(scene.piles().count(Item::Turnips), 0);

        scene.grow_fields(scene.config.farming.grow_hours);
        run(&mut scene, 90);
        let harvest = 8 * scene.config.farming.harvest;
        assert_eq!(scene.piles().count(Item::Turnips), harvest);
        for tile in scene.piles().of(Item::Turnips) {
            assert!(scene.stockpile().contains(tile), "{tile:?}");
        }
        assert_eq!(scene.fields.with(Crop::Empty).count(), 0, "засеяли снова");
    }
}
