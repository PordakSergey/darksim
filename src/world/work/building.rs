//! Стройка: принести материал и построить по чертежу.

use super::{Job, Others};
use crate::world::{
    area::{SIDES, TilePos, offset},
    blueprints::Site,
    items::{Item, Pile},
    map::tile_center,
    scene::Scene,
    settlers::{Duty, Settler},
};

/// На каком расстоянии от середины клетки удобно строить, метры. Больше
/// половины клетки, чтобы не оказаться внутри будущей стены.
const BUILD_REACH: f32 = 0.82;

impl Scene {
    /// Находит дело на стройке.
    pub(super) fn find_building_job(
        &self,
        settler: &Settler,
        others: &Others,
    ) -> Option<(Job, Vec<TilePos>)> {
        let needing = |site: &Site| self.site_needs(*site).count > 0;
        let sites = self.blueprints().iter().map(|(site, _)| site);
        let sites: Vec<Site> = sites.filter(|&site| self.is_at_hand(site)).collect();
        let (needing, ready): (Vec<Site>, Vec<Site>) = sites.into_iter().partition(needing);
        // Построить там, где кто-то стоит, нельзя: замуруем.
        let ready: Vec<Site> = ready
            .into_iter()
            .filter(|&site| !is_occupied(site, others) && self.is_held(site))
            .collect();
        let nearest = |sites: &[Site], job: fn(Site) -> Job| {
            let free = sites.iter().filter(|&&site| !others.has_taken(job(site)));
            let tiles = free.map(|&site| (site.tile, site));
            let (site, path) = self.nearest(settler, tiles, |tile| {
                self.path_beside(settler, tile, self.search_limit())
            })?;
            Some((job(site), path))
        };

        // Куда ещё нужно нести именно этот материал.
        let needing_item = |item: Item| {
            let sites = needing.iter().copied();
            let sites = sites.filter(|&site| self.site_needs(site).item == item);
            sites.collect::<Vec<Site>>()
        };
        if let Some(cargo) = settler.cargo() {
            return nearest(&needing_item(cargo.item), Job::Deliver);
        }
        // Сначала достраиваем то, для чего всё уже принесли.
        if let Some(found) = nearest(&ready, Job::Build) {
            return Some(found);
        }
        [Item::Logs, Item::Stone].into_iter().find_map(|item| {
            // Остальные уже несут столько, сколько нужно.
            if self.missing_at_hand(item) <= others.carried(item) {
                return None;
            }
            // За материалом идём, только если его есть куда отнести.
            nearest(&needing_item(item), Job::Deliver)?;
            let piles = self.piles().of(item).map(|tile| (tile, tile));
            let piles = piles.filter(|&(tile, _)| !others.has_taken(Job::Fetch(tile)));
            let (tile, path) = self.nearest(settler, piles, |tile| {
                self.path_to(settler, tile, self.search_limit())
            })?;
            Some((Job::Fetch(tile), path))
        })
    }

    /// Что и сколько ещё нужно на этом месте.
    fn site_needs(&self, site: Site) -> Pile {
        let nothing = Pile {
            item: Item::Logs,
            count: 0,
        };
        let blueprint = self.blueprints().get(site);
        blueprint.map_or(nothing, |blueprint| {
            blueprint.missing(&self.config.construction)
        })
    }

    /// Поднимает материал.
    pub(super) fn fetch(&mut self, settler: &mut Settler, tile: TilePos) {
        if settler.is_walking() {
            return;
        }
        if settler.tile() == tile
            && let Some(Pile { item, .. }) = self.piles.get(tile)
        {
            // Берёт столько, сколько сам и отнесёт.
            let mut wanted = 0;
            if settler.duties.does(Duty::Build) {
                wanted += self.missing_at_hand(item);
            }
            if item == Item::Logs && settler.duties.does(Duty::Hearth) {
                wanted += self.missing_firewood();
            }
            let wanted = wanted.min(self.carry_limit(settler));
            settler.pick_up(item, self.piles.take(tile, item, wanted));
        }
        settler.stop_job();
    }

    /// Кладёт принесённое к чертежу.
    pub(super) fn deliver(&mut self, settler: &mut Settler, site: Site) {
        if settler.is_walking() {
            return;
        }
        let needed = self.site_needs(site);
        if settler.is_beside(site.tile)
            && let Some(blueprint) = self.blueprints.get_mut(site)
        {
            let given = needed.count.min(settler.carried(needed.item));
            blueprint.delivered += given;
            settler.put_down(given);
        }
        settler.stop_job();
    }

