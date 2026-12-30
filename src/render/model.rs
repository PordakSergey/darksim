//! Загрузка моделей из файлов glTF (.glb), сделанных в Blender.

use anyhow::{Context as _, Result, ensure};
use gltf::{Gltf, scene::Transform};

use super::mesh::{MeshData, Vertex};

// Файлы вшиты в программу: exe можно запускать из любой папки.
pub const SPRUCE: &[u8] = include_bytes!("../../assets/models/spruce.glb");
pub const DEAD_TREE: &[u8] = include_bytes!("../../assets/models/dead_tree.glb");
pub const GRASS_SHORT: &[u8] = include_bytes!("../../assets/models/grass_short.glb");
pub const GRASS_TALL: &[u8] = include_bytes!("../../assets/models/grass_tall.glb");
pub const REED: &[u8] = include_bytes!("../../assets/models/reed.glb");
pub const LILY: &[u8] = include_bytes!("../../assets/models/lily.glb");
pub const CURSED_TREE: &[u8] = include_bytes!("../../assets/models/cursed_tree.glb");
pub const SPRUCE_TALL: &[u8] = include_bytes!("../../assets/models/spruce_tall.glb");
pub const SPRUCE_YOUNG: &[u8] = include_bytes!("../../assets/models/spruce_young.glb");
pub const PINE: &[u8] = include_bytes!("../../assets/models/pine.glb");
pub const OAK: &[u8] = include_bytes!("../../assets/models/oak.glb");
pub const BIRCH: &[u8] = include_bytes!("../../assets/models/birch.glb");
pub const DEAD_TREE_TALL: &[u8] = include_bytes!("../../assets/models/dead_tree_tall.glb");
pub const BROKEN_TREE: &[u8] = include_bytes!("../../assets/models/broken_tree.glb");
pub const WALL_POST: &[u8] = include_bytes!("../../assets/models/wall_post.glb");
pub const WALL_ARM: &[u8] = include_bytes!("../../assets/models/wall_arm.glb");
pub const DOOR: &[u8] = include_bytes!("../../assets/models/door.glb");
pub const DOOR_LEAF: &[u8] = include_bytes!("../../assets/models/door_leaf.glb");
pub const WINDOW: &[u8] = include_bytes!("../../assets/models/window.glb");
pub const TORCH: &[u8] = include_bytes!("../../assets/models/torch.glb");
pub const BED: &[u8] = include_bytes!("../../assets/models/bed.glb");
pub const BLANKET: &[u8] = include_bytes!("../../assets/models/blanket.glb");
pub const BERRY_BUSH: &[u8] = include_bytes!("../../assets/models/berry_bush.glb");
pub const BERRIES: &[u8] = include_bytes!("../../assets/models/berries.glb");
pub const FLOOR: &[u8] = include_bytes!("../../assets/models/floor.glb");
pub const FLOOR_QUARTER: &[u8] = include_bytes!("../../assets/models/floor_quarter.glb");
pub const BRIDGE_DECK: &[u8] = include_bytes!("../../assets/models/bridge_deck.glb");
pub const BRIDGE_RAIL: &[u8] = include_bytes!("../../assets/models/bridge_rail.glb");
pub const BRIDGE_END: &[u8] = include_bytes!("../../assets/models/bridge_end.glb");
pub const STONE_BRIDGE_DECK: &[u8] = include_bytes!("../../assets/models/stone_bridge_deck.glb");
pub const STONE_BRIDGE_RAIL: &[u8] = include_bytes!("../../assets/models/stone_bridge_rail.glb");
pub const STONE_BRIDGE_END: &[u8] = include_bytes!("../../assets/models/stone_bridge_end.glb");
pub const STONE_WALL_POST: &[u8] = include_bytes!("../../assets/models/stone_wall_post.glb");
pub const STONE_WALL_ARM: &[u8] = include_bytes!("../../assets/models/stone_wall_arm.glb");
pub const STONE_FLOOR: &[u8] = include_bytes!("../../assets/models/stone_floor.glb");
pub const STONE_DOOR: &[u8] = include_bytes!("../../assets/models/stone_door.glb");
pub const STONE_WINDOW: &[u8] = include_bytes!("../../assets/models/stone_window.glb");
pub const WALL_TORCH: &[u8] = include_bytes!("../../assets/models/wall_torch.glb");
pub const STONE_WALL_TORCH: &[u8] = include_bytes!("../../assets/models/stone_wall_torch.glb");
pub const STONE_TORCH: &[u8] = include_bytes!("../../assets/models/stone_torch.glb");
pub const STONE_BED: &[u8] = include_bytes!("../../assets/models/stone_bed.glb");
pub const HEARTH: &[u8] = include_bytes!("../../assets/models/hearth.glb");
pub const STONE_HEARTH: &[u8] = include_bytes!("../../assets/models/stone_hearth.glb");
pub const CHIMNEY: &[u8] = include_bytes!("../../assets/models/chimney.glb");
pub const STONE_CHIMNEY: &[u8] = include_bytes!("../../assets/models/stone_chimney.glb");
pub const STONE_FLOOR_QUARTER: &[u8] =
    include_bytes!("../../assets/models/stone_floor_quarter.glb");
