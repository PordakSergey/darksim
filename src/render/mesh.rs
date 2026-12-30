//! Геометрия: вершины и треугольники.

use anyhow::Result;
use ash::vk;
use bytemuck::{Pod, Zeroable};
use glam::Vec3;

use super::{buffer::Buffer, context::Context, culling::Sphere, model};
use crate::world::MeshKind;

/// Вершина в том виде, в каком её читает видеокарта.
/// `repr(C)` запрещает Rust переставлять поля, `Pod` разрешает
/// смотреть на структуру как на набор байтов.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Vertex {
    pub position: [f32; 3],
    /// Нормаль: куда «смотрит» поверхность. Нужна для освещения.
    pub normal: [f32; 3],
    /// RGB и свечение: 0 обычная поверхность, 1 светится всегда (магия, огонь),
    /// -1 светится в темноте (окна).
    pub color: [f32; 4],
    /// Листва: место на карточке и что на ней вырезать (`model::leaf_shape`).
    /// У всего остального нули, а у скал и руды отрицательная пометка в конце (`terrain.rs`).
    pub leaf: [f32; 3],
}

/// Меш в обычной памяти.
#[derive(Default)]
pub struct MeshData {
    pub vertices: Vec<Vertex>,
    /// Каждые три индекса задают треугольник. Так общие вершины не повторяются.
    pub indices: Vec<u32>,
    /// Сколько индексов в конце можно не рисовать: это половина карточек с листьями.
    pub optional: usize,
}

impl MeshData {
    pub fn new(kind: MeshKind) -> Result<Self> {
        match kind {
            MeshKind::Cube => Ok(Self::cube()),
            MeshKind::Plane => Ok(Self::plane()),
            MeshKind::Spruce => model::load(model::SPRUCE),
            MeshKind::DeadTree => model::load(model::DEAD_TREE),
            MeshKind::CursedTree => model::load(model::CURSED_TREE),
            MeshKind::SpruceTall => model::load(model::SPRUCE_TALL),
            MeshKind::SpruceYoung => model::load(model::SPRUCE_YOUNG),
            MeshKind::Pine => model::load(model::PINE),
            MeshKind::Oak => model::load(model::OAK),
            MeshKind::Birch => model::load(model::BIRCH),
            MeshKind::DeadTreeTall => model::load(model::DEAD_TREE_TALL),
            MeshKind::BrokenTree => model::load(model::BROKEN_TREE),
            MeshKind::WallPost => model::load(model::WALL_POST),
            MeshKind::WallArm => model::load(model::WALL_ARM),
            MeshKind::Door => model::load(model::DOOR),
            MeshKind::DoorLeaf => model::load(model::DOOR_LEAF),
            MeshKind::Window => model::load(model::WINDOW),
            MeshKind::Torch => model::load(model::TORCH),
            MeshKind::Bed => model::load(model::BED),
            MeshKind::Blanket => model::load(model::BLANKET),
            MeshKind::BerryBush => model::load(model::BERRY_BUSH),
            MeshKind::Berries => model::load(model::BERRIES),
            MeshKind::Floor => model::load(model::FLOOR),
            MeshKind::FloorQuarter => model::load(model::FLOOR_QUARTER),
            MeshKind::StoneWallPost => model::load(model::STONE_WALL_POST),
            MeshKind::StoneWallArm => model::load(model::STONE_WALL_ARM),
            MeshKind::BridgeDeck => model::load(model::BRIDGE_DECK),
            MeshKind::BridgeRail => model::load(model::BRIDGE_RAIL),
            MeshKind::BridgeEnd => model::load(model::BRIDGE_END),
            MeshKind::StoneBridgeDeck => model::load(model::STONE_BRIDGE_DECK),
            MeshKind::StoneBridgeRail => model::load(model::STONE_BRIDGE_RAIL),
            MeshKind::StoneBridgeEnd => model::load(model::STONE_BRIDGE_END),
            MeshKind::StoneFloor => model::load(model::STONE_FLOOR),
            MeshKind::StoneFloorQuarter => model::load(model::STONE_FLOOR_QUARTER),
            MeshKind::StoneDoor => model::load(model::STONE_DOOR),
            MeshKind::StoneWindow => model::load(model::STONE_WINDOW),
            MeshKind::WallTorch => model::load(model::WALL_TORCH),
            MeshKind::StoneWallTorch => model::load(model::STONE_WALL_TORCH),
            MeshKind::StoneTorch => model::load(model::STONE_TORCH),
            MeshKind::StoneBed => model::load(model::STONE_BED),
            MeshKind::Hearth => model::load(model::HEARTH),
            MeshKind::StoneHearth => model::load(model::STONE_HEARTH),
            MeshKind::Snowflake => Ok(Self::snowflake()),
            MeshKind::GrassShort => model::load(model::GRASS_SHORT).map(Self::with_ground_light),
            MeshKind::GrassTall => model::load(model::GRASS_TALL).map(Self::with_ground_light),
            MeshKind::Reed => model::load(model::REED).map(Self::with_ground_light),
            MeshKind::Lily => model::load(model::LILY).map(Self::with_ground_light),
            MeshKind::SettlerBody => model::load(model::SETTLER_BODY),
            MeshKind::SettlerCloak => model::load(model::SETTLER_CLOAK),
            MeshKind::SettlerArm => model::load(model::SETTLER_ARM),
            MeshKind::SettlerLeg => model::load(model::SETTLER_LEG),
            MeshKind::SettlerAxe => model::load(model::SETTLER_AXE),
            MeshKind::SettlerHammer => model::load(model::SETTLER_HAMMER),
            MeshKind::SettlerPickaxe => model::load(model::SETTLER_PICKAXE),
            MeshKind::SettlerHoe => model::load(model::SETTLER_HOE),
            MeshKind::SettlerRod => model::load(model::SETTLER_ROD),
            MeshKind::FishingFloat => model::load(model::FISHING_FLOAT),
            MeshKind::FishTray => model::load(model::FISH_TRAY),
            MeshKind::LogPile => model::load(model::LOG_PILE),
            MeshKind::BerryBasket => model::load(model::BERRY_BASKET),
            MeshKind::TurnipCrate => model::load(model::TURNIP_CRATE),
            MeshKind::CropPlot => model::load(model::CROP_PLOT),
            MeshKind::CropSprouts => model::load(model::CROP_SPROUTS),
            MeshKind::CropLeaves => model::load(model::CROP_LEAVES),
            MeshKind::CropRoots => model::load(model::CROP_ROOTS),
            MeshKind::StonePile => model::load(model::STONE_PILE),
            MeshKind::CoalPile => model::load(model::COAL_PILE),
            MeshKind::IronPile => model::load(model::IRON_PILE),
            MeshKind::CopperPile => model::load(model::COPPER_PILE),
            MeshKind::SilverPile => model::load(model::SILVER_PILE),
            MeshKind::GoldPile => model::load(model::GOLD_PILE),
        }
    }