    pub(super) fn build(&mut self, settler: &mut Settler, site: Site, others: &Others, dt: f32) {
        if settler.is_walking() {
            return;
        }
        let is_ready = self.blueprints().get(site).is_some() && self.site_needs(site).count == 0;
        // Пока шёл, чертёж могли убрать, а дорогу перекрыть.
        if !is_ready || !settler.is_beside(site.tile) {
            settler.stop_job();
            return;
        }
        let config = self.config.clone();
        let center = tile_center(site.tile.0, site.tile.1);
        if !settler.swing_at(center, BUILD_REACH, dt, &config.settlers) {
            return;
        }
        let Some(blueprint) = self.blueprints.get_mut(site) else {
            return;
        };
        blueprint.progress += dt;
        if blueprint.progress >= config.construction.price(blueprint.design).seconds {
            // Сосед встал на место стройки: достроит, когда тот уйдёт.
            if !is_occupied(site, others) && self.is_held(site) {
                self.complete_blueprint(site);
            }
            settler.stop_job();
        }
    }
}

impl Scene {
    /// Можно ли уже подойти. Мост строят с берега: к середине реки не подойти,
    /// пока не готово начало, и нести туда материал рано.
    fn is_at_hand(&self, site: Site) -> bool {
        self.blueprints().bridge(site.tile).is_none()
            || SIDES.iter().any(|&side| {
                let near = offset(site.tile, side);
                self.walk_cost(near, near).is_some()
            })
    }

    /// Сколько материала не хватает там, куда его уже можно отнести.
    fn missing_at_hand(&self, item: Item) -> u32 {
        let sites = self.blueprints().iter().map(|(site, _)| site);
        let needs = sites.filter(|&site| self.is_at_hand(site));
        let needs = needs.map(|site| self.site_needs(site));
        needs
            .filter(|pile| pile.item == item)
            .map(|pile| pile.count)
            .sum()
    }

    /// Крыше и факелу на стене нужна готовая опора, остальному ничего не нужно.
    fn is_held(&self, site: Site) -> bool {
        let structures = self.structures();
        (!site.is_roof || structures.is_roof_supported(site.tile, |_| false))
            && (!site.is_mounted || structures.has_wall_beside(site.tile))
    }
}

