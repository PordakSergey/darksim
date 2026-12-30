//! Содержимое мира: карта и объекты на ней. О Vulkan здесь ничего не известно.

use std::{collections::BTreeMap, sync::Arc};

use anyhow::{Result, ensure};
use glam::{Mat4, Vec3};

use serde::{Deserialize, Serialize};

use super::{
    area::{SIDES, TilePos, offset},
    blueprints::Blueprints,
    bushes::Bushes,
    construction::Plan,
    fields::Fields,
    fires,
    fishing::Fishery,
    hearths::Hearths,
    items::{Piles, Stockpile},
    light::Light,
    map::{self, Map, MapSize},
    picking::{Aabb, Ray},
    settlers::{Settler, SettlerId},
    sky::Sky,
    sounds::SoundEvent,
    structures::{Room, Structure, Structures},
    time::DayTime,
    trees,
    weather::{Snow, Weather},
    wind::Wind,
    work::{Promotion, Work},
};
use crate::config::Config;

/// Форма объекта. Саму геометрию для каждой формы хранит рендер.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum MeshKind {
    /// Куб 1×1×1 с центром в нуле.
    Cube,
    /// Горизонтальный квадрат 1×1 с центром в нуле.
    Plane,
    // Модели из assets/models. Основание в нуле.
    Spruce,
    DeadTree,
    /// Проклятое дерево: светится магией.
    CursedTree,
    SpruceTall,
    SpruceYoung,
    Pine,
    Oak,
    Birch,
    DeadTreeTall,
    /// Сломанное бурей.
    BrokenTree,
    // Детали построек по клеткам (см. `structures/parts.rs`).
    WallPost,
    WallArm,
    Window,
    Door,
    DoorLeaf,
    Torch,
    Bed,
    /// Одеяло поверх спящего.
    Blanket,
    Floor,
    FloorQuarter,
    StoneWallPost,
    StoneWallArm,
    StoneFloor,
    StoneFloorQuarter,
    BridgeDeck,
    BridgeRail,
    /// Сходни с моста на берег.
    BridgeEnd,
    StoneBridgeDeck,
    StoneBridgeRail,
    StoneBridgeEnd,
    StoneDoor,
    StoneWindow,
    StoneTorch,
    WallTorch,
    StoneWallTorch,
    StoneBed,
    Hearth,
    StoneHearth,
    Snowflake,
    BerryBush,
    /// Ягоды на кусте: видны, только пока спелые.
    Berries,
    GrassShort,
    GrassTall,
    /// Камыш у берега озера и кувшинки на воде.
    Reed,
    Lily,
    // Части поселенца (см. `settlers/body.rs`).
    SettlerBody,
    /// Накидка с капюшоном: у каждого своего цвета.
    SettlerCloak,
    SettlerArm,
    SettlerLeg,
    SettlerAxe,
    SettlerHammer,
    SettlerPickaxe,
    SettlerHoe,
    SettlerRod,
    /// Поплавок на воде.
    FishingFloat,
    /// Брёвна на земле.
    LogPile,
    /// Корзина с ягодами.
    BerryBasket,
    /// Ящик с репой.
    TurnipCrate,
    /// Лоток с рыбой.
    FishTray,
    // Грядка и то, что на ней (см. `fields.rs`).
    CropPlot,
    CropSprouts,
    CropLeaves,
    CropRoots,
    StonePile,
    // Кучи руды.
    CoalPile,
    IronPile,
    CopperPile,
    SilverPile,
    GoldPile,
}