pub const SETTLER_ROD: &[u8] = include_bytes!("../../assets/models/settler_rod.glb");
pub const FISHING_FLOAT: &[u8] = include_bytes!("../../assets/models/fishing_float.glb");
pub const FISH_TRAY: &[u8] = include_bytes!("../../assets/models/fish_tray.glb");
pub const SETTLER_BODY: &[u8] = include_bytes!("../../assets/models/settler_body.glb");
pub const SETTLER_CLOAK: &[u8] = include_bytes!("../../assets/models/settler_cloak.glb");
pub const SETTLER_ARM: &[u8] = include_bytes!("../../assets/models/settler_arm.glb");
pub const SETTLER_LEG: &[u8] = include_bytes!("../../assets/models/settler_leg.glb");
pub const SETTLER_AXE: &[u8] = include_bytes!("../../assets/models/settler_axe.glb");
pub const SETTLER_HAMMER: &[u8] = include_bytes!("../../assets/models/settler_hammer.glb");
pub const LOG_PILE: &[u8] = include_bytes!("../../assets/models/log_pile.glb");
pub const STONE_PILE: &[u8] = include_bytes!("../../assets/models/stone_pile.glb");
pub const COAL_PILE: &[u8] = include_bytes!("../../assets/models/coal_pile.glb");
pub const IRON_PILE: &[u8] = include_bytes!("../../assets/models/iron_pile.glb");
pub const COPPER_PILE: &[u8] = include_bytes!("../../assets/models/copper_pile.glb");
pub const SILVER_PILE: &[u8] = include_bytes!("../../assets/models/silver_pile.glb");
pub const GOLD_PILE: &[u8] = include_bytes!("../../assets/models/gold_pile.glb");
pub const SETTLER_PICKAXE: &[u8] = include_bytes!("../../assets/models/settler_pickaxe.glb");
pub const BERRY_BASKET: &[u8] = include_bytes!("../../assets/models/berry_basket.glb");
pub const TURNIP_CRATE: &[u8] = include_bytes!("../../assets/models/turnip_crate.glb");
pub const CROP_PLOT: &[u8] = include_bytes!("../../assets/models/crop_plot.glb");
pub const CROP_SPROUTS: &[u8] = include_bytes!("../../assets/models/crop_sprouts.glb");
pub const CROP_LEAVES: &[u8] = include_bytes!("../../assets/models/crop_leaves.glb");
pub const CROP_ROOTS: &[u8] = include_bytes!("../../assets/models/crop_roots.glb");
pub const SETTLER_HOE: &[u8] = include_bytes!("../../assets/models/settler_hoe.glb");

/// Материалы с таким началом имени светятся только в темноте.
const LAMP_PREFIX: &str = "lamp_";

/// Что шейдер вырезает из карточки. Совпадает с `shaders/foliage.glsl`.
const NEEDLES: f32 = 1.0;
const LEAVES: f32 = 2.0;
/// Сердцевина лиственной кроны: пропадает вместе с листьями.
const CORE: f32 = 3.0;

/// Хвоя или листья, решает имя материала.
fn leaf_shape(material: &str) -> Option<f32> {
    let starts = |names: &[&str]| names.iter().any(|name| material.starts_with(name));
    if starts(&["needles", "pine"]) {
        Some(NEEDLES)
    } else if starts(&["oak", "birch", "leaves"]) {
        Some(LEAVES)
    } else {
        None
    }
}