/// Мешает ли стройке кто-то, кто стоит прямо в клетке. Полу, крыше и
/// факелу на стене не мешает.
fn is_occupied(site: Site, others: &Others) -> bool {
    !site.is_floor && !site.is_roof && !site.is_mounted && others.stand_at(site.tile)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{
        Area, Plan,
        map::{Map, Tile, TileKind},
        structures::{Material, Structure},
    };

    /// Луг, поселенец в (60, 60) и брёвна в (57, 60).
    fn meadow(wood: u32) -> Scene {
        let tile = Tile {
            kind: TileKind::Grass,
            height: 0.3,
        };
        let mut scene = Scene::empty(Map::from_fn(|_, _| tile));
        scene.settlers.push(Settler::new("Проба", (60, 60), 0.3));
        let mut left = wood;
        while left > 0 {
            let pile = left.min(4);
            scene.drop_items((57, 60), Item::Logs, pile);
            left -= pile;
        }
        scene
    }

    fn run(scene: &mut Scene, seconds: u32) {
        for _ in 0..seconds * 20 {
            scene.update_settlers(0.05);
        }
    }

    #[test]
    fn settler_builds_a_room_from_logs() {
        let mut scene = meadow(60);
        let area = Area::between((62, 58), (66, 62));
        assert_eq!(scene.execute(Plan::walls(area)), 16);
        assert_eq!(scene.execute(Plan::single(Structure::Door, (62, 60))), 1);
        assert_eq!(scene.execute(Plan::floor(area)), 9);
        assert_eq!(scene.structures().iter().count(), 0, "пока только чертежи");
        assert_eq!(scene.missing(Item::Logs), 15 * 2 + 3 + 9);

        run(&mut scene, 240);
        assert_eq!(scene.blueprints().iter().count(), 0);
        let room = scene.structures().room_at((64, 60)).expect("комната");
        assert_eq!((room.tiles.len(), room.doors), (9, 1));
        // Древесина ушла ровно по цене, лишнее осталось.
        assert_eq!(
            scene.piles().count(Item::Logs) + scene.settlers[0].carried(Item::Logs),
            60 - 42
        );
        assert!(scene.take_structure_changes());
        assert!(!scene.take_structure_changes(), "сообщаем один раз");
    }

    /// Факел вешают после стены, и поселенец остаётся на свободе.
    #[test]
    fn wall_torch_waits_for_its_wall() {
        let mut scene = meadow(8);
        scene.execute(Plan::single(Structure::Wall, (64, 60)));
        assert_eq!(
            scene.execute(Plan::single(Structure::WallTorch, (64, 61))),
            1
        );
        let mut seconds = 0;
        while scene.blueprints().iter().count() > 0 {
            run(&mut scene, 1);
            seconds += 1;
            let is_hung = scene.structures().wall_torch((64, 61)).is_some();
            assert!(!is_hung || scene.structures().standing((64, 60)).is_some());
            assert!(seconds < 60, "застрял: {:?}", scene.settlers[0].job());
        }
        assert_eq!(scene.fires().count(), 1);
    }

    #[test]
    fn without_wood_nothing_is_built() {
        let mut scene = meadow(1);
        scene.execute(Plan::walls(Area::between((63, 60), (63, 60))));
        run(&mut scene, 20);
        assert_eq!(scene.structures().iter().count(), 0);
        assert_eq!(scene.missing(Item::Logs), 1, "принёс что было");
        scene.drop_items((57, 62), Item::Logs, 5);
        run(&mut scene, 20);
        assert_eq!(scene.structures().standing((63, 60)), Some(Structure::Wall));
        assert_eq!(scene.piles().count(Item::Logs), 4);
    }

    #[test]
    fn cancelling_returns_all_the_wood_and_demolishing_half() {
        let mut scene = meadow(3);
        let door = (63, 60);
        scene.execute(Plan::single(Structure::Door, door));
        while scene.missing(Item::Logs) > 0 {
            scene.update_settlers(0.05);
        }
        assert_eq!(scene.piles().count(Item::Logs), 0);
        assert_eq!(scene.execute(Plan::Demolish(Area::between(door, door))), 1);
        assert_eq!(scene.piles().count(Item::Logs), 3);

        scene.build_now(Plan::walls(Area::between((70, 70), (73, 70))));
        scene.execute(Plan::Demolish(Area::between((70, 70), (73, 70))));
        assert_eq!(scene.piles().count(Item::Logs), 3 + 4);
    }

    #[test]
    fn door_replaces_a_wall_blueprint_and_a_real_wall() {
        let mut scene = meadow(20);
        let tile = (63, 60);
        scene.execute(Plan::walls(Area::between(tile, tile)));
        assert_eq!(scene.execute(Plan::single(Structure::Door, tile)), 1);
        assert_eq!(scene.missing(Item::Logs), 3, "только дверь");
        run(&mut scene, 25);
        assert_eq!(scene.structures().standing(tile), Some(Structure::Door));
        // Настоящая дверь тоже меняется на окно, и до конца стройки стоит.
        assert_eq!(scene.execute(Plan::single(Structure::Window, tile)), 1);
        assert_eq!(scene.structures().standing(tile), Some(Structure::Door));
        run(&mut scene, 25);
        assert_eq!(scene.structures().standing(tile), Some(Structure::Window));
    }

    #[test]
    fn builder_never_ends_up_inside_a_wall() {
        let mut scene = meadow(20);
        // Чертёж прямо под ногами у поселенца.
        scene.execute(Plan::walls(Area::between((59, 60), (61, 60))));
        for _ in 0..60 * 20 {
            scene.update_settlers(0.05);
            let standing = scene.structures().standing(scene.settlers[0].tile());
            assert_eq!(standing, None);
        }
        assert_eq!(scene.structures().iter().count(), 3);
    }

    /// Дом на настоящей карте, от первого удара топором до последней доски.
    /// За это время поселенец успевает проголодаться и поспать на земле.
    #[test]
    fn whole_house_gets_built_on_a_real_map() {
        let mut scene = Scene::generate(1, Default::default(), Default::default());
        scene.execute(Plan::Chop(Area::between((56, 55), (61, 60))));
        let area = Area::between((66, 58), (70, 62));
        scene.execute(Plan::walls(area));
        scene.execute(Plan::single(Structure::Door, (68, 62)));
        scene.execute(Plan::single(Structure::Window, (67, 62)));
        scene.execute(Plan::floor(area));
        scene.execute(Plan::single(Structure::Torch, (69, 60)));
        let mut seconds = 0;
        while scene.blueprints().iter().count() > 0 {
            run(&mut scene, 1);
            seconds += 1;
            assert!(seconds < 900, "застрял: {:?}", scene.settlers[0].job());
        }
        println!("построен за {seconds} с");
        let room = scene.structures().room_at((68, 60)).expect("комната");
        assert_eq!((room.tiles.len(), room.doors, room.torches), (9, 1, 1));
    }

    /// Бригада: никто никого не замуровал, древесина не пропала и не удвоилась.
    #[test]
    fn crew_builds_together_and_faster() {
        let build = |crew: i32| {
            let mut scene = meadow(80);
            for number in 1..crew {
                let tile = (60, 60 + 2 * number);
                let settler = Settler::newcomer(number as usize, tile, 0.3);
                scene.settlers.push(settler);
            }
            let area = Area::between((58, 58), (64, 64));
            scene.execute(Plan::walls(area));
            scene.execute(Plan::single(Structure::Door, (58, 61)));
            scene.execute(Plan::floor(area));
            let price = scene.missing(Item::Logs);
            let mut steps = 0;
            while scene.blueprints().iter().count() > 0 {
                scene.update_settlers(0.05);
                steps += 1;
                assert!(steps < 20 * 900, "застряли");
                for settler in &scene.settlers {
                    let standing = scene.structures().standing(settler.tile());
                    assert!(matches!(standing, None | Some(Structure::Door)));
                }
            }
            let carried: u32 = scene
                .settlers
                .iter()
                .map(|settler| settler.carried(Item::Logs))
                .sum();
            assert_eq!(scene.piles().count(Item::Logs) + carried, 80 - price);
            steps
        };
        let (one, four) = (build(1), build(4));
        assert!(four * 2 < one, "{four} и {one}");
    }

    /// Каменный дом с деревянной дверью: каждый материал идёт на своё место.
    #[test]
    fn stone_and_wood_do_not_mix() {
        let mut scene = meadow(10);
        for x in 50..58 {
            scene.drop_items((x, 64), Item::Stone, 7);
        }
        let area = Area::between((62, 58), (66, 62));
        scene.execute(Plan::walls(area).in_stone());
        scene.execute(Plan::single(Structure::Door, (62, 60)));
        scene.execute(Plan::floor(area).in_stone());
        assert_eq!(scene.missing(Item::Stone), 15 * 3 + 9);
        assert_eq!(scene.missing(Item::Logs), 3);
        run(&mut scene, 400);
        assert_eq!(scene.blueprints().iter().count(), 0);
        let count = |item| scene.piles().count(item) + scene.settlers[0].carried(item);
        assert_eq!((count(Item::Stone), count(Item::Logs)), (56 - 54, 7));
        assert_eq!(scene.structures().floor((64, 60)), Some(Material::Stone));
        assert!(scene.structures().room_at((64, 60)).is_some());
    }

    /// Деревянное перекладывают из камня, половина древесины возвращается.
    #[test]
    fn wooden_wall_and_floor_become_stone() {
        let mut scene = meadow(0);
        let tile = |x| Area::between((x, 60), (x, 60));
        scene.build_now(Plan::walls(tile(63)));
        scene.build_now(Plan::floor(tile(65)));
        assert_eq!(scene.execute(Plan::walls(tile(63))), 0, "уже есть");
        assert_eq!(scene.build_now(Plan::walls(tile(63)).in_stone()), 1);
        assert_eq!(scene.build_now(Plan::floor(tile(65)).in_stone()), 1);
        assert_eq!(
            scene
                .structures()
                .standing_design((63, 60))
                .unwrap()
                .material,
            Material::Stone
        );
        assert_eq!(scene.structures().floor((65, 60)), Some(Material::Stone));
        assert_eq!(scene.piles().count(Item::Logs), 1);
        scene.execute(Plan::Demolish(tile(63)));
        assert_eq!(scene.piles().count(Item::Stone), 1);
    }

    /// Дом с крышей одним заказом: крыша ждёт стен, а без опоры рушится.
    #[test]
    fn roof_is_built_after_the_walls_and_falls_without_them() {
        let mut scene = meadow(120);
        let area = Area::between((62, 58), (66, 62));
        assert_eq!(scene.execute(Plan::roof(area)), 0, "не на чем держаться");
        scene.execute(Plan::walls(area));
        scene.execute(Plan::single(Structure::Door, (62, 60)));
        assert_eq!(scene.execute(Plan::roof(area)), 25);
        while scene.structures().roof((64, 60)).is_none() {
            scene.update_settlers(0.05);
            let has_roof = area
                .tiles()
                .any(|tile| scene.structures().roof(tile).is_some());
            let has_wall = area
                .tiles()
                .any(|tile| scene.structures().standing(tile).is_some());
            assert!(has_wall || !has_roof, "крыша повисла в воздухе");
        }
        run(&mut scene, 300);
        assert_eq!(scene.blueprints().iter().count(), 0);
        let room = scene.structures().room_at((64, 60)).unwrap();
        assert_eq!((room.roofed, room.tiles.len()), (9, 9));

        let wood = scene.piles().count(Item::Logs);
        scene.execute(Plan::Demolish(area));
        assert_eq!(scene.structures().roof((62, 58)), None, "сначала крыша");
        assert!(scene.structures().standing((62, 58)).is_some());
        assert!(scene.piles().count(Item::Logs) >= wood);
    }
}