impl MeshKind {
    pub const ALL: [Self; 71] = [
        Self::Cube,
        Self::Plane,
        Self::Spruce,
        Self::DeadTree,
        Self::CursedTree,
        Self::SpruceTall,
        Self::SpruceYoung,
        Self::Pine,
        Self::Oak,
        Self::Birch,
        Self::DeadTreeTall,
        Self::BrokenTree,
        Self::WallPost,
        Self::WallArm,
        Self::Window,
        Self::Door,
        Self::DoorLeaf,
        Self::Torch,
        Self::Bed,
        Self::Blanket,
        Self::Floor,
        Self::FloorQuarter,
        Self::StoneWallPost,
        Self::StoneWallArm,
        Self::StoneFloor,
        Self::StoneFloorQuarter,
        Self::BridgeDeck,
        Self::BridgeRail,
        Self::BridgeEnd,
        Self::StoneBridgeDeck,
        Self::StoneBridgeRail,
        Self::StoneBridgeEnd,
        Self::StoneDoor,
        Self::StoneWindow,
        Self::StoneTorch,
        Self::WallTorch,
        Self::StoneWallTorch,
        Self::StoneBed,
        Self::Hearth,
        Self::StoneHearth,
        Self::Snowflake,
        Self::BerryBush,
        Self::Berries,
        Self::GrassShort,
        Self::GrassTall,
        Self::Reed,
        Self::Lily,
        Self::SettlerBody,
        Self::SettlerCloak,
        Self::SettlerArm,
        Self::SettlerLeg,
        Self::SettlerAxe,
        Self::SettlerHammer,
        Self::SettlerPickaxe,
        Self::SettlerHoe,
        Self::SettlerRod,
        Self::FishingFloat,
        Self::LogPile,
        Self::BerryBasket,
        Self::TurnipCrate,
        Self::FishTray,
        Self::CropPlot,
        Self::CropSprouts,
        Self::CropLeaves,
        Self::CropRoots,
        Self::StonePile,
        Self::CoalPile,
        Self::IronPile,
        Self::CopperPile,
        Self::SilverPile,
        Self::GoldPile,
    ];

    /// Насколько гнётся на ветру. 0: стоит на месте.
    pub fn flexibility(self) -> f32 {
        match self {
            Self::Spruce | Self::SpruceTall => 1.0,
            Self::SpruceYoung | Self::Birch => 1.3,
            Self::Pine => 0.7,
            Self::Oak => 0.35,
            // Сухое и окаменевшее от магии дерево почти не гнётся.
            Self::DeadTree | Self::DeadTreeTall => 0.45,
            // Верхушка упирается в землю.
            Self::BrokenTree => 0.0,
            Self::CursedTree => 0.3,
            // Одинаково, иначе ягоды отрывались бы от листьев.
            Self::BerryBush | Self::Berries => 4.0,
            Self::CropLeaves => 6.0,
            // Трава низкая, а изгиб растёт с высотой, поэтому числа большие.
            Self::GrassShort => 26.0,
            Self::GrassTall => 13.0,
            Self::Reed => 2.6,
            _ => 0.0,
        }
    }

    /// Ложится ли на модель снег. На людях и предметах его нет: их должно быть
    /// видно.
    pub fn gathers_snow(self) -> bool {
        matches!(
            self,
            Self::Spruce
                | Self::DeadTree
                | Self::CursedTree
                | Self::SpruceTall
                | Self::SpruceYoung
                | Self::Pine
                | Self::Oak
                | Self::Birch
                | Self::DeadTreeTall
                | Self::BrokenTree
                | Self::WallPost
                | Self::WallArm
                | Self::Window
                | Self::Door
                | Self::Bed
                | Self::Floor
                | Self::StoneWallPost
                | Self::StoneWallArm
                | Self::StoneWindow
                | Self::StoneDoor
                | Self::StoneBed
                | Self::StoneFloor
                | Self::BridgeDeck
                | Self::BridgeRail
                | Self::BridgeEnd
                | Self::StoneBridgeDeck
                | Self::StoneBridgeRail
                | Self::StoneBridgeEnd
                | Self::BerryBush
                | Self::CropPlot
        )
    }

    /// Блок, по которому объект выбирают мышью. У деревьев он уже кроны:
    /// иначе в густом лесу щелчок попадал бы в соседа.
    pub fn pick_box(self) -> Aabb {
        let (half_width, bottom, top) = match self {
            Self::Cube => (0.5, -0.5, 0.5),
            Self::Plane => (0.5, 0.0, 0.0),
            Self::Spruce => (0.35, 0.0, 2.1),
            Self::DeadTree => (0.35, 0.0, 1.5),
            Self::CursedTree => (0.4, 0.0, 1.55),
            Self::SpruceTall => (0.3, 0.0, 2.6),
            Self::SpruceYoung => (0.32, 0.0, 1.1),
            Self::Pine => (0.4, 0.0, 2.2),
            Self::Oak => (0.5, 0.0, 1.65),
            Self::Birch => (0.32, 0.0, 2.0),
            Self::DeadTreeTall => (0.25, 0.0, 1.9),
            Self::BrokenTree => (0.28, 0.0, 0.9),
            // Чуть больше самих моделей: мелкое иначе трудно поймать мышью.
            Self::BerryBush => (0.38, 0.0, 0.50),
            Self::LogPile => (0.38, 0.0, 0.38),
            Self::BerryBasket => (0.27, 0.0, 0.40),
            Self::TurnipCrate => (0.27, 0.0, 0.35),
            Self::FishTray => (0.30, 0.0, 0.25),
            Self::StonePile
            | Self::CoalPile
            | Self::IronPile
            | Self::CopperPile
            | Self::SilverPile
            | Self::GoldPile => (0.34, 0.0, 0.36),
            // По постройкам и поселенцам щёлкают иначе: см.
            // `Structures::pick_boxes` и `Settler::pick_box`.
            _ => (0.5, 0.0, 1.0),
        };
        Aabb {
            min: Vec3::new(-half_width, bottom, -half_width),
            max: Vec3::new(half_width, top, half_width),
        }
    }
}