/// Собирает все части модели в один меш. Текстур нет: цвет каждой части
/// берётся из её материала и записывается в вершины.
pub fn load(bytes: &[u8]) -> Result<MeshData> {
    let file = Gltf::from_slice(bytes)?;
    let blob = file.blob.as_deref();

    // Сдвиг или поворот объекта в Blender мы не читаем. Лучше сразу сообщить
    // об этом, чем потом искать, почему модель стоит криво.
    for node in file.nodes() {
        let identity = Transform::Matrix {
            matrix: glam::Mat4::IDENTITY.to_cols_array_2d(),
        };
        ensure!(
            node.transform().matrix() == identity.matrix(),
            "примените трансформации объекта в Blender (Ctrl+A)"
        );
    }

    let mut mesh = MeshData::default();
    for primitive in file.meshes().flat_map(|mesh| mesh.primitives()) {
        ensure!(
            primitive.mode() == gltf::mesh::Mode::Triangles,
            "модель должна состоять из треугольников"
        );
        let material = primitive.material();
        let [r, g, b, _] = material.pbr_metallic_roughness().base_color_factor();
        let glows = material
            .emissive_factor()
            .iter()
            .any(|&channel| channel > 0.0);
        let is_lamp = material
            .name()
            .is_some_and(|name| name.starts_with(LAMP_PREFIX));
        let glow = match (glows, is_lamp) {
            (false, _) => 0.0,
            (true, false) => 1.0,
            (true, true) => -1.0,
        };
        let color = [r, g, b, glow];

        let reader = primitive.reader(|_| blob);
        let positions = reader.read_positions().context("нет координат вершин")?;
        let normals = reader.read_normals().context("нет нормалей")?;
        let indices = reader.read_indices().context("нет индексов")?;

        // Индексы части считаются от её первой вершины, а меш общий.
        let first = mesh.vertices.len() as u32;
        mesh.vertices
            .extend(positions.zip(normals).map(|(position, normal)| Vertex {
                position,
                normal,
                color,
                leaf: [0.0; 3],
            }));
        let indices = indices.into_u32().map(|index| first + index);
        mesh.indices.extend(indices.clone());

        let shape = material.name().and_then(leaf_shape);
        if let (Some(shape), Some(places)) = (shape, reader.read_tex_coords(0)) {
            let vertices = &mut mesh.vertices[first as usize..];
            for (vertex, [u, v]) in vertices.iter_mut().zip(places.into_f32()) {
                // Номера карточек идут с единицы, у сердцевины кроны его нет.
                if u > 1.5 {
                    // glTF считает v сверху вниз, а Blender снизу вверх.
                    vertex.leaf = [u, 1.0 - v, shape];
                } else if shape == LEAVES {
                    vertex.leaf = [u, 1.0 - v, CORE];
                }
            }
            // Карточка тонкая, и видно её с обеих сторон, а изнанку треугольников
            // видеокарта не рисует. Добавляем такие же, но повёрнутые.
            let indices: Vec<u32> = indices.collect();
            for &[a, b, c] in indices.as_chunks::<3>().0 {
                if mesh.vertices[a as usize].leaf[2] == shape {
                    mesh.indices.extend([a, c, b]);
                }
            }
        }
    }
    ensure!(!mesh.indices.is_empty(), "модель пустая");
    put_optional_last(&mut mesh);
    Ok(mesh)
}

/// Ставит каждую вторую карточку с листьями в конец: чтобы крона стала реже,
/// достаточно нарисовать меньше индексов.
fn put_optional_last(mesh: &mut MeshData) {
    let vertices = &mesh.vertices;
    let is_optional = |triangle: &&[u32; 3]| {
        let [u, _, shape] = vertices[triangle[0] as usize].leaf;
        let is_card = shape == NEEDLES || shape == LEAVES;
        is_card && (u / 2.0) as u32 % 2 == 1
    };
    let triangles = mesh.indices.as_chunks::<3>().0.iter();
    let (optional, needed): (Vec<&[u32; 3]>, Vec<&[u32; 3]>) = triangles.partition(is_optional);
    let sorted = needed
        .iter()
        .chain(&optional)
        .flat_map(|triangle| **triangle);
    let sorted: Vec<u32> = sorted.collect();
    mesh.optional = optional.len() * 3;
    mesh.indices = sorted;
}

#[cfg(test)]
mod tests {
    use glam::Vec3;

    use super::*;
    use crate::world::MeshKind;

    const MODELS: [MeshKind; 18] = [
        MeshKind::Spruce,
        MeshKind::DeadTree,
        MeshKind::CursedTree,
        MeshKind::SpruceTall,
        MeshKind::SpruceYoung,
        MeshKind::Pine,
        MeshKind::Oak,
        MeshKind::Birch,
        MeshKind::DeadTreeTall,
        MeshKind::BrokenTree,
        MeshKind::WallPost,
        MeshKind::WallArm,
        MeshKind::Window,
        MeshKind::Door,
        MeshKind::StoneWindow,
        MeshKind::StoneDoor,
        MeshKind::StoneTorch,
        MeshKind::Torch,
    ];
    const TREES: usize = 10;

