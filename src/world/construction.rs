//! Строительство и снос: что можно, что нельзя и как это показать заранее.

use std::collections::BTreeSet;

use glam::{Mat4, Vec3};

use super::{
    area::{Area, SIDES, TilePos, offset},
    items::{Item, Pile},
    map::{self, TILE_SIZE, TileKind, WATER_LEVEL},
    scene::{Mark, MeshKind, Object, Scene},
    sounds::Sound,
    structures::{Design, Structure, open_door},
};

/// Насколько подсветка клетки приподнята над землёй, чтобы не слиться с полом.
const HIGHLIGHT_LIFT: f32 = 0.07;
/// Верх настила над берегом, как у модели в `assets/blender/bridges.py`.
const BRIDGE_TOP: f32 = 0.05;

/// Задуманное игроком действие. Пока кнопка мыши не отпущена, это примерка.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Plan {
    /// Построить: см. `Design::tiles`.
    Build(Design, Area),
    /// Снести всё в области.
    Demolish(Area),
    /// Пометить деревья на рубку или снять пометку.
    Chop(Area),
    /// Пометить скалы, чтобы их выкопали, или снять пометку.
    Mine(Area),
    /// Собирать ягоды с этих кустов или больше не собирать.
    Gather(Area),
    /// Сделать область складом или перестать.
    Stock(Area),
    /// Сделать область грядками или перестать.
    Farm(Area),
    /// Ловить здесь рыбу или перестать.
    Fish(Area),
}

/// Короткая запись для тестов.
#[cfg(test)]
impl Plan {
    pub fn build(structure: Structure, area: Area) -> Self {
        Self::Build(structure.into(), area)
    }

    pub fn walls(area: Area) -> Self {
        Self::build(Structure::Wall, area)
    }

    pub fn floor(area: Area) -> Self {
        Self::build(Structure::Floor, area)
    }

    pub fn roof(area: Area) -> Self {
        Self::build(Structure::Roof, area)
    }

    /// Дверь, окно, факел или кровать в одной клетке.
    pub fn single(structure: Structure, tile: TilePos) -> Self {
        Self::build(structure, Area::between(tile, tile))
    }

    /// То же, но из камня.
    pub fn in_stone(self) -> Self {
        let Self::Build(design, area) = self else {
            return self;
        };
        let material = super::Material::Stone;
        Self::Build(Design { material, ..design }, area)
    }
}

/// Что будет с клеткой, если выполнить план.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Verdict {
    Build,
    /// Здесь уже есть то, что нужно. Это не ошибка, клетку просто пропустим.
    Skip,
    Blocked,
}

impl Scene {
    /// Выполняет план. Клетки, где строить нельзя, пропускает.
    /// Постройки появляются чертежами. Возвращает, сколько клеток изменилось.
    pub fn execute(&mut self, plan: Plan) -> usize {
        match plan {
            Plan::Build(design, area) => self.place(design, area),
            Plan::Demolish(area) => area.tiles().filter(|&tile| self.demolish(tile)).count(),
            Plan::Chop(area) => self.work.toggle_marks(area),
            Plan::Mine(area) => self.toggle_rock_marks(area),
            Plan::Gather(area) => self.bushes.toggle_marks(area),
            Plan::Stock(area) => self.toggle_stock(area),
            Plan::Farm(area) => self.toggle_fields(area),
            Plan::Fish(area) => self.toggle_fishing(area),
        }
    }

    /// Отменяет чертежи в клетке, а если их нет, сносит готовое. Чертёж
    /// возвращает весь материал, готовое часть (см. `refund_percent`).
    fn demolish(&mut self, tile: TilePos) -> bool {
        if self.cancel_blueprints_at(tile) {
            return true;
        }
        let Some(design) = self.structures.remove(tile) else {
            return false;
        };
        let firewood = self.hearths.remove(tile);
        self.drop_items(tile, Item::Logs, firewood);
        self.drop_refund(tile, design);
        self.collapse_roofs();
        self.structures_changed();
        if design.structure == Structure::Bridge {
            self.bring_ashore();
        }
        true
    }

