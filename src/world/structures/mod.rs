//! То, что строится по клеткам: стены, окна, двери, пол, мосты и факелы.

mod bridges;
mod design;
mod gloom;
mod light_mask;
mod parts;
mod roofs;
mod rooms;
mod wall_torches;

use std::{
    collections::{BTreeMap, BTreeSet},
    f32::consts::FRAC_PI_2,
};

use glam::Vec3;

use serde::{Deserialize, Serialize};

use super::{
    area::{SIDES, TilePos, offset},
    map::{Grid, Map, TileKind},
    picking::Aabb,
    scene::Object,
};
use bridges::Shore;
use rooms::Rooms;

pub use design::{Design, Material, Structure};
pub use light_mask::MASK_DETAIL;
pub use parts::open_door;
pub use roofs::RoofGroup;
pub use rooms::Room;

/// Размеры стены, как у моделей в `assets/blender/structures.py`.
const WALL_HEIGHT: f32 = 1.15;
const HALF_THICKNESS: f32 = 0.23;

/// В клетке два слоя: пол и то, что на нём стоит. Под стенами пола нет.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Structures {
    #[serde(with = "crate::save::pairs")]
    standing: BTreeMap<TilePos, Design>,
    /// Из чего пол в клетке.
    #[serde(with = "crate::save::pairs")]
    floors: BTreeMap<TilePos, Material>,
    /// Мосты над водой.
    #[serde(with = "crate::save::pairs")]
    bridges: BTreeMap<TilePos, Material>,
    /// Крыша над клеткой: третий слой, поверх стен и мебели.
    #[serde(with = "crate::save::pairs")]
    roofs: BTreeMap<TilePos, Material>,
    /// Факелы на стенах. Ключ это клетка, перед которой висит факел, а не стена.
    #[serde(with = "crate::save::pairs")]
    wall_torches: BTreeMap<TilePos, Material>,
    /// Скалы: к ним примыкают стены, и комнату они замыкают наравне со стенами.
    #[serde(skip)]
    rocks: BTreeSet<TilePos>,
    /// Клетки с водой: по ним мост узнаёт, где берег, а где нужны перила.
    #[serde(skip)]
    water: BTreeSet<TilePos>,
    #[serde(skip)]
    rooms: Rooms,
    /// Размер карты.
    #[serde(skip)]
    grid: Grid,
}

impl Structures {
    /// То, что стоит в клетке. Пол сюда не относится.
    pub fn standing(&self, tile: TilePos) -> Option<Structure> {
        self.standing_design(tile).map(|design| design.structure)
    }

    /// То же вместе с материалом.
    pub fn standing_design(&self, tile: TilePos) -> Option<Design> {
        self.standing.get(&tile).copied()
    }

    pub fn has_floor(&self, tile: TilePos) -> bool {
        self.floors.contains_key(&tile)
    }

    pub fn floor(&self, tile: TilePos) -> Option<Material> {
        self.floors.get(&tile).copied()
    }

    /// Из чего мост в клетке.
    pub fn bridge(&self, tile: TilePos) -> Option<Material> {
        self.bridges.get(&tile).copied()
    }

    /// Запоминает, где скалы и вода. Нужно один раз для новой карты.
    pub fn set_ground(&mut self, map: &Map) {
        self.grid = map.grid();
        let tiles = |fits: fn(TileKind) -> bool| {
            let tiles = map.tiles().filter(move |(.., tile)| fits(tile.kind));
            tiles.map(|(x, z, _)| (x as i32, z as i32)).collect()
        };
        self.rocks = tiles(|kind| kind == TileKind::Rock);
        self.water = tiles(TileKind::is_wet);
    }

    /// Скалу выкопали. Потом нужно вызвать `update_rooms`.
    pub fn remove_rock(&mut self, tile: TilePos) {
        self.rocks.remove(&tile);
    }