    /// Направляет все нормали вверх: трава освещается так же, как земля под
    /// ней. Иначе повёрнутые от солнца травинки торчали бы чёрными штрихами.
    fn with_ground_light(mut self) -> Self {
        for vertex in &mut self.vertices {
            vertex.normal = Vec3::Y.to_array();
        }
        self
    }

    pub fn is_leafy(&self) -> bool {
        self.vertices.iter().any(|vertex| vertex.leaf[2] > 0.0)
    }

    fn cube() -> Self {
        let (x, y, z) = (Vec3::X, Vec3::Y, Vec3::Z);
        let mut mesh = Self::default();
        // У каждой грани свои 4 вершины: нормали на рёбрах у граней разные.
        for (u, v) in [(y, z), (z, y), (z, x), (x, z), (x, y), (y, x)] {
            mesh.add_square(u.cross(v) * 0.5, u, v);
        }
        mesh
    }

    /// Хлопок снега: крошечный восьмигранник.
    fn snowflake() -> Self {
        const SIZE: f32 = 0.018;
        let mut mesh = Self::default();
        for (x, y, z) in [
            (1.0, 1.0, 1.0),
            (-1.0, 1.0, 1.0),
            (1.0, -1.0, 1.0),
            (-1.0, -1.0, 1.0),
            (1.0, 1.0, -1.0),
            (-1.0, 1.0, -1.0),
            (1.0, -1.0, -1.0),
            (-1.0, -1.0, -1.0),
        ] {
            let first = mesh.vertices.len() as u32;
            for position in [[x, 0.0, 0.0], [0.0, y, 0.0], [0.0, 0.0, z]] {
                mesh.vertices.push(Vertex {
                    position: position.map(|v: f32| v * SIZE),
                    normal: Vec3::new(x, y, z).normalize().to_array(),
                    color: [0.62, 0.66, 0.74, 0.0],
                    leaf: [0.0; 3],
                });
            }
            // Порядок вершин зависит от того, сколько осей отражено.
            let order = if x * y * z > 0.0 {
                [0, 1, 2]
            } else {
                [0, 2, 1]
            };
            mesh.indices.extend(order.map(|index| first + index));
        }
        mesh
    }