    /// Крыши без опоры падают. Часть материала уцелеет, как при сносе.
    pub(super) fn collapse_roofs(&mut self) {
        let fallen = self.structures.collapse_roofs();
        for (tile, material) in &fallen {
            self.drop_refund(
                *tile,
                Design {
                    structure: Structure::Roof,
                    material: *material,
                },
            );
        }
        if let Some((tile, _)) = fallen.first() {
            self.sound(Sound::Crumble, map::tile_center(tile.0, tile.1));
        }
    }

    /// Кладёт рядом то, что осталось от разобранной постройки.
    pub(super) fn drop_refund(&mut self, tile: TilePos, design: Design) {
        let refund = self.config.construction.refund(design);
        self.drop_items(tile, refund.item, refund.count);
    }

    /// Сколько и какого материала уйдёт на план. `None`, если это не стройка.
    pub fn plan_cost(&self, plan: Plan) -> Option<Pile> {
        let Plan::Build(design, area) = plan else {
            return None;
        };
        let tiles = design.tiles(area);
        let fits = |&&tile: &&TilePos| self.verdict(tile, design) == Verdict::Build;
        let Pile { item, count } = self.config.construction.cost(design);
        let count = count * tiles.iter().filter(fits).count() as u32;
        Some(Pile { item, count })
    }

    /// Вызывать после любого изменения готовых построек.
    pub(super) fn structures_changed(&mut self) {
        for (tile, torch) in self.structures.take_loose_torches() {
            self.drop_refund(tile, torch);
        }
        self.structures.update_rooms();
        self.has_structure_changes = true;
    }

    /// Изменилось ли что-то с прошлого вызова. По этому рендер понимает, что
    /// пора обновить тени от стен и траву.
    pub fn take_structure_changes(&mut self) -> bool {
        std::mem::take(&mut self.has_structure_changes)
    }

    fn place(&mut self, design: Design, area: Area) -> usize {
        let mut placed = 0;
        for tile in design.tiles(area) {
            if self.verdict(tile, design) == Verdict::Build {
                self.add_blueprint(tile, design);
                placed += 1;
            }
        }
        placed
    }

    /// Можно ли поставить постройку в клетку.
    fn verdict(&self, tile: TilePos, design: Design) -> Verdict {
        if design.structure == Structure::Bridge {
            let bridge = self.blueprints.bridge(tile);
            let bridge = bridge.or_else(|| self.structures.bridge(tile));
            // Мост тянут от берега до берега: сушу по краям просто пропускаем.
            return if !self.is_over_water(tile) || bridge == Some(design.material) {
                Verdict::Skip
            } else {
                Verdict::Build
            };
        }
        if !self.is_buildable(tile) {
            return Verdict::Blocked;
        }
        // Чертёж считается наравне с готовым: по нему уже решено, что здесь будет.
        let standing = self.blueprints.standing_design(tile);
        let standing = standing.or_else(|| self.structures.standing_design(tile));
        let floor = self.blueprints.floor(tile);
        let floor = floor.or_else(|| self.structures.floor(tile));
        let has_barrier = standing.is_some_and(|old| old.structure.is_barrier());
        if design.structure == Structure::Roof {
            let roof = self.blueprints.roof(tile);
            let roof = roof.or_else(|| self.structures.roof(tile));
            // Опорой считается и стена, которую ещё только построят.
            let is_planned_wall = |tile| {
                self.blueprints
                    .standing(tile)
                    .is_some_and(Structure::is_barrier)
            };
            return if roof == Some(design.material) {
                Verdict::Skip
            } else if self.structures.is_roof_supported(tile, is_planned_wall) {
                Verdict::Build
            } else {
                Verdict::Blocked
            };
        }
        if design.structure == Structure::WallTorch {
            let torch = self.blueprints.wall_torch(tile);
            let torch = torch.or_else(|| self.structures.wall_torch(tile));
            // Стена годится и та, которую ещё только построят.
            let is_wall = |side: &TilePos| {
                let near = offset(tile, *side);
                let planned = self.blueprints.standing(near);
                let wall = planned.or_else(|| self.structures.standing(near));
                wall == Some(Structure::Wall)
            };
            return if has_barrier || !SIDES.iter().any(is_wall) {
                Verdict::Blocked
            } else if torch == Some(design.material) {
                Verdict::Skip
            } else {
                Verdict::Build
            };
        }
        if design.structure == Structure::Floor {
            // Пол тянут через всю комнату вместе со стенами, это нормально.
            let is_ready = has_barrier || floor == Some(design.material);
            return if is_ready {
                Verdict::Skip
            } else {
                Verdict::Build
            };
        }
        match (design.structure, standing) {
            (_, None) => Verdict::Build,
            (_, Some(old)) if old == design => Verdict::Skip,
            // То же самое, но из другого материала: переделают.
            (new, Some(old)) if old.structure == new => Verdict::Build,
            // Дверь и окно врезаются в стену и заменяют друг друга.
            (Structure::Door | Structure::Window, _) if has_barrier => Verdict::Build,
            // Остальное молча не заменяем: стена не должна уничтожать дверь.
            _ => Verdict::Blocked,
        }
    }

