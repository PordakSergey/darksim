//! Сон: когда ложиться, где и когда вставать.

use crate::world::{
    area::{Area, TilePos},
    scene::Scene,
    settlers::{Settler, SleepingPlace},
    structures::Structure,
    work::{Job, Others, SEARCH_PAUSE},
};

use super::share;

/// Как далеко ищет ровное место, если спать придётся на земле, клетки.
const GROUND_SEARCH: i32 = 3;

impl Scene {
    fn is_night(&self) -> bool {
        let sleep = &self.config.sleep;
        self.time.is_between(sleep.night_start, sleep.night_end)
    }

    /// Уставшему находит кровать, а если её нет, место на земле.
    pub(super) fn find_sleep(
        &self,
        settler: &Settler,
        others: &Others,
    ) -> Option<(Job, Vec<TilePos>)> {
        let needs = &settler.needs;
        let is_sleepy = needs.rest < share(self.config.sleep.sleepy_below) && self.is_night();
        if !is_sleepy && !needs.is_exhausted(&self.config) {
            return None;
        }
        let path = |tile| self.path_to(settler, tile, self.search_limit());
        let is_free = |tile| !others.has_taken(Job::Sleep(tile));

        let structures = self.structures().iter();
        let beds =
            structures.filter(|&(tile, what)| what.structure == Structure::Bed && is_free(tile));
        let beds: Vec<TilePos> = beds.map(|(tile, _)| tile).collect();
        let nearest = |tiles: Vec<TilePos>| {
            self.nearest(settler, tiles.into_iter().map(|tile| (tile, tile)), path)
        };
        // В мороз тепло важнее кровати: сначала тёплая кровать, потом земля у
        // огня, и только потом холодная.
        let warm = beds.iter().copied().filter(|&tile| self.is_warm(tile));
        let place = nearest(warm.collect())
            .or_else(|| nearest(self.warm_places(others)))
            .or_else(|| nearest(beds));
        let (tile, path) = place.or_else(|| {
            let (x, z) = settler.tile();
            let near = Area::between(
                (x - GROUND_SEARCH, z - GROUND_SEARCH),
                (x + GROUND_SEARCH, z + GROUND_SEARCH),
            );
            let places = near
                .tiles()
                .filter(|&tile| self.is_flat(tile) && is_free(tile));
            nearest(places.collect())
        })?;
        Some((Job::Sleep(tile), to_the_middle(tile, path)))
    }

    /// Можно ли лечь прямо здесь: ничего не мешает и не построят поверх.
    pub(super) fn is_flat(&self, tile: TilePos) -> bool {
        self.walk_cost(tile, tile).is_some()
            && !self.is_over_water(tile)
            && !self.work.has_tree(tile)
            && self.piles().get(tile).is_none()
            && !self.stockpile().contains(tile)
            && self.fields.get(tile).is_none()
            && self.bushes.get(tile).is_none()
            && self.structures().standing(tile).is_none()
            && self.blueprints().standing(tile).is_none()
    }

    /// Приказ игрока лечь в эту кровать.
    pub(in crate::world) fn assign_bed(&self, settler: &mut Settler, tile: TilePos) -> bool {
        let Some(path) = self.path_to(settler, tile, usize::MAX) else {
            return false;
        };
        settler.start_job(Job::Sleep(tile), to_the_middle(tile, path));
        true
    }

    pub(in crate::world) fn sleep(
        &self,
        settler: &mut Settler,
        tile: TilePos,
        others: &Others,
        dt: f32,
    ) {
        if settler.is_walking() {
            return;
        }
        let has_slept = settler.needs.rest >= 1.0 && !self.is_night();
        // Дорогу могли перекрыть: тогда до кровати он не дошёл.
        if has_slept || settler.tile() != tile {
            settler.stop_job();
            return;
        }
        // Замёрз во сне: встаёт и идёт к огню. Ищет не каждый кадр, это дорого.
        if settler.needs.is_cold(&self.config) && settler.is_ready_for_job(dt) {
            if let Some((job, path)) = self.find_warmth(settler, others) {
                settler.start_job(job, path);
                return;
            }
            settler.postpone_job_search(SEARCH_PAUSE);
        }
        // Кровать могли снести прямо под спящим: досыпает на земле.
        settler.lie_down(SleepingPlace {
            is_bed: self.structures().standing(tile) == Some(Structure::Bed),
            facing: self.structures().bed_facing(tile),
        });
    }
}