/// Значения в `Scene::cover_mask` для `shaders/scene.vert` и `shaders/snow.glsl`:
/// клетка закрыта постройкой, она же под крышей, голая земля под крышей.
const COVERED: u8 = 255;
const COVERED_SHELTERED: u8 = 200;
const SHELTERED: u8 = 150;
/// Очаг: травы под ним нет, а снег вокруг растаял.
const MELTED: u8 = 240;
/// Значение в `Scene::cover_mask`, по нему `shaders/scene.frag` красит скалу.
const MINE_MARK: u8 = 100;

#[derive(Clone, Copy, Serialize, Deserialize)]
pub struct Object {
    pub mesh: MeshKind,
    /// Перенос, поворот и масштаб.
    pub transform: Mat4,
    /// Цвет RGB в линейном пространстве. Умножается на цвет модели:
    /// белый (1, 1, 1) оставляет её как есть.
    pub color: Vec3,
    /// Можно ли выбрать мышью.
    pub selectable: bool,
    /// Горит ли свет в окне. Для остального не важно.
    pub lit: bool,
}

/// Постоянный номер объекта. Не меняется и не достаётся другому объекту,
/// даже если этот удалить.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize)]
pub struct ObjectId(u32);

/// Что выбрал игрок. Выбрано может быть только что-то одно.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Selection {
    Object(ObjectId),
    Settler(SettlerId),
    /// Куча предметов в этой клетке.
    Pile(TilePos),
    /// Ягодный куст в этой клетке.
    Bush(TilePos),
    /// Клетка, по которой щёлкнули. Если она в комнате, выбрана вся комната.
    Tile(TilePos),
}

/// Как выделить объект на экране.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mark {
    None,
    /// Выбранная комната. Остальное выбранное обводит кольцо (`selection.rs`).
    Selected,
    /// Здесь можно строить.
    Allowed,
    /// Здесь строить нельзя.
    Forbidden,
    /// Поручено поселенцам.
    Work,
    /// Чертёж: рисуется полупрозрачным.
    Blueprint,
    /// Клетка склада.
    Stock,
    /// Размеченная грядка, которую ещё не вскопали.
    Field,
    /// Зона рыбалки на воде.
    Fish,
}

/// Видны ли крыши и в какие дома игрок заглядывает.
pub struct RoofView {
    pub is_shown: bool,
    /// Над домами, где есть эти клетки, крыша растворяется.
    pub peeked: Vec<TilePos>,
}

impl Default for RoofView {
    fn default() -> Self {
        Self {
            is_shown: true,
            peeked: Vec::new(),
        }
    }
}

impl RoofView {
    /// Заглядывают ли куда-то поблизости от этой клетки.
    pub fn is_open_at(&self, (x, z): TilePos) -> bool {
        const NEAR: i32 = 8;
        let is_near = |&(a, b): &TilePos| (a - x).abs().max((b - z).abs()) <= NEAR;
        !self.is_shown || self.peeked.iter().any(is_near)
    }
}