    /// Строим на траве, песке и там, где лес уже вырублен.
    pub(super) fn is_buildable(&self, tile: TilePos) -> bool {
        let ground = self.map.get(tile.0, tile.1);
        ground.is_some_and(|ground| match ground.kind {
            TileKind::Grass | TileKind::Sand | TileKind::Stone => true,
            TileKind::Forest => !self.work.has_tree(tile),
            TileKind::Rock | TileKind::Water | TileKind::River | TileKind::Ford => false,
        })
    }

    /// Вода ли здесь, пусть даже это брод или над ней мост. Тут не спят и ничего
    /// не кладут.
    pub(super) fn is_over_water(&self, tile: TilePos) -> bool {
        let ground = self.map.get(tile.0, tile.1);
        ground.is_some_and(|ground| ground.kind.is_wet())
    }

    pub(super) fn tile_height(&self, tile: TilePos) -> f32 {
        self.map
            .get(tile.0, tile.1)
            .map_or(WATER_LEVEL, |tile| tile.height)
    }

    /// Высота того, на что ступают: земля или настил моста.
    pub(super) fn surface_height(&self, tile: TilePos) -> f32 {
        if self.structures.bridge(tile).is_some() {
            map::PLAIN_HEIGHT + BRIDGE_TOP
        } else {
            self.tile_height(tile)
        }
    }

    /// От какой высоты строится постройка. Мост лежит вровень с берегами, а не
    /// с водой.
    pub(super) fn base_height(&self, tile: TilePos, design: Design) -> f32 {
        if design.structure == Structure::Bridge {
            map::PLAIN_HEIGHT
        } else {
            self.tile_height(tile)
        }
    }

    /// Все постройки. Выделено то, что собираются снести, и пол
    /// выбранной комнаты.
    pub(super) fn structure_objects(&self) -> Vec<(Object, Mark)> {
        let mut objects = Vec::new();
        let selected_room = self.selected_room();
        let in_selected_room = |tile| selected_room.is_some_and(|room| room.tiles.contains(&tile));
        let replaced = self.replaced_by_plan();
        for (tile, design) in self.structures.iter() {
            let is_floor = design.structure.is_underfoot();
            // Вместо старого показываем примерку нового, вдвоём они рябят.
            let is_torch = design.structure == Structure::WallTorch;
            if replaced.contains(&(tile, is_floor, is_torch)) {
                continue;
            }
            let mark = match self.plan {
                Some(Plan::Demolish(area)) if area.contains(tile) => Mark::Forbidden,
                _ if is_floor && in_selected_room(tile) => Mark::Selected,
                _ => Mark::None,
            };
            let ground = self.base_height(tile, design);
            // Недостроенный мост продолжается, перила на его конце не нужны.
            let is_joined = |tile| {
                design.structure == Structure::Bridge && self.is_blueprint_joined(tile, design)
            };
            let mut parts = self
                .structures
                .planned_objects(tile, design, ground, is_joined);
            if design.structure == Structure::Door {
                open_door(&mut parts, self.door_opening(tile));
            }
            objects.extend(parts.into_iter().map(|part| (part, mark)));
        }
        objects
    }