    /// После серии изменений нужно вызвать `update_rooms`.
    pub fn set(&mut self, tile: TilePos, design: impl Into<Design>) {
        let design = design.into();
        if design.structure == Structure::Floor {
            self.floors.insert(tile, design.material);
            return;
        }
        if design.structure == Structure::Bridge {
            self.bridges.insert(tile, design.material);
            return;
        }
        if design.structure == Structure::Roof {
            self.roofs.insert(tile, design.material);
            return;
        }
        if design.structure == Structure::WallTorch {
            self.wall_torches.insert(tile, design.material);
            return;
        }
        if design.structure.is_barrier() {
            self.floors.remove(&tile);
        }
        self.standing.insert(tile, design);
    }

    /// Сносит верхнее: крышу, потом факел на стене, потом то, что стоит в клетке, потом пол или мост.
    /// Возвращает то, что снёс.
    pub fn remove(&mut self, tile: TilePos) -> Option<Design> {
        if let Some(material) = self.roofs.remove(&tile) {
            return Some(Design {
                structure: Structure::Roof,
                material,
            });
        }
        if let Some(material) = self.wall_torches.remove(&tile) {
            return Some(wall_torch_of(material));
        }
        let standing = self.standing.remove(&tile);
        standing
            .or_else(|| self.floors.remove(&tile).map(floor_of))
            .or_else(|| self.bridges.remove(&tile).map(bridge_of))
    }

    /// Все постройки, кроме крыш: сначала пол, потом то, что на нём стоит.
    pub fn iter(&self) -> impl Iterator<Item = (TilePos, Design)> {
        let floors = self.floors.iter();
        let floors = floors.map(|(&tile, &material)| (tile, floor_of(material)));
        let standing = self.standing.iter().map(|(&tile, &what)| (tile, what));
        let bridges = self.bridges.iter();
        let bridges = bridges.map(|(&tile, &material)| (tile, bridge_of(material)));
        let torches = self.wall_torches.iter();
        let torches = torches.map(|(&tile, &material)| (tile, wall_torch_of(material)));
        floors.chain(bridges).chain(standing).chain(torches)
    }

    /// Блоки, по которым мышь попадает в стену, окно или дверь. Начало координат
    /// в середине клетки на земле. Блоков два: вдоль X и вдоль Z, и каждый
    /// тянется к тем соседям, с которыми стена соединена.
    pub fn pick_boxes(&self, tile: TilePos) -> [Aabb; 2] {
        let reach = |side| {
            let joined = self.joins_walls(offset(tile, side));
            if joined { 0.5 } else { HALF_THICKNESS }
        };
        [
            Aabb {
                min: Vec3::new(-reach((-1, 0)), 0.0, -HALF_THICKNESS),
                max: Vec3::new(reach((1, 0)), WALL_HEIGHT, HALF_THICKNESS),
            },
            Aabb {
                min: Vec3::new(-HALF_THICKNESS, 0.0, -reach((0, -1))),
                max: Vec3::new(HALF_THICKNESS, WALL_HEIGHT, reach((0, 1))),
            },
        ]
    }

    /// Куда направлены ноги у спящего в этой клетке. Изголовье кровати стоит
    /// у стены.
    pub fn bed_facing(&self, tile: TilePos) -> f32 {
        parts::bed_turns(tile, |tile| self.joins_walls(tile)) as f32 * FRAC_PI_2
    }

    /// Комната, в которой находится клетка. `None` на улице и в самой стене.
    pub fn room_at(&self, tile: TilePos) -> Option<&Room> {
        self.rooms.at(tile)
    }

    /// Все клетки под крышей.
    pub fn roofed(&self) -> impl Iterator<Item = TilePos> {
        self.roofs.keys().copied()
    }

    #[cfg(test)]
    pub fn rooms(&self) -> impl Iterator<Item = &Room> {
        self.rooms.iter()
    }

    pub fn update_rooms(&mut self) {
        self.rooms = Rooms::find(
            self.grid,
            |tile| self.standing_design(tile),
            |tile| self.rocks.contains(&tile),
            |tile| self.roof(tile),
            |tile| self.wall_torch(tile).is_some(),
        );
    }