/// Весь мир. Он целиком пишется в файл сохранения (`src/save/`), кроме полей с
/// `skip`. К новому полю добавляй `#[serde(default)]`, иначе старые сохранения
/// перестанут читаться.
#[derive(Serialize, Deserialize)]
pub struct Scene {
    /// Числа баланса из папки `config/`. Общие для всей сцены, поэтому `Arc`:
    /// копия стоит дёшево.
    #[serde(skip)]
    pub config: Arc<Config>,
    pub map: Map,
    /// BTreeMap: словарь, который всегда обходится в порядке номеров.
    pub objects: BTreeMap<ObjectId, Object>,
    #[serde(skip)]
    pub selection: Option<Selection>,
    pub settlers: Vec<Settler>,
    /// Деревья и пометки на рубку.
    pub(super) work: Work,
    pub(super) bushes: Bushes,
    pub(super) piles: Piles,
    pub(super) stockpile: Stockpile,
    pub(super) hearths: Hearths,
    pub(super) fields: Fields,
    #[serde(default)]
    pub(super) fishery: Fishery,
    /// Всё построенное по клеткам. Менять только через `execute`.
    pub(super) structures: Structures,
    pub(super) blueprints: Blueprints,
    #[serde(skip)]
    pub(super) has_structure_changes: bool,
    /// Изменились пометки на скалах.
    #[serde(skip)]
    pub(super) has_cover_changes: bool,
    /// Выкопанные клетки, о которых рендер ещё не знает.
    #[serde(skip)]
    pub(super) map_changes: Vec<TilePos>,
    /// Что прозвучало и ещё не сыграно.
    #[serde(skip)]
    pub(super) sounds: Vec<SoundEvent>,
    #[serde(skip)]
    pub(super) promotions: Vec<Promotion>,
    /// Какие крыши сейчас прятать.
    #[serde(skip)]
    pub roof_view: RoofView,
    /// То, что игрок сейчас примеряет.
    #[serde(skip)]
    pub plan: Option<Plan>,
    pub time: DayTime,
    pub snow: Snow,
    #[serde(default)]
    pub weather: Weather,
    pub wind: Wind,
    next_id: u32,
}

impl Scene {
    /// Создаёт мир: карту, деревья, кусты и поселенцев.
    pub fn generate(seed: i32, size: MapSize, config: Arc<Config>) -> Self {
        let mut scene = Self::with_config(map::generate(seed, size), config);
        for tree in trees::plant(&scene.map, seed) {
            let tile = map::to_tile_space(tree.transform.w_axis.truncate()).floor();
            let id = scene.add(tree);
            scene.work.trees.insert((tile.x as i32, tile.y as i32), id);
        }
        let share = scene.config.hunger.berries.bush_percent;
        scene.bushes = Bushes::plant(&scene.map, seed, share);
        scene.add_settlers(seed);
        scene.weather.begin(seed);
        scene
    }

    /// Доделывает мир, прочитанный из файла: возвращает то, что в нём не хранится
    /// или вычисляется из остального.
    pub fn restore(&mut self, config: Arc<Config>) -> Result<()> {
        ensure!(self.map.is_complete(), "карта неполная");
        self.config = config;
        self.structures.set_ground(&self.map);
        self.structures_changed();
        // Файл могли править руками: пометка без дерева уронила бы игру.
        let objects = &self.objects;
        self.work.trees.retain(|_, id| objects.contains_key(id));
        // В старых сохранениях характеров ещё не было.
        for settler in &mut self.settlers {
            settler.give_character(0);
        }
        // И погоды тоже.
        if !self.weather.has_begun() {
            self.weather.begin(self.next_id as i32);
        }
        Ok(())
    }

    /// Двигает всё, что помнит своё место в метрах, а не в клетках.
    pub fn shift(&mut self, by: Vec3) {
        let shift = Mat4::from_translation(by);
        for object in self.objects.values_mut() {
            object.transform = shift * object.transform;
        }
        self.bushes.shift(shift);
        self.work.shift(shift);
        for settler in &mut self.settlers {
            settler.shift(by);
        }
    }

    /// Карта, на которой ничего нет, с балансом по умолчанию.
    #[cfg(test)]
    pub fn empty(map: Map) -> Self {
        Self::with_config(map, Arc::default())
    }

    fn with_config(map: Map, config: Arc<Config>) -> Self {
        let mut structures = Structures::default();
        structures.set_ground(&map);
        Self {
            map,
            objects: BTreeMap::new(),
            selection: None,
            settlers: Vec::new(),
            work: Work::default(),
            bushes: Bushes::default(),
            piles: Piles::default(),
            stockpile: Stockpile::default(),
            hearths: Hearths::default(),
            fields: Fields::default(),
            fishery: Fishery::default(),
            structures,
            blueprints: Blueprints::default(),
            has_structure_changes: false,
            has_cover_changes: false,
            map_changes: Vec::new(),
            sounds: Vec::new(),
            promotions: Vec::new(),
            roof_view: RoofView::default(),
            plan: None,
            time: DayTime::new(config.time.start_hour),
            wind: Wind::new(),
            snow: Snow::default(),
            weather: Weather::default(),
            next_id: 0,
            config,
        }
    }