    /// Что показать, пока игрок примеряется. Мешающие клетки отмечены отдельно,
    /// чтобы было видно, в чём дело.
    pub(super) fn plan_objects(&self) -> Vec<(Object, Mark)> {
        match self.plan {
            None => Vec::new(),
            // Деревья и кусты выделяются сами, а здесь видно область.
            Some(Plan::Chop(area) | Plan::Gather(area)) => area
                .outline()
                .filter(|&tile| self.walk_cost(tile, tile).is_some())
                .map(|tile| (self.tile_highlight(tile), Mark::Work))
                .collect(),
            // Скалы красит шейдер, прямо по неровной поверхности (`cover_mask`).
            Some(Plan::Mine(_)) => Vec::new(),
            Some(plan @ (Plan::Stock(area) | Plan::Farm(area) | Plan::Fish(area))) => {
                let changes = match plan {
                    Plan::Stock(_) => self.stock_changes(area),
                    Plan::Farm(_) => self.field_changes(area),
                    _ => self.fishing_changes(area),
                };
                let changes = changes.into_iter();
                let mark = |tile| {
                    let is_zone = match plan {
                        Plan::Stock(_) => self.stockpile().contains(tile),
                        Plan::Farm(_) => self.fields().get(tile).is_some(),
                        _ => self.fishery().contains(tile),
                    };
                    if is_zone {
                        Mark::Forbidden
                    } else {
                        Mark::Allowed
                    }
                };
                changes
                    .map(|tile| (self.tile_highlight(tile), mark(tile)))
                    .collect()
            }
            Some(Plan::Build(design, area)) => self.structure_preview(design, area),
            Some(Plan::Demolish(area)) => area
                .tiles()
                .map(|tile| (self.tile_highlight(tile), Mark::Forbidden))
                .collect(),
        }
    }

    /// Что исчезнет, если построить примеряемое: клетка, пол ли это и факел ли
    /// на стене.
    fn replaced_by_plan(&self) -> BTreeSet<(TilePos, bool, bool)> {
        let Some(Plan::Build(design, area)) = self.plan else {
            return BTreeSet::new();
        };
        if design.structure == Structure::Roof {
            return BTreeSet::new();
        }
        let is_floor = design.structure.is_underfoot();
        let is_torch = design.structure == Structure::WallTorch;
        let tiles = design.tiles(area).into_iter();
        tiles
            .filter(|&tile| self.verdict(tile, design) == Verdict::Build)
            .map(|tile| (tile, is_floor, is_torch))
            .collect()
    }

    fn structure_preview(&self, design: Design, area: Area) -> Vec<(Object, Mark)> {
        let tiles = design.tiles(area);
        let planned: Vec<TilePos> = tiles
            .iter()
            .copied()
            .filter(|&tile| self.verdict(tile, design) == Verdict::Build)
            .collect();
        // Стены и мосты из плана стыкуются и друг с другом, и с уже построенными.
        let is_long = matches!(design.structure, Structure::Wall | Structure::Bridge);
        let is_joined =
            |tile| (is_long && planned.contains(&tile)) || self.is_blueprint_joined(tile, design);
        let mut objects = Vec::new();
        for &tile in &tiles {
            match self.verdict(tile, design) {
                Verdict::Skip => {}
                Verdict::Blocked => objects.push((self.tile_highlight(tile), Mark::Forbidden)),
                Verdict::Build => {
                    objects.push((self.tile_highlight(tile), Mark::Allowed));
                    let ground = self.base_height(tile, design);
                    let parts = self
                        .structures
                        .planned_objects(tile, design, ground, is_joined);
                    objects.extend(parts.into_iter().map(|part| (part, Mark::Allowed)));
                }
            }
        }
        objects
    }

    /// Клетки выбранной комнаты, где нет пола. Сам пол выделяется вместе
    /// с постройками.
    pub(super) fn room_objects(&self) -> Vec<(Object, Mark)> {
        self.selected_room().map_or_else(Vec::new, |room| {
            room.tiles
                .iter()
                .filter(|&&tile| !self.structures.has_floor(tile))
                .map(|&tile| (self.tile_highlight(tile), Mark::Selected))
                .collect()
        })
    }

    /// Цветной квадрат поверх клетки.
    pub(super) fn tile_highlight(&self, tile: TilePos) -> Object {
        let center = map::tile_center(tile.0, tile.1);
        // Скала неровная, над ней подсветку поднимаем выше, чтобы не утонула.
        let is_rock = self
            .map
            .get(tile.0, tile.1)
            .is_some_and(|tile| tile.kind == TileKind::Rock);
        let lift = if is_rock { 0.6 } else { HIGHLIGHT_LIFT };
        let height = self.surface_height(tile) + lift;
        Object {
            mesh: MeshKind::Plane,
            transform: Mat4::from_translation(center.with_y(height))
                * Mat4::from_scale(Vec3::new(TILE_SIZE, 1.0, TILE_SIZE)),
            // Тёмный, чтобы цвет подсветки не выбеливался.
            color: Vec3::splat(0.08),
            selectable: false,
            lit: false,
        }
    }
}

