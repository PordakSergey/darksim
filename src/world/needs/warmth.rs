//! Тепло: замёрзший поселенец идёт к огню и стоит там, пока не согреется.

use crate::world::{
    area::{Area, TilePos},
    hearths::OPEN_FIRE_RADIUS,
    map::tile_center,
    scene::Scene,
    settlers::Settler,
    work::{Job, Others, SEARCH_LIMIT},
};

/// Достаточно согрелся, чтобы уйти от огня.
const WARM_ENOUGH: f32 = 0.95;
/// На столько градусов холоднее удобного рассчитан `freeze_hours`.
const FROST: f32 = 20.0;

impl Scene {
    pub(super) fn is_warm(&self, tile: TilePos) -> bool {
        self.felt_temperature(tile) >= self.config.warmth.comfortable
    }

    /// Мокрому холоднее, чем показывает градусник.
    fn felt_temperature(&self, tile: TilePos) -> f32 {
        let chill = if self.is_soaked(tile) {
            self.config.weather.rain.chill
        } else {
            0.0
        };
        self.temperature_at(tile) - chill
    }

    /// На сколько меняется тепло поселенца за игровой час.
    pub(super) fn warmth_change(&self, tile: TilePos) -> f32 {
        let config = &self.config.warmth;
        let difference = self.felt_temperature(tile) - config.comfortable;
        if difference >= 0.0 {
            1.0 / config.warm_hours
        } else {
            difference / FROST / config.freeze_hours
        }
    }

    /// Места у горящих очагов, где тепло и можно стоять или лечь.
    pub(super) fn warm_places(&self, others: &Others) -> Vec<TilePos> {
        let mut places = Vec::new();
        for (x, z) in self.hearths.tiles().filter(|&tile| self.is_burning(tile)) {
            let radius = OPEN_FIRE_RADIUS;
            let near = Area::between((x - radius, z - radius), (x + radius, z + radius));
            places.extend(near.tiles().filter(|&tile| {
                let is_taken = others.has_taken(Job::Warm(tile))
                    || others.has_taken(Job::Sleep(tile))
                    || others.stand_at(tile);
                !is_taken && self.is_flat(tile) && self.is_warm(tile)
            }));
        }
        places
    }

    /// Замёрзшему находит место у огня.
    pub(super) fn find_warmth(
        &self,
        settler: &Settler,
        others: &Others,
    ) -> Option<(Job, Vec<TilePos>)> {
        if !settler.needs.is_cold(&self.config) {
            return None;
        }
        let places = self.warm_places(others).into_iter();
        let (tile, path) = self.nearest(settler, places.map(|tile| (tile, tile)), |tile| {
            self.path_to(settler, tile, SEARCH_LIMIT)
        })?;
        Some((Job::Warm(tile), path))
    }

    pub(in crate::world) fn warm_up(&self, settler: &mut Settler, tile: TilePos, dt: f32) {
        if settler.is_walking() {
            return;
        }
        let is_done = settler.needs.warmth >= WARM_ENOUGH;
        // Огонь мог погаснуть, пока шёл или грелся.
        if is_done || !self.is_warm(settler.tile()) || settler.tile() != tile {
            settler.stop_job();
            return;
        }
        let fires = self.hearths.tiles().filter(|&tile| self.is_burning(tile));
        let distance = |fire: &TilePos| (fire.0 - tile.0).pow(2) + (fire.1 - tile.1).pow(2);
        if let Some((x, z)) = fires.min_by_key(distance) {
            settler.face(tile_center(x, z), dt);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{
        Plan, Structure, construction::winter_meadow, items::Item, settlers::Activity,
    };

    fn run(scene: &mut Scene, seconds: u32, mut watch: impl FnMut(&Scene)) {
        for _ in 0..seconds * 20 {
            scene.update_settlers(0.05);
            watch(scene);
        }
    }

    #[test]
    fn settler_feeds_the_fire_and_warms_up() {
        let mut scene = winter_meadow();
        scene.settlers.push(Settler::new("Проба", (60, 60), 0.3));
        scene.settlers[0].needs.food = 1.0;
        scene.settlers[0].needs.warmth = 0.3;
        scene.build_now(Plan::single(Structure::Hearth, (66, 60)));
        scene.drop_items((56, 60), Item::Logs, 12);

        let mut has_warmed = false;
        run(&mut scene, 60, |scene| {
            has_warmed |= scene.settlers[0].activity() == Activity::Warming;
        });
        assert!(has_warmed);
        assert!(scene.hearths.fuel((66, 60)) > 3.0);
        assert!(scene.settlers[0].needs.warmth > 0.6);
        assert_eq!(scene.piles().count(Item::Logs), 4, "лишнего не взял");
    }

    #[test]
    fn without_fire_he_freezes_but_does_not_die() {
        let mut scene = winter_meadow();
        scene.settlers.push(Settler::new("Проба", (60, 60), 0.3));
        scene.settlers[0].needs.food = 1.0;
        run(&mut scene, 120, |_| {});
        let settler = &scene.settlers[0];
        assert_eq!(settler.needs.warmth, 0.0);
        assert!(settler.vigor < 1.0);
    }

    /// Спит у огня, а не в холодной кровати, и не просыпается замёрзшим.
    #[test]
    fn sleeps_where_it_is_warm() {
        let mut scene = winter_meadow();
        scene.settlers.push(Settler::new("Проба", (60, 60), 0.3));
        scene.settlers[0].needs.food = 1.0;
        scene.settlers[0].needs.rest = 0.05;
        scene.build_now(Plan::single(Structure::Bed, (61, 60)));
        scene.build_now(Plan::single(Structure::Hearth, (66, 60)));
        scene.hearths.refuel((66, 60), 8);
        run(&mut scene, 60, |_| {});
        let settler = &scene.settlers[0];
        assert_eq!(settler.activity(), Activity::Sleeping);
        assert!(scene.is_warm(settler.tile()), "{:?}", settler.tile());
        assert!(settler.needs.warmth > 0.9);
    }
}