    pub(super) fn add(&mut self, object: Object) -> ObjectId {
        let id = ObjectId(self.next_id);
        self.next_id += 1;
        self.objects.insert(id, object);
        id
    }

    /// Всё, что нужно нарисовать, и как это выделить.
    pub fn visible(&self) -> Vec<(Object, Mark)> {
        let mut visible: BTreeMap<_, _> = self
            .objects
            .iter()
            .map(|(&id, &object)| (id, (object, Mark::None)))
            .collect();
        self.mark_trees(&mut visible);
        let mut visible: Vec<_> = visible.into_values().collect();
        visible.extend(self.falling_objects().map(|tree| (tree, Mark::None)));
        let gathering = match self.plan {
            Some(Plan::Gather(area)) => Some(area),
            _ => None,
        };
        let bushes = self.bushes.objects(gathering);
        visible.extend(bushes);
        visible.extend(self.stock_objects());
        visible.extend(self.field_marks());
        visible.extend(self.fishing_marks());
        visible.extend(self.field_objects().map(|part| (part, Mark::None)));
        let piles = self.pile_objects();
        visible.extend(piles.map(|(_, pile)| (pile, Mark::None)));
        visible.extend(self.structure_objects());
        visible.extend(self.blueprint_objects());
        visible.extend(self.settler_objects());
        visible.extend(self.room_objects());
        visible.extend(self.plan_objects());
        visible
    }

    /// Выделяет помеченные деревья и качает то, которое рубят.
    fn mark_trees(&self, visible: &mut BTreeMap<ObjectId, (Object, Mark)>) {
        let planned = match self.plan {
            Some(Plan::Chop(area)) => self.work.affected_by(area),
            _ => Vec::new(),
        };
        for (&tile, id) in &self.work.trees {
            // Пока область тянут, показываем, что получится.
            let is_marked = self.work.is_marked(tile) != planned.contains(&tile);
            if let Some((object, mark)) = visible.get_mut(id).filter(|_| is_marked) {
                *mark = Mark::Work;
                object.transform *= self.tree_shake(tile);
            }
        }
    }

    pub fn structures(&self) -> &Structures {
        &self.structures
    }

    pub fn selected_room(&self) -> Option<&Room> {
        match self.selection {
            Some(Selection::Tile(tile)) => self.structures.room_at(tile),
            _ => None,
        }
    }

    /// Клетка под курсором. Стена закрывает то, что за ней, поэтому щелчок
    /// по стене попадает в клетку самой стены.
    pub fn tile_under(&self, ray: Ray) -> Option<TilePos> {
        let ground = self.map.raycast(ray).unwrap_or(f32::INFINITY);
        if let Some((tile, distance)) = self.wall_under(ray)
            && distance < ground
        {
            return Some(tile);
        }
        // Чуть дальше по лучу: на боковине уступа точка лежит ровно на границе
        // клеток, а нам нужна та, которой уступ принадлежит.
        let point = self.map.surface_point(ray)? + ray.direction * 1e-3;
        let tile = map::to_tile_space(point).floor();
        Some((tile.x as i32, tile.y as i32))
    }

    /// Куда повесить факел: щёлкают по самой стене, а висит он в клетке перед
    /// ней, с той стороны, куда попал луч.
    pub fn tile_before_wall(&self, ray: Ray) -> Option<TilePos> {
        let tile = self.tile_under(ray)?;
        let Some((wall, distance)) = self.wall_under(ray).filter(|&(wall, _)| wall == tile) else {
            return Some(tile);
        };
        let hit = ray.origin + ray.direction * distance - map::tile_center(wall.0, wall.1);
        let towards = |side: TilePos| hit.x * side.0 as f32 + hit.z * side.1 as f32;
        let is_free = |side: &TilePos| {
            let near = offset(wall, *side);
            let standing = self.structures.standing(near);
            self.is_buildable(near) && !standing.is_some_and(Structure::is_barrier)
        };
        let free = SIDES.into_iter().filter(is_free);
        let side = free.max_by(|&a, &b| towards(a).total_cmp(&towards(b)));
        Some(side.map_or(tile, |side| offset(wall, side)))
    }