/// Лечь нужно ровно посередине клетки, даже если он уже в ней стоит.
fn to_the_middle(tile: TilePos, mut path: Vec<TilePos>) -> Vec<TilePos> {
    if path.is_empty() {
        path.push(tile);
    }
    path
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{
        Plan,
        map::{Map, Tile, TileKind},
        settlers::Activity,
        time::DayTime,
    };

    fn meadow(hour: f32) -> Scene {
        let tile = Tile {
            kind: TileKind::Grass,
            height: 0.3,
        };
        let mut scene = Scene::empty(Map::from_fn(|_, _| tile));
        scene.settlers.push(Settler::new("Проба", (60, 60), 0.3));
        scene.settlers[0].needs.food = 1.0;
        scene.time = DayTime::new(hour);
        scene
    }

    /// Прокручивает мир вместе с часами. Возвращает, сколько часов спал.
    fn live(scene: &mut Scene, hours: f32) -> f32 {
        const STEP: f32 = 0.05;
        let day = scene.config.time.day_seconds;
        let step_hours = scene.game_hours(STEP);
        let mut slept = 0.0;
        for _ in 0..(hours / step_hours) as u32 {
            scene.time.advance(STEP, day);
            scene.update_settlers(STEP);
            if scene.settlers[0].activity() == Activity::Sleeping {
                slept += step_hours;
            }
        }
        slept
    }

    #[test]
    fn sleeps_at_night_in_the_bed() {
        let mut scene = meadow(20.0);
        scene.settlers[0].needs.rest = 0.5;
        scene.build_now(Plan::single(Structure::Bed, (66, 60)));
        live(&mut scene, 0.9);
        assert_ne!(scene.settlers[0].activity(), Activity::Sleeping, "ещё рано");
        live(&mut scene, 3.0);
        let settler = &scene.settlers[0];
        assert_eq!(settler.activity(), Activity::Sleeping);
        assert_eq!(settler.tile(), (66, 60));
        assert!(settler.sleeping_place().unwrap().is_bed);

        let slept = live(&mut scene, 9.0);
        assert!((5.5..6.7).contains(&slept), "до шести утра: {slept}");
        assert!(scene.settlers[0].needs.rest > 0.8);
    }

    #[test]
    fn without_a_bed_he_sleeps_on_the_ground_and_longer() {
        let sleep = |has_bed| {
            let mut scene = meadow(22.0);
            scene.settlers[0].needs.rest = 0.3;
            if has_bed {
                scene.build_now(Plan::single(Structure::Bed, (62, 60)));
            }
            live(&mut scene, 20.0)
        };
        let (bed, ground) = (sleep(true), sleep(false));
        assert!(ground > bed + 3.0, "{ground} и {bed}");
    }

    #[test]
    fn exhausted_falls_asleep_even_by_day() {
        let mut scene = meadow(12.0);
        scene.settlers[0].needs.rest = 0.05;
        live(&mut scene, 1.0);
        assert_eq!(scene.settlers[0].activity(), Activity::Sleeping);
        assert!(!scene.settlers[0].sleeping_place().unwrap().is_bed);
    }

    #[test]
    fn order_wakes_him_up() {
        use crate::world::scene::Selection;
        use crate::world::settlers::SettlerId;

        let mut scene = meadow(23.0);
        scene.settlers[0].needs.rest = 0.4;
        live(&mut scene, 0.5);
        assert_eq!(scene.settlers[0].activity(), Activity::Sleeping);
        scene.selection = Some(Selection::Settler(SettlerId(0)));
        assert_eq!(scene.order_selected((66, 60)), Some(true));
        assert!(scene.settlers[0].sleeping_place().is_none());
        live(&mut scene, 0.3);
        assert_eq!(scene.settlers[0].tile(), (66, 60));
        live(&mut scene, 3.0);
        assert_eq!(
            scene.settlers[0].activity(),
            Activity::Sleeping,
            "лёг снова"
        );
    }

    #[test]
    fn everyone_gets_their_own_bed() {
        let mut scene = meadow(22.0);
        scene.settlers.push(Settler::new("Второй", (61, 62), 0.3));
        scene.settlers.push(Settler::new("Третий", (62, 59), 0.3));
        for settler in &mut scene.settlers {
            settler.needs.rest = 0.4;
        }
        scene.build_now(Plan::single(Structure::Bed, (65, 60)));
        scene.build_now(Plan::single(Structure::Bed, (67, 60)));
        live(&mut scene, 1.0);
        let mut places: Vec<_> = scene.settlers.iter().map(Settler::tile).collect();
        places.sort();
        places.dedup();
        assert_eq!(places.len(), 3, "по одному в клетке");
        let in_bed = |settler: &&Settler| settler.sleeping_place().is_some_and(|p| p.is_bed);
        assert_eq!(scene.settlers.iter().filter(in_bed).count(), 2);
        assert!(scene.settlers.iter().all(|s| s.sleeping_place().is_some()));
    }

    /// Ягод на обычной карте хватает всем поселенцам на неделю.
    #[test]
    fn settlers_survive_a_week_on_berries() {
        for seed in 1..4 {
            let mut scene = Scene::generate(seed, Default::default(), Default::default());
            assert_eq!(scene.settlers.len(), scene.config.settlers.count);
            for day in 1..=7 {
                live(&mut scene, 24.0);
                for settler in &scene.settlers {
                    let needs = settler.needs;
                    assert!(!needs.is_starving(), "карта {seed}, день {day}: {needs:?}");
                }
            }
        }
    }
}
