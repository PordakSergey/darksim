//! Еда: найти ягоды на кусте или запасы на складе и съесть.

use crate::world::{
    area::TilePos,
    map::tile_center,
    scene::Scene,
    settlers::Settler,
    work::{Job, Others, SEARCH_LIMIT},
};

use super::share;

/// На каком расстоянии от середины куста удобно рвать ягоды, метры.
pub const PICK_REACH: f32 = 0.52;

impl Scene {
    /// Голодному находит ближайшую еду: на кусте или в запасах.
    pub(super) fn find_meal(
        &self,
        settler: &Settler,
        others: &Others,
    ) -> Option<(Job, Vec<TilePos>)> {
        if !settler.needs.is_hungry(&self.config) {
            return None;
        }
        let picked = self.piles().iter();
        let picked = picked.filter(|(_, pile)| pile.item.food_percent(&self.config).is_some());
        let picked = picked.map(|(tile, _)| tile);
        let food = self.bushes.ripe().chain(picked).map(|tile| (tile, tile));
        let free = food.filter(|&(tile, _)| {
            !others.has_taken(Job::Eat(tile)) && !others.has_taken(Job::Gather(tile))
        });
        let (tile, path) = self.nearest(settler, free, |tile| {
            self.path_beside(settler, tile, SEARCH_LIMIT)
        })?;
        Some((Job::Eat(tile), path))
    }

    /// Приказ игрока поесть с этого куста.
    pub(in crate::world) fn assign_meal(&self, settler: &mut Settler, tile: TilePos) -> bool {
        let Some(path) = self.path_beside(settler, tile, usize::MAX) else {
            return false;
        };
        settler.start_job(Job::Eat(tile), path);
        true
    }

    pub(in crate::world) fn eat(&mut self, settler: &mut Settler, tile: TilePos, dt: f32) {
        if settler.is_walking() {
            return;
        }
        // Пока шёл, ягоды могли съесть, а дорогу перекрыть.
        let is_ripe = self.bushes.get(tile).is_some_and(|bush| bush.is_ripe());
        let picked = self.piles.get(tile).map(|pile| pile.item);
        let picked = picked.and_then(|item| Some((item, item.food_percent(&self.config)?)));
        let is_near = settler.is_beside(tile) || settler.tile() == tile;
        if !(is_ripe || picked.is_some()) || !is_near {
            settler.stop_job();
            return;
        }
        let bush = tile_center(tile.0, tile.1);
        settler.swing_at(bush, PICK_REACH, dt, &self.config.settlers);
        let berries = &self.config.hunger.berries;
        if settler.swing_time() >= berries.eat_seconds {
            // Из запасов берёт, сколько нужно, а куст объедает целиком.
            let eaten = if let Some((item, percent)) = picked {
                let wanted = ((1.0 - settler.needs.food) / share(percent)).ceil() as u32;
                self.piles.take(tile, item, wanted) as f32 * share(percent)
            } else {
                self.bushes.pick(tile, berries.regrow_hours);
                berries.bush_yield as f32 * share(berries.food_percent)
            };
            let food = settler.needs.food + eaten;
            settler.needs.food = food.min(1.0);
            settler.stop_job();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{
        bushes::Bushes,
        items::Item,
        map::{Map, Tile, TileKind},
        settlers::Activity,
    };

    /// Луг с редкими кустами, поселенец посередине.
    fn meadow() -> Scene {
        let tile = Tile {
            kind: TileKind::Grass,
            height: 0.3,
        };
        let mut scene = Scene::empty(Map::from_fn(|_, _| tile));
        scene.bushes = Bushes::plant(&scene.map, 1, 1.0);
        scene.settlers.push(Settler::new("Проба", (60, 60), 0.3));
        scene
    }

    #[test]
    fn hungry_settler_finds_berries_and_eats_them() {
        let mut scene = meadow();
        let ripe = scene.bushes.ripe().count();
        scene.settlers[0].needs.food = 0.35;
        let mut has_eaten = false;
        for _ in 0..40 * 20 {
            scene.update_settlers(0.05);
            has_eaten |= scene.settlers[0].activity() == Activity::Eating;
        }
        assert!(has_eaten);
        assert!(scene.settlers[0].needs.food > 0.7);
        assert_eq!(scene.bushes.ripe().count(), ripe - 1, "лишнего не съел");
    }

    #[test]
    fn without_berries_he_starves_but_keeps_going() {
        let mut scene = meadow();
        scene.bushes = Bushes::default();
        scene.settlers[0].needs.food = 0.001;
        for _ in 0..20 {
            scene.update_settlers(0.05);
        }
        let settler = &scene.settlers[0];
        assert!(settler.needs.is_starving());
        assert!(settler.vigor < 1.0);
        assert_eq!(settler.job(), None);
    }

    #[test]
    fn eats_from_the_stock_only_as_much_as_needed() {
        let mut scene = meadow();
        scene.bushes = Bushes::default();
        scene.drop_items((64, 60), Item::Berries, 10);
        scene.settlers[0].needs.food = 0.35;
        for _ in 0..20 * 20 {
            scene.update_settlers(0.05);
        }
        assert!(scene.settlers[0].needs.food > 0.9);
        assert_eq!(scene.piles().count(Item::Berries), 3);
    }
}