    /// Клетка, крыша которой под курсором. Скаты для этого считаем плоскими,
    /// на средней высоте.
    pub fn roof_under(&self, ray: Ray) -> Option<TilePos> {
        const HEIGHT: f32 = map::PLAIN_HEIGHT + 1.7;
        let distance = (HEIGHT - ray.origin.y) / ray.direction.y;
        let point = ray.origin + ray.direction * distance;
        let tile = map::to_tile_space(point).floor();
        let tile = (tile.x as i32, tile.y as i32);
        let is_hit = distance.is_finite() && self.structures.roof(tile).is_some();
        is_hit.then_some(tile)
    }

    /// Выбранная клетка, куча или куст.
    pub fn selected_tile(&self) -> Option<TilePos> {
        match self.selection? {
            Selection::Tile(tile) | Selection::Pile(tile) | Selection::Bush(tile) => Some(tile),
            Selection::Object(_) | Selection::Settler(_) => None,
        }
    }

    /// Ближайшая стена, окно или дверь на пути луча и расстояние до неё.
    fn wall_under(&self, ray: Ray) -> Option<(TilePos, f32)> {
        self.structures
            .iter()
            .filter(|(_, design)| design.structure.is_barrier())
            .flat_map(|(tile, _)| {
                let place = map::tile_center(tile.0, tile.1).with_y(self.tile_height(tile));
                let place = Mat4::from_translation(place);
                let boxes = self.structures.pick_boxes(tile).into_iter();
                boxes.filter_map(move |bounds| Some((tile, ray.hit_box(bounds, place)?)))
            })
            .min_by(|(_, a), (_, b)| a.total_cmp(b))
    }

    /// Все местные огни: магия и факелы.
    pub fn lights(&self) -> impl Iterator<Item = Light> {
        let night = Sky::at(self.time).lamps;
        // Под крышей темно весь день, и огонь там виден как ночью.
        let darkness = move |tile| {
            let is_indoors = self.structures.roof(tile).is_some();
            if is_indoors { 1.0 } else { night }
        };
        let seconds = self.wind.seconds();
        let magic = self.objects.values().filter_map(Light::of);
        let torches = self
            .structures
            .iter()
            .filter(|(_, design)| design.structure.is_torch())
            .map(move |((x, z), design)| {
                let place = map::tile_center(x, z).with_y(self.tile_height((x, z)));
                let place = place + self.structures.flame_shift((x, z), design);
                Light::torch(place, darkness((x, z))).flickering(seconds, fires::seed((x, z)))
            });
        let fires = self.hearths.tiles().filter(|&tile| self.is_burning(tile));
        let fires = fires.map(move |(x, z)| {
            let place = map::tile_center(x, z).with_y(self.tile_height((x, z)));
            Light::hearth(place, darkness((x, z))).flickering(seconds, fires::seed((x, z)))
        });
        magic.chain(torches).chain(fires)
    }

    /// Вид карты сверху для шейдера: где пол и стены прячут траву, где снег не
    /// ложится и где велено копать скалу (см. `COVERED` и другие).
    pub fn cover_mask(&self) -> Vec<u8> {
        let side = self.map.side();
        let mut mask = vec![0; side * side];
        for ((x, z), design) in self.structures.iter() {
            mask[z as usize * side + x as usize] = match design.structure {
                Structure::Torch | Structure::WallTorch => continue,
                Structure::Hearth => MELTED,
                _ => COVERED,
            };
        }
        for (x, z) in self.fields.tilled() {
            mask[z as usize * side + x as usize] = COVERED;
        }
        for (x, z) in self.structures.roofed() {
            // Снаружи у стены снег лежит вплотную. Сами стены крыша и так закрыла.
            let standing = self.structures.standing((x, z));
            if standing.is_some_and(Structure::is_barrier) {
                continue;
            }
            let value = &mut mask[z as usize * side + x as usize];
            *value = match *value {
                COVERED | MELTED => COVERED_SHELTERED,
                _ => SHELTERED,
            };
        }
        // Пока область тянут, показываем, что получится.
        let planned = match self.plan {
            Some(Plan::Mine(area)) => self.rocks_affected_by(area),
            _ => Vec::new(),
        };
        let planned = planned.into_iter().collect();
        for &(x, z) in self.work.marked_rocks().symmetric_difference(&planned) {
            mask[z as usize * side + x as usize] = MINE_MARK;
        }
        mask
    }

    /// Где под крышами темно и днём (см. `structures/gloom.rs`).
    pub fn gloom(&self) -> Vec<u8> {
        self.structures.gloom()
    }