    /// Горит ли свет хотя бы в одной комнате, куда выходит окно.
    fn window_is_lit(&self, tile: TilePos) -> bool {
        SIDES
            .iter()
            .filter_map(|&side| self.room_at(offset(tile, side)))
            .any(|room| room.torches > 0)
    }

    /// Насколько каждый участок карты задерживает свет (см. `light_mask`).
    pub fn light_mask(&self) -> Vec<u8> {
        light_mask::build(self)
    }

    /// Детали, из которых состоит постройка в клетке. `ground`: высота земли.
    /// `planned`: в этих клетках считаем, что стена уже стоит,
    /// а для моста уже лежит мост.
    pub fn planned_objects(
        &self,
        tile: TilePos,
        design: Design,
        ground: f32,
        planned: impl Fn(TilePos) -> bool,
    ) -> Vec<Object> {
        if design.structure == Structure::Bridge {
            let shore = |tile| self.shore(tile, &planned);
            return bridges::objects(tile, design.material, ground, shore);
        }
        if design.structure == Structure::WallTorch {
            let is_wall = |near| self.holds_torch(tile, near, &planned);
            return parts::objects(tile, design, ground, is_wall, |_| None);
        }
        let mut parts = parts::objects(
            tile,
            design,
            ground,
            |tile| planned(tile) || self.joins_walls(tile),
            |tile| self.floor(tile),
        );
        if design.structure == Structure::Window && self.window_is_lit(tile) {
            for part in &mut parts {
                part.lit = true;
            }
        }
        parts
    }

    /// Что видно с моста в этой стороне.
    fn shore(&self, tile: TilePos, planned: impl Fn(TilePos) -> bool) -> Shore {
        let is_outside = self.grid.index(tile).is_none();
        if self.bridges.contains_key(&tile) || planned(tile) {
            Shore::Bridge
        } else if is_outside || self.water.contains(&tile) {
            Shore::Water
        } else if self.rocks.contains(&tile) {
            Shore::Rock
        } else {
            Shore::Land
        }
    }

    /// Тянется ли к этой клетке соседняя стена: там преграда или скала.
    fn joins_walls(&self, tile: TilePos) -> bool {
        self.standing(tile).is_some_and(Structure::is_barrier) || self.rocks.contains(&tile)
    }
}

fn bridge_of(material: Material) -> Design {
    Design {
        structure: Structure::Bridge,
        material,
    }
}

fn wall_torch_of(material: Material) -> Design {
    Design {
        structure: Structure::WallTorch,
        material,
    }
}

fn floor_of(material: Material) -> Design {
    Design {
        structure: Structure::Floor,
        material,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::area::Area;

    #[test]
    fn layers() {
        let mut structures = Structures::default();
        let tile = (5, 5);
        structures.set(tile, Structure::Floor);
        structures.set(tile, Structure::Torch);
        assert!(structures.has_floor(tile), "факел стоит на полу");
        assert!(structures.remove(tile).is_some());
        assert!(structures.has_floor(tile), "сначала сносится факел");
        assert!(structures.remove(tile).is_some());
        assert!(structures.remove(tile).is_none(), "больше ничего нет");

        structures.set(tile, Structure::Floor);
        structures.set(tile, Structure::Wall);
        assert!(!structures.has_floor(tile));
    }

    #[test]
    fn window_glows_only_when_the_room_has_a_torch() {
        let mut structures = Structures::default();
        for tile in Area::between((10, 10), (14, 14)).outline() {
            structures.set(tile, Structure::Wall);
        }
        let window = (12, 10);
        structures.set(window, Structure::Window);
        // Факел снаружи окно не зажигает.
        structures.set((12, 8), Structure::Torch);
        structures.update_rooms();
        let lit = |structures: &Structures| {
            let parts =
                structures.planned_objects(window, Structure::Window.into(), 0.0, |_| false);
            parts.iter().any(|part| part.lit)
        };
        assert!(!lit(&structures));
        structures.set((12, 12), Structure::Torch);
        structures.update_rooms();
        assert!(lit(&structures));
    }
}