/// Луг в морозный полдень посреди зимы: для тестов о холоде.
#[cfg(test)]
pub fn winter_meadow() -> Scene {
    use super::{
        map::{Map, Tile},
        time::DayTime,
    };

    let tile = Tile {
        kind: TileKind::Grass,
        height: 0.3,
    };
    let mut scene = Scene::empty(Map::from_fn(|_, _| tile));
    let mut config = crate::config::Config::default();
    config.seasons.start_season = super::Season::Winter;
    scene.config = config.into();
    scene.time = DayTime::new(12.0);
    scene
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::map::{Map, Tile};

    /// Слева от x = 64 вода, дальше трава, а начиная с x = 90 скала.
    fn scene() -> Scene {
        Scene::empty(Map::from_fn(|x, _| {
            let (kind, height) = match x {
                0..64 => (TileKind::Water, WATER_LEVEL),
                64..90 => (TileKind::Grass, 0.3),
                _ => (TileKind::Rock, 1.3),
            };
            Tile { kind, height }
        }))
    }

    /// Комната 5×4 снаружи, 3×2 внутри, с дверью в верхней стене.
    fn room() -> (Scene, Area) {
        let mut scene = scene();
        let area = Area::between((70, 50), (74, 53));
        assert_eq!(scene.build_now(Plan::walls(area)), 14);
        assert_eq!(scene.build_now(Plan::single(Structure::Door, (72, 50))), 1);
        (scene, area)
    }

    #[test]
    fn walls_with_a_door_make_a_room() {
        let (scene, _) = room();
        let room = scene.structures.room_at((72, 51)).expect("комната");
        assert_eq!((room.tiles.len(), room.doors), (6, 1));
        assert!(scene.structures.room_at((80, 51)).is_none());
    }

    #[test]
    fn walls_skip_bad_tiles_and_spare_doors() {
        let (mut scene, area) = room();
        assert_eq!(scene.build_now(Plan::walls(area)), 0, "всё уже стоит");
        assert_eq!(scene.structures.standing((72, 50)), Some(Structure::Door));
        // Линия с воды на сушу: строится только часть на траве.
        let line = Area::between((60, 60), (66, 60));
        assert_eq!(scene.build_now(Plan::walls(line)), 3);
        for bad in [(10, 10), (95, 10), (-3, 4)] {
            assert_eq!(
                scene.build_now(Plan::single(Structure::Torch, bad)),
                0,
                "{bad:?}"
            );
        }
    }

    #[test]
    fn window_keeps_the_room_closed() {
        let (mut scene, _) = room();
        assert_eq!(
            scene.build_now(Plan::single(Structure::Window, (70, 51))),
            1
        );
        assert!(scene.structures.room_at((72, 51)).is_some());
    }

    #[test]
    fn wall_torch_hangs_over_the_bed_and_falls_with_the_wall() {
        let mut scene = scene();
        let (tile, wall) = ((70, 50), (70, 49));
        let torch = Plan::single(Structure::WallTorch, tile);
        assert_eq!(scene.execute(torch), 0, "не на чем висеть");
        scene.build_now(Plan::single(Structure::Bed, tile));
        // Стена ещё только задумана, но факел к ней уже можно.
        assert_eq!(scene.execute(Plan::single(Structure::Wall, wall)), 1);
        assert_eq!(scene.execute(torch), 1);
        assert_eq!(scene.build_now(torch), 0, "такой чертёж уже есть");
        assert_eq!(scene.structures.standing(tile), Some(Structure::Bed));
        assert!(scene.structures.wall_torch(tile).is_some());
        assert!(scene.walk_cost(tile, tile).is_some());
        assert_eq!((scene.fires().count(), scene.lights().count()), (1, 1));
        assert_eq!(
            scene.build_now(torch.in_stone()),
            1,
            "из камня вместо дерева"
        );
        assert_eq!(
            scene.structures.wall_torch(tile),
            Some(super::super::Material::Stone)
        );

        // Дверь вместо стены: висеть больше не на чем.
        scene.build_now(Plan::single(Structure::Door, wall));
        assert!(scene.structures.wall_torch(tile).is_none());
        assert_eq!(scene.structures.standing(tile), Some(Structure::Bed));

        // Стена на месте самого факела тоже его снимает.
        let place = (75, 50);
        scene.build_now(Plan::single(Structure::Wall, (75, 49)));
        assert_eq!(
            scene.build_now(Plan::single(Structure::WallTorch, place)),
            1
        );
        scene.build_now(Plan::single(Structure::Wall, place));
        assert!(scene.structures.wall_torch(place).is_none());
        assert_eq!(scene.fires().count(), 0);
    }

    /// Щёлкнули по стене: факел повиснет с той стороны, на которую смотрим.
    #[test]
    fn wall_torch_goes_to_the_side_we_look_at() {
        use crate::world::picking::Ray;
        let mut scene = scene();
        scene.build_now(Plan::walls(Area::between((70, 50), (74, 50))));
        for (from, expected) in [(4.0, (72, 51)), (-4.0, (72, 49))] {
            let wall = map::tile_center(72, 50) + Vec3::Y * 0.9;
            let origin = wall + Vec3::new(0.0, 3.0, from);
            let direction = (wall - origin).normalize();
            assert_eq!(
                scene.tile_before_wall(Ray { origin, direction }),
                Some(expected)
            );
        }
    }

    #[test]
    fn torch_stands_on_the_floor_but_not_in_the_wall() {
        let (mut scene, area) = room();
        assert_eq!(
            scene.build_now(Plan::single(Structure::Torch, (70, 50))),
            0,
            "стена"
        );
        assert_eq!(scene.build_now(Plan::single(Structure::Torch, (71, 51))), 1);
        assert_eq!(scene.build_now(Plan::floor(area)), 6, "и под факелом");
        assert_eq!(
            scene.build_now(Plan::single(Structure::Door, (71, 51))),
            0,
            "занято факелом"
        );
        assert_eq!(scene.lights().count(), 1);
        assert_eq!(scene.structures.room_at((72, 51)).unwrap().torches, 1);
    }

    #[test]
    fn broken_wall_opens_the_room() {
        let (mut scene, area) = room();
        let tile = (70, 51);
        assert_eq!(scene.execute(Plan::Demolish(Area::between(tile, tile))), 1);
        assert!(scene.structures.room_at((72, 51)).is_none());
        assert_eq!(scene.execute(Plan::Demolish(area)), 13);
        assert_eq!(scene.structures.iter().count(), 0);
    }

    #[test]
    fn preview_marks_bad_tiles_and_joins_walls() {
        let mut scene = scene();
        scene.plan = Some(Plan::walls(Area::between((63, 60), (65, 60))));
        let objects = scene.plan_objects();
        let count = |mesh| objects.iter().filter(|(o, _)| o.mesh == mesh).count();
        assert_eq!(count(MeshKind::Plane), 3);
        assert_eq!(count(MeshKind::WallPost), 2);
        assert_eq!(count(MeshKind::WallArm), 2);
        let bad = objects.iter().filter(|(_, m)| *m == Mark::Forbidden);
        assert_eq!(bad.count(), 1);
    }

    /// Пока примеряем каменную стену поверх деревянной, видно только новую.
    #[test]
    fn preview_hides_what_it_replaces() {
        let grass = |_, _| Tile {
            kind: TileKind::Grass,
            height: 0.3,
        };
        let mut scene = Scene::empty(Map::from_fn(grass));
        let wall = Plan::walls(Area::between((70, 70), (72, 70)));
        scene.build_now(wall);
        let count = |scene: &Scene, mesh| {
            let visible = scene.visible();
            visible.iter().filter(|(part, _)| part.mesh == mesh).count()
        };
        scene.set_plan(Some(wall.in_stone()));
        assert_eq!(count(&scene, MeshKind::WallPost), 0);
        assert_eq!(count(&scene, MeshKind::StoneWallPost), 3);
        // То же самое из того же материала ничего не меняет.
        scene.set_plan(Some(wall));
        assert_eq!(count(&scene, MeshKind::WallPost), 3);
    }
}