    /// Карта преград для света (см. `structures/light_mask.rs`).
    pub fn light_mask(&self) -> Vec<u8> {
        self.structures.light_mask()
    }

    /// Что выбрать щелчком: поселенца, то, что стоит или лежит на земле, или
    /// саму клетку.
    pub fn pick(&self, ray: Ray) -> Option<Selection> {
        let settler = self.pick_settler(ray).map(Selection::Settler);
        let thing = || self.pick_thing(ray);
        let tile = || self.tile_under(ray).map(Selection::Tile);
        settler.or_else(thing).or_else(tile)
    }

    /// Ближайшее к камере из деревьев, кустов и куч.
    fn pick_thing(&self, ray: Ray) -> Option<Selection> {
        let ground = self.map.raycast(ray).unwrap_or(f32::INFINITY);
        // Кучу в доме может закрывать стена. Тогда выбираем стену.
        let wall = self
            .wall_under(ray)
            .map_or(f32::INFINITY, |(_, distance)| distance);
        let hit = |object: &Object| ray.hit_box(object.mesh.pick_box(), object.transform);

        let tree = self.pick_object(ray).and_then(|id| {
            let distance = hit(self.objects.get(&id)?)?;
            Some((Selection::Object(id), distance))
        });
        let piles = self
            .pile_objects()
            .map(|(tile, pile)| (Selection::Pile(tile), pile));
        let bushes = self
            .bushes
            .leaves()
            .map(|(tile, bush)| (Selection::Bush(tile), bush));
        piles
            .chain(bushes)
            .filter_map(|(selection, object)| Some((selection, hit(&object)?)))
            .chain(tree)
            .filter(|&(_, distance)| distance < ground && distance < wall)
            .min_by(|(_, a), (_, b)| a.total_cmp(b))
            .map(|(selection, _)| selection)
    }

    /// Снимает выбор с того, чего больше нет: кучу унесли, куст застроили.
    pub(super) fn forget_missing_selection(&mut self) {
        let is_missing = match self.selection {
            Some(Selection::Pile(tile)) => self.piles.get(tile).is_none(),
            Some(Selection::Bush(tile)) => self.bushes.get(tile).is_none(),
            _ => false,
        };
        if is_missing {
            self.selection = None;
        }
    }