    fn plane() -> Self {
        let mut mesh = Self::default();
        mesh.add_square(Vec3::ZERO, Vec3::Z, Vec3::X);
        mesh
    }

    /// Квадрат 1×1 со сторонами вдоль `u` и `v`. Смотрит в сторону `u × v`:
    /// оттуда его вершины идут против часовой стрелки. По этому порядку
    /// видеокарта отличает лицевую сторону от изнанки.
    fn add_square(&mut self, center: Vec3, u: Vec3, v: Vec3) {
        let first = self.vertices.len() as u32;
        let normal = u.cross(v).to_array();
        for corner in [-u - v, u - v, u + v, v - u] {
            self.vertices.push(Vertex {
                position: (center + corner * 0.5).to_array(),
                normal,
                // Белый: цвет задаёт сам объект.
                color: [1.0, 1.0, 1.0, 0.0],
                leaf: [0.0; 3],
            });
        }
        self.indices
            .extend([0, 1, 2, 0, 2, 3].map(|index| first + index));
    }
}

/// Меш в памяти видеокарты.
pub struct GpuMesh {
    pub vertices: Buffer,
    pub indices: Buffer,
    pub index_count: u32,
    /// Сколько индексов рисовать, когда игрок выбрал редкую листву.
    pub sparse_count: u32,
    /// Есть ли листва: её тень рисуется с просветами.
    pub is_leafy: bool,
    /// Шар вокруг меша: по нему решаем, попал ли он в кадр.
    pub bounds: Sphere,
}

impl GpuMesh {
    pub fn upload(ctx: &mut Context, pool: vk::CommandPool, data: &MeshData) -> Result<Self> {
        Ok(Self {
            vertices: Buffer::upload(
                ctx,
                pool,
                "вершины",
                &data.vertices,
                vk::BufferUsageFlags::VERTEX_BUFFER,
            )?,
            indices: Buffer::upload(
                ctx,
                pool,
                "индексы",
                &data.indices,
                vk::BufferUsageFlags::INDEX_BUFFER,
            )?,
            index_count: data.indices.len() as u32,
            sparse_count: (data.indices.len() - data.optional) as u32,
            is_leafy: data.is_leafy(),
            bounds: Sphere::around(data.vertices.iter().map(|v| Vec3::from(v.position))),
        })
    }

    pub fn destroy(&mut self, ctx: &mut Context) {
        self.vertices.destroy(ctx);
        self.indices.destroy(ctx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::Tuft;

    #[test]
    fn sizes() {
        let cube = MeshData::new(MeshKind::Cube).unwrap();
        assert_eq!((cube.vertices.len(), cube.indices.len()), (24, 36));
        let plane = MeshData::new(MeshKind::Plane).unwrap();
        assert_eq!((plane.vertices.len(), plane.indices.len()), (4, 6));
    }

    /// Порядок вершин каждого треугольника должен соответствовать нормали,
    /// иначе грань исчезнет из-за отсечения изнанки.
    #[test]
    fn winding_matches_normals() {
        // У травы нормали намеренно не совпадают с гранями.
        let is_grass = |kind| Tuft::KINDS.contains(&kind);
        for kind in MeshKind::ALL.into_iter().filter(|&kind| !is_grass(kind)) {
            let mesh = MeshData::new(kind).unwrap();
            // Листва освещена как мягкий объём: у сердцевины нормали сглажены, а
            // карточки видны с обеих сторон.
            let least = if mesh.is_leafy() { 0.0 } else { 0.99 };
            for triangle in mesh.indices.chunks(3) {
                let [a, b, c] = [0, 1, 2].map(|i| mesh.vertices[triangle[i] as usize]);
                let [pa, pb, pc] = [a, b, c].map(|v| Vec3::from(v.position));
                if a.leaf[2] > 0.0 {
                    continue;
                }
                let winding = (pb - pa).cross(pc - pa).normalize();
                assert!(winding.dot(Vec3::from(a.normal)) > least, "{kind:?}");
            }
        }
    }

    #[test]
    fn cube_normals_point_outward() {
        for vertex in MeshData::new(MeshKind::Cube).unwrap().vertices {
            assert!(Vec3::from(vertex.position).dot(Vec3::from(vertex.normal)) > 0.0);
        }
    }

    #[test]
    fn plane_faces_up() {
        for vertex in MeshData::new(MeshKind::Plane).unwrap().vertices {
            assert_eq!(vertex.normal, [0.0, 1.0, 0.0]);
        }
    }
}