    #[test]
    fn trees_stand_on_the_ground_and_match_pick_boxes() {
        for &kind in &MODELS[..TREES] {
            let mesh = MeshData::new(kind).unwrap();
            let positions = || mesh.vertices.iter().map(|v| Vec3::from(v.position));
            let low = positions().reduce(Vec3::min).unwrap();
            let high = positions().reduce(Vec3::max).unwrap();
            // Корни немного уходят в землю, высота разумная.
            assert!((-0.2..=0.0).contains(&low.y), "{kind:?}: {low}");
            assert!(high.y > 0.9 && high.y < 2.9, "{kind:?}: {high}");

            let bounds = kind.pick_box();
            assert!(low.cmple(bounds.min).all(), "{kind:?}: {low}");
            assert!(high.cmpge(bounds.max).all(), "{kind:?}: {high}");
            assert!(bounds.max.y > high.y * 0.8, "{kind:?}: {high}");
        }
    }

    #[test]
    fn magic_always_glows_and_windows_only_at_night() {
        for kind in MODELS {
            let mesh = MeshData::new(kind).unwrap();
            let has = |glow| mesh.vertices.iter().any(|vertex| vertex.color[3] == glow);
            let burns = kind == MeshKind::CursedTree;
            assert_eq!(has(1.0), burns, "{kind:?}");
            let is_window = matches!(kind, MeshKind::Window | MeshKind::StoneWindow);
            assert_eq!(has(-1.0), is_window, "{kind:?}");
        }
    }

    /// Редкая листва: пропадает половина карточек, а ствол и сердцевина остаются.
    #[test]
    fn half_of_the_leaves_can_be_skipped() {
        let mesh = MeshData::new(MeshKind::Oak).unwrap();
        let is_card = |index: &&u32| mesh.vertices[**index as usize].leaf[2] == LEAVES;
        let (needed, optional) = mesh.indices.split_at(mesh.indices.len() - mesh.optional);
        assert!(optional.iter().all(|index| is_card(&index)));
        let left = needed.iter().filter(is_card).count();
        assert!(left.abs_diff(optional.len()) < 20, "{left}");
        assert!(needed.len() > left);
        assert_eq!(MeshData::new(MeshKind::WallPost).unwrap().optional, 0);
    }

    /// Поселенец проходит в дверь, а его части крепятся там, где ждёт игра.
    #[test]
    fn settler_parts_have_the_right_size() {
        let bounds = |kind| {
            let vertices = MeshData::new(kind).unwrap().vertices;
            let positions = || vertices.iter().map(|v| Vec3::from(v.position));
            let low = positions().reduce(Vec3::min).unwrap();
            (low, positions().reduce(Vec3::max).unwrap())
        };
        let (low, high) = bounds(MeshKind::SettlerBody);
        assert!(high.y < 1.0 && low.y > 0.2 && high.x < 0.3, "{low} {high}");
        let (sole, hip) = bounds(MeshKind::SettlerLeg);
        assert!((sole.y + 0.36).abs() < 0.01, "ступня на земле: {sole}");
        assert!(hip.y.abs() < 0.05, "начало координат в бедре: {hip}");
        let (_, shoulder) = bounds(MeshKind::SettlerArm);
        assert!(shoulder.y.abs() < 0.05, "и в плече: {shoulder}");
    }

    /// Детали стен не вылезают за свою клетку, а плечо доходит до её края.
    #[test]
    fn wall_parts_fit_the_tile() {
        for kind in [
            MeshKind::WallPost,
            MeshKind::WallArm,
            MeshKind::Window,
            MeshKind::Door,
            MeshKind::Torch,
            MeshKind::Bed,
            MeshKind::Blanket,
            MeshKind::BerryBush,
            MeshKind::Floor,
            MeshKind::StoneWallPost,
            MeshKind::StoneWallArm,
            MeshKind::StoneFloor,
            MeshKind::StoneDoor,
            MeshKind::StoneWindow,
            MeshKind::StoneTorch,
            MeshKind::StoneBed,
            MeshKind::Hearth,
            MeshKind::StoneHearth,
            MeshKind::CropPlot,
            MeshKind::CropLeaves,
        ] {
            for vertex in MeshData::new(kind).unwrap().vertices {
                let [x, _, z] = vertex.position;
                assert!(x.abs() < 0.52 && z.abs() < 0.52, "{kind:?}: {x} {z}");
            }
        }
        // Факел висит у соседней стены: её поверхность в 0,8 м от середины клетки.
        for torch in [MeshKind::WallTorch, MeshKind::StoneWallTorch] {
            let torch = MeshData::new(torch).unwrap();
            let far = torch.vertices.iter().map(|v| v.position[2]);
            assert!((-0.82..-0.77).contains(&far.clone().fold(0.0, f32::min)));
            assert!(far.fold(-1.0, f32::max) < -0.45, "клетка свободна");
        }
        for arm in [MeshKind::WallArm, MeshKind::StoneWallArm] {
            let arm = MeshData::new(arm).unwrap();
            let reach = arm.vertices.iter().map(|v| v.position[2]);
            assert!(reach.fold(0.0, f32::max) >= 0.499);
        }
    }
}