    /// Ближайший к камере объект, в который попал луч.
    /// Объекты, скрытые за скалой, не считаются.
    pub(super) fn pick_object(&self, ray: Ray) -> Option<ObjectId> {
        let ground = self.map.raycast(ray).unwrap_or(f32::INFINITY);
        self.objects
            .iter()
            .filter(|(_, object)| object.selectable)
            .filter_map(|(&id, object)| {
                let distance = ray.hit_box(object.mesh.pick_box(), object.transform)?;
                Some((id, distance))
            })
            .filter(|&(_, distance)| distance < ground)
            .min_by(|(_, a), (_, b)| a.total_cmp(b))
            .map(|(id, _)| id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::map::{Tile, TileKind};

    fn cube(position: Vec3) -> Object {
        Object {
            mesh: MeshKind::Cube,
            transform: Mat4::from_translation(position),
            color: Vec3::ONE,
            selectable: true,
            lit: false,
        }
    }

    fn scene(kind: TileKind, height: f32) -> Scene {
        Scene::empty(Map::from_fn(|_, _| Tile { kind, height }))
    }

    #[test]
    fn picks_nearest_selectable_object() {
        let mut scene = scene(TileKind::Water, 0.0);
        let low = scene.add(cube(Vec3::Y * 1.0));
        let high = scene.add(cube(Vec3::Y * 5.0));
        let ray = Ray {
            origin: Vec3::Y * 10.0,
            direction: Vec3::NEG_Y,
        };
        assert_eq!(scene.pick_object(ray), Some(high));

        scene.objects.get_mut(&high).unwrap().selectable = false;
        assert_eq!(scene.pick_object(ray), Some(low));
    }

    #[test]
    fn tile_under_the_cursor_sees_walls() {
        use crate::world::area::Area;

        let mut scene = scene(TileKind::Grass, 0.0);
        // Луч сверху наискосок: проходит над клеткой (70, 64) и падает в (72, 64).
        let ray = Ray {
            origin: map::tile_center(70, 64) + Vec3::Y * 1.0 - Vec3::new(2.0, -1.0, 0.0),
            direction: Vec3::new(2.0, -1.0, 0.0),
        };
        assert_eq!(scene.tile_under(ray), Some((72, 64)));
        scene.build_now(Plan::walls(Area::between((70, 64), (70, 64))));
        assert_eq!(scene.tile_under(ray), Some((70, 64)));
    }

    /// Стена вдоль X. Щёлкаем по ней в разных местах, в том числе между
    /// столбами: курсор не должен проваливаться в комнату за стеной.
    #[test]
    fn wall_has_no_gaps_for_the_cursor() {
        use crate::world::area::Area;

        let mut scene = scene(TileKind::Grass, 0.0);
        scene.build_now(Plan::walls(Area::between((68, 64), (72, 64))));
        for step in 0..=20 {
            // От левого края клетки 69 до правого края клетки 71.
            let x = -0.45 + step as f32 * 0.145;
            let on_wall = map::tile_center(69, 64) + Vec3::new(x, 0.6, 0.23);
            let direction = Vec3::new(0.0, -1.0, -1.0);
            let ray = Ray {
                origin: on_wall - direction * 5.0,
                direction,
            };
            let tile = scene.tile_under(ray).unwrap();
            assert_eq!(tile, (69 + (x + 0.5).floor() as i32, 64), "{x}");
        }
    }

    /// Очаг на полу и на земле, под крышей и без: трава сквозь него не растёт.
    #[test]
    fn no_grass_grows_through_a_hearth() {
        use crate::world::area::Area;

        let mut scene = scene(TileKind::Grass, 0.3);
        let hearth = (62, 62);
        // С этого значения `scene.vert` прячет траву.
        let hides_grass = |scene: &Scene| scene.cover_mask()[62 * scene.map.side() + 62] > 175;
        assert!(!hides_grass(&scene));
        scene.build_now(Plan::single(Structure::Hearth, hearth));
        assert!(hides_grass(&scene), "на земле");
        scene.build_now(Plan::floor(Area::between((61, 61), (63, 63))));
        assert!(hides_grass(&scene), "на полу");
        let house = Area::between((60, 60), (64, 64));
        scene.build_now(Plan::walls(house));
        scene.build_now(Plan::roof(house));
        assert!(hides_grass(&scene), "в доме");
    }

    #[test]
    fn terrain_hides_objects() {
        let ray = Ray {
            origin: Vec3::new(0.3, 10.0, 0.3),
            direction: Vec3::NEG_Y,
        };
        let mut above = scene(TileKind::Rock, 2.0);
        let id = above.add(cube(Vec3::Y * 2.5));
        assert_eq!(above.pick_object(ray), Some(id));
        let mut inside = scene(TileKind::Rock, 4.0);
        inside.add(cube(Vec3::Y * 2.5));
        assert_eq!(inside.pick_object(ray), None);
    }

    #[test]
    fn things_on_the_ground_can_be_picked() {
        use crate::world::{area::Area, items::Item};

        let mut scene = scene(TileKind::Grass, 0.3);
        scene.bushes = Bushes::plant(&scene.map, 1, 5.0);
        let bush = scene.bushes.ripe().next().unwrap();
        let free = scene.map.land().map(|(x, z, _)| (x as i32, z as i32));
        let pile = free
            .skip(5000)
            .find(|&t| scene.bushes.get(t).is_none())
            .unwrap();
        scene.drop_items(pile, Item::Stone, 3);

        let look = |(x, z): TilePos| {
            let direction = Vec3::new(0.0, -1.0, -0.8);
            Ray {
                origin: map::tile_center(x, z).with_y(0.45) - direction * 8.0,
                direction,
            }
        };
        assert_eq!(scene.pick(look(bush)), Some(Selection::Bush(bush)));
        assert_eq!(scene.pick(look(pile)), Some(Selection::Pile(pile)));

        // Выбранное выделено, а когда его унесли, выбор снят.
        scene.selection = scene.pick(look(pile));
        assert!(scene.selection_ring().is_some());
        scene.piles.take(pile, Item::Stone, 3);
        scene.update_settlers(0.01);
        assert_eq!(scene.selection, None);

        // Стена перед кучей закрывает её от взгляда.
        scene.drop_items(pile, Item::Stone, 3);
        let front = (pile.0, pile.1 + 1);
        scene.build_now(Plan::walls(Area::between(front, front)));
        assert_eq!(scene.pick(look(pile)), Some(Selection::Tile(front)));
    }
}
