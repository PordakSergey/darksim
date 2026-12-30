//! Карта в памяти видеокарты: одна большая поверхность из `Relief`.
//!
//! Поверхность гладкая: нормали у соседних треугольников общие. Трещины, слои
//! и руду на скалах рисует `shaders/rock.glsl`, а гранёные здесь только
//! отдельные камни.
//!
//! Лежит в памяти видеокарты постоянно и поделена на куски: когда поселенец
//! выкопал клетку скалы, заменяются только куски рядом с ней.

use std::{collections::BTreeSet, ops::Range};

use anyhow::Result;
use ash::vk;
use glam::{Mat4, Vec3};

use super::{
    buffer::Buffer,
    context::Context,
    geometry::{Instance, Surface},
    mesh::{GpuMesh, MeshData, Vertex},
};
use crate::world::{
    TilePos,
    map::{CHANGE_RADIUS, DETAIL, Map, Ore, Relief, TileKind},
    random,
};

/// Дно глубже этого под водой не видно, его не рисуем.
const HIDDEN_DEPTH: f32 = -0.12;
/// Сколько камней пытаемся положить у подножия на каждую клетку скалы.
const STONES_PER_TILE: u32 = 7;
/// Ниже этого кусков руды нет: там подножие скалы, похожее на землю.
const ORE_FROM: f32 = 0.45;
/// Пометки в конце `Vertex::leaf`, их читает `shaders/scene.frag`.
/// Кусок руды: проступает сквозь снег.
const ORE_NUGGET: f32 = -1.0;
/// Поверхность скалы: перед пометкой лежит, сколько здесь руды и какая.
const ROCK_FACE: f32 = -2.0;
const NUGGETS_PER_TILE: u32 = 3;

/// Сторона куска в клетках.
const CHUNK: usize = 16;

/// Кусков в стороне карты.
fn chunks_along(map_side: usize) -> usize {
    map_side.div_ceil(CHUNK)
}

pub struct Terrain {
    /// Строка за строкой. `None`, где одно море: пустых буферов в Vulkan не бывает.
    chunks: Vec<Option<GpuMesh>>,
    /// Один неподвижный «объект»: поверхность уже в координатах мира.
    pub instance: Buffer,
}

impl Terrain {
    pub fn upload(ctx: &mut Context, pool: vk::CommandPool, chunks: &[MeshData]) -> Result<Self> {
        let chunks = chunks
            .iter()
            .map(|chunk| upload_chunk(ctx, pool, chunk))
            .collect::<Result<_>>()?;
        let instance = [Instance::solid(Mat4::IDENTITY, Vec3::ONE, Surface::Ground)];
        let usage = vk::BufferUsageFlags::VERTEX_BUFFER;
        Ok(Self {
            chunks,
            instance: Buffer::upload(ctx, pool, "земля", &instance, usage)?,
        })
    }

    /// Заменяет куски, на которых видно изменения в этих клетках.
    /// Видеокарта не должна рисовать в этот момент.
    pub fn update(
        &mut self,
        ctx: &mut Context,
        pool: vk::CommandPool,
        map: &Map,
        relief: &Relief,
        tiles: &[TilePos],
    ) -> Result<()> {
        for index in changed_chunks(tiles, map.side()) {
            let fresh = upload_chunk(ctx, pool, &build_chunk(map, relief, index))?;
            if let Some(mut old) = std::mem::replace(&mut self.chunks[index], fresh) {
                old.destroy(ctx);
            }
        }
        Ok(())
    }

    pub fn meshes(&self) -> impl Iterator<Item = &GpuMesh> {
        self.chunks.iter().flatten()
    }

    pub fn destroy(&mut self, ctx: &mut Context) {
        for chunk in self.chunks.iter_mut().flatten() {
            chunk.destroy(ctx);
        }
        self.instance.destroy(ctx);
    }
}

/// Сколько кусков в карте с такой стороной.
pub fn chunk_count(map_side: usize) -> usize {
    chunks_along(map_side).pow(2)
}

/// Считает один кусок. Видеокарта для этого не нужна.
pub fn build_chunk(map: &Map, relief: &Relief, index: usize) -> MeshData {
    let row = chunks_along(map.side());
    let (x, z) = (index % row * CHUNK, index / row * CHUNK);
    build_mesh(map, relief, x..x + CHUNK, z..z + CHUNK)
}

fn upload_chunk(
    ctx: &mut Context,
    pool: vk::CommandPool,
    mesh: &MeshData,
) -> Result<Option<GpuMesh>> {
    if mesh.indices.is_empty() {
        return Ok(None);
    }
    GpuMesh::upload(ctx, pool, mesh).map(Some)
}

/// Номера кусков, до которых дотянулись изменения рельефа.
fn changed_chunks(tiles: &[TilePos], map_side: usize) -> BTreeSet<usize> {
    // Ещё одна клетка: нормали и подробность сетки зависят от соседей.
    let radius = CHANGE_RADIUS + 1;
    let chunk = |tile: i32| tile.clamp(0, map_side as i32 - 1) as usize / CHUNK;
    let range = |tile: i32| chunk(tile - radius)..=chunk(tile + radius);
    let mut chunks = BTreeSet::new();
    for &(x, z) in tiles {
        for row in range(z) {
            chunks.extend(range(x).map(|column| row * chunks_along(map_side) + column));
        }
    }
    chunks
}

/// Посреди ровного луга хватает одного квадрата на клетку, а там, где рядом
/// что-то другое, клетка делится на `DETAIL` × `DETAIL`.
fn build_mesh(map: &Map, relief: &Relief, xs: Range<usize>, zs: Range<usize>) -> MeshData {
    let mut mesh = MeshData::default();
    let inside = |&(x, z, _): &(usize, usize, _)| xs.contains(&x) && zs.contains(&z);
    for (x, z, tile) in map.tiles().filter(inside) {
        if tile.kind == TileKind::Rock {
            add_rock(&mut mesh, map, relief, x, z);
            continue;
        }
        add_river_stones(&mut mesh, relief, tile.kind, x, z);
        // Лёгкая «шахматная доска», чтобы были видны границы клеток.
        // На песке её нет: пляж должен выглядеть цельным.
        let is_dark = (x + z) % 2 == 1 && matches!(tile.kind, TileKind::Grass | TileKind::Forest);
        let shade = if is_dark { 0.94 } else { 1.0 };
        let step = if is_uniform(map, x, z) { DETAIL } else { 1 };
        for dz in (0..DETAIL).step_by(step) {
            for dx in (0..DETAIL).step_by(step) {
                let corner = (x * DETAIL + dx, z * DETAIL + dz);
                add_ground(&mut mesh, relief, corner, step, shade);
            }
        }
    }
    mesh
}

/// Одинаковы ли клетка и все её соседи.
fn is_uniform(map: &Map, x: usize, z: usize) -> bool {
    let kind = |dx, dz| {
        map.get(x as i32 + dx, z as i32 + dz)
            .map_or(TileKind::Water, |tile| tile.kind)
    };
    let here = kind(0, 0);
    // Пляж заходит в воду дальше чем на клетку, поэтому воду проверяем шире.
    let radius = if here.is_wet() { 2 } else { 1 };
    (-radius..=radius).all(|dz| (-radius..=radius).all(|dx| kind(dx, dz) == here))
}

/// Углы квадрата против часовой стрелки, если смотреть сверху.
fn corners((x, z): (usize, usize), step: usize) -> [(usize, usize); 4] {
    [(x, z), (x, z + step), (x + step, z + step), (x + step, z)]
}

/// Гладкий кусок земли: нормали общие с соседями.
fn add_ground(
    mesh: &mut MeshData,
    relief: &Relief,
    corner: (usize, usize),
    step: usize,
    shade: f32,
) {
    let corners = corners(corner, step);
    let is_hidden = |&(x, z): &(usize, usize)| relief.height(x, z) < HIDDEN_DEPTH;
    if corners.iter().all(is_hidden) {
        return;
    }
    let first = mesh.vertices.len() as u32;
    for (x, z) in corners {
        mesh.vertices.push(Vertex {
            position: relief.position(x, z).to_array(),
            normal: relief.normal(x, z).to_array(),
            color: (relief.color(x, z) * shade).extend(0.0).to_array(),
            leaf: [0.0; 3],
        });
    }
    mesh.indices
        .extend([0, 1, 2, 0, 2, 3].map(|index| first + index));
}

/// Клетка скалы: гладкая поверхность и камни у подножия.
fn add_rock(mesh: &mut MeshData, map: &Map, relief: &Relief, x: usize, z: usize) {
    let ore = map.ore((x as i32, z as i32));
    let first = mesh.vertices.len() as u32;
    for dz in 0..=DETAIL {
        for dx in 0..=DETAIL {
            let (px, pz) = (x * DETAIL + dx, z * DETAIL + dz);
            let share = ore.map_or(0.0, |ore| ore_share(map, ore, (x, z), (dx, dz)));
            // Вид руды один на всю клетку, поэтому между вершинами не меняется.
            let kind = ore.map_or(0.0, |ore| ore as u8 as f32);
            mesh.vertices.push(Vertex {
                position: relief.position(px, pz).to_array(),
                normal: relief.normal(px, pz).to_array(),
                color: relief.color(px, pz).extend(0.0).to_array(),
                leaf: [share, kind, ROCK_FACE],
            });
        }
    }
    let row = DETAIL as u32 + 1;
    for dz in 0..DETAIL {
        for dx in 0..DETAIL {
            let corners = corners((dx, dz), 1);
            let [a, b, c, d] = corners.map(|(dx, dz)| first + dz as u32 * row + dx as u32);
            let place = |index: u32| Vec3::from(mesh.vertices[index as usize].position);
            // Режем квадрат по той диагонали, что короче: так склон ровнее.
            let is_ac = place(a).distance_squared(place(c)) < place(b).distance_squared(place(d));
            mesh.indices.extend(if is_ac {
                [a, b, c, a, c, d]
            } else {
                [a, b, d, b, c, d]
            });
        }
    }

    for number in 0..STONES_PER_TILE {
        let chance = |salt| random(9, x, z, number * 10 + salt);
        let steps = |value: f32| (value * DETAIL as f32) as usize;
        let place = (x * DETAIL + steps(chance(0)), z * DETAIL + steps(chance(1)));
        // Камень лежит только на ровном месте под стеной, то есть там, где
        // скала ещё не поднялась. Наружу, на луг, камни не выкатываем:
        // там могут построить дом.
        let center = relief.position(place.0, place.1);
        let is_foot = center.y > 0.2 && center.y < 0.36;
        if is_foot && chance(2) < 0.7 {
            let size = 0.05 + 0.13 * chance(3) * chance(4);
            add_stone(mesh, relief, center, size, Paint::Stone, |salt| {
                chance(5 + salt % 5)
            });
        }
    }
    if let Some(ore) = ore {
        add_nuggets(mesh, relief, ore, x, z);
    }
}

/// Сколько руды в точке клетки: 1 внутри залежи, 0 на границе с пустой породой.
/// Поэтому жила сходит на нет, а не обрывается по краю клетки.
fn ore_share(map: &Map, ore: Ore, (x, z): (usize, usize), (dx, dz): (usize, usize)) -> f32 {
    let mut share: f32 = 1.0;
    for (side_x, side_z) in (-1..=1).flat_map(|x| (-1..=1).map(move |z| (x, z))) {
        if map.ore((x as i32 + side_x, z as i32 + side_z)) == Some(ore) {
            continue;
        }
        // Расстояние от точки до этой соседней клетки, в долях клетки.
        let away = |side: i32, d: usize| match side {
            -1 => d as f32 / DETAIL as f32,
            1 => 1.0 - d as f32 / DETAIL as f32,
            _ => 0.0,
        };
        let distance = away(side_x, dx).hypot(away(side_z, dz));
        share = share.min(distance / 0.45);
    }
    share
}

/// Куски руды торчат из скалы: так её видно и сбоку, и из-под снега.
fn add_nuggets(mesh: &mut MeshData, relief: &Relief, ore: Ore, x: usize, z: usize) {
    for number in 0..NUGGETS_PER_TILE {
        let chance = |salt| random(33, x, z, number * 20 + salt);
        // Не у края клетки: кусок не должен висеть над соседней, выкопанной.
        let steps = |value: f32| 1 + (value * (DETAIL - 1) as f32) as usize;
        let place = (x * DETAIL + steps(chance(0)), z * DETAIL + steps(chance(1)));
        let center = relief.position(place.0, place.1);
        if center.y > ORE_FROM {
            let size = 0.09 + 0.09 * chance(2);
            let paint = Paint::Ore(ore.color() * (0.8 + 0.5 * chance(3)));
            add_stone(mesh, relief, center, size, paint, |salt| chance(5 + salt));
        }
    }
}

/// Камни в реке: на броде из них тропа, на стремнине изредка валун.
fn add_river_stones(mesh: &mut MeshData, relief: &Relief, kind: TileKind, x: usize, z: usize) {
    let (count, share, size) = match kind {
        TileKind::Ford => (6, 0.85, 0.15),
        TileKind::River => (1, 0.14, 0.22),
        _ => return,
    };
    for number in 0..count {
        let chance = |salt| random(12, x, z, number * 10 + salt);
        if chance(2) > share {
            continue;
        }
        let steps = |value: f32| (value * DETAIL as f32) as usize;
        let place = (x * DETAIL + steps(chance(0)), z * DETAIL + steps(chance(1)));
        let center = relief.position(place.0, place.1).with_y(-0.05);
        let size = size * (0.6 + 0.6 * chance(3));
        add_stone(mesh, relief, center, size, Paint::Stone, |salt| {
            chance(5 + salt % 5)
        });
    }
}

/// Чем покрашена грань.
#[derive(Clone, Copy)]
enum Paint {
    /// Отдельный камень.
    Stone,
    Ore(Vec3),
}

/// Треугольник со своей нормалью и своим цветом.
fn add_facet(mesh: &mut MeshData, relief: &Relief, points: [Vec3; 3], paint: Paint) {
    let [a, b, c] = points;
    let normal = (b - a).cross(c - a).normalize_or(Vec3::Y);
    let center = (a + b + c) / 3.0;
    let color = match paint {
        Paint::Stone => relief.stone_color(center, normal),
        Paint::Ore(color) => color,
    };
    let is_ore = matches!(paint, Paint::Ore(_));
    let leaf = [0.0, 0.0, if is_ore { ORE_NUGGET } else { 0.0 }];
    let first = mesh.vertices.len() as u32;
    for point in points {
        mesh.vertices.push(Vertex {
            position: point.to_array(),
            normal: normal.to_array(),
            color: color.extend(0.0).to_array(),
            leaf,
        });
    }
    mesh.indices.extend([first, first + 1, first + 2]);
}

/// Угловатый камень: восьмигранник с неровными вершинами.
fn add_stone(
    mesh: &mut MeshData,
    relief: &Relief,
    center: Vec3,
    size: f32,
    paint: Paint,
    chance: impl Fn(u32) -> f32,
) {
    let stretch = |salt| size * (0.75 + 0.7 * chance(salt));
    // Вокруг камня по часовой, если смотреть сверху, плюс верх. Низ в земле.
    let turn = chance(1) * std::f32::consts::TAU;
    let ring: [Vec3; 5] = std::array::from_fn(|i| {
        let angle = turn + i as f32 / 5.0 * std::f32::consts::TAU;
        let radius = stretch(i as u32);
        center + Vec3::new(angle.sin() * radius, size * 0.25, angle.cos() * radius)
    });
    let lean = Vec3::new(chance(2) - 0.5, 0.0, chance(3) - 0.5) * size;
    let top = center + lean + Vec3::Y * stretch(4) * 1.1;
    for i in 0..5 {
        let (a, b) = (ring[i], ring[(i + 1) % 5]);
        let down = Vec3::NEG_Y * size;
        add_facet(mesh, relief, [a, b, top], paint);
        add_facet(mesh, relief, [a + down, b + down, b], paint);
        add_facet(mesh, relief, [a + down, b, a], paint);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::map::{MAP_SIZE, generate};

    /// Земля без щелей: у соседних клеток общие края совпадают, даже если
    /// одна клетка подробная, а другая из одного квадрата.
    #[test]
    fn ground_has_no_cracks() {
        let map = generate(1, Default::default());
        let relief = Relief::new(&map);
        let is_plain = |x: usize, z: usize| {
            let kind = map.get(x as i32, z as i32).unwrap().kind;
            kind != TileKind::Rock && !kind.is_wet() && is_uniform(&map, x, z)
        };
        let mut checked = 0;
        for z in 1..MAP_SIZE - 1 {
            for x in (1..MAP_SIZE - 1).filter(|&x| is_plain(x, z)) {
                let corner = relief.height(x * DETAIL, z * DETAIL);
                for i in 0..=DETAIL {
                    for (dx, dz) in [(i, 0), (i, DETAIL), (0, i), (DETAIL, i)] {
                        let height = relief.height(x * DETAIL + dx, z * DETAIL + dz);
                        assert!((height - corner).abs() < 1e-3, "{x} {z}");
                        checked += 1;
                    }
                }
            }
        }
        assert!(checked > 10_000);
    }

    /// Все грани смотрят наружу, иначе в поверхности были бы дыры.
    #[test]
    fn surface_faces_out_and_stays_light() {
        let map = generate(1, Default::default());
        let mesh = build_mesh(&map, &Relief::new(&map), 0..MAP_SIZE, 0..MAP_SIZE);
        let (mut down, mut total) = (0, 0);
        for triangle in mesh.indices.chunks(3) {
            let [a, b, c] = [0, 1, 2].map(|i| mesh.vertices[triangle[i] as usize]);
            let [pa, pb, pc] = [a, b, c].map(|vertex| Vec3::from(vertex.position));
            let winding = (pb - pa).cross(pc - pa);
            // У гладкой поверхности нормаль общая с соседями и на изломе может
            // отклониться далеко, поэтому проверяем только, что грань сверху.
            let is_smooth = a.normal != b.normal || b.normal != c.normal;
            if is_smooth {
                assert!(winding.y >= -1e-6);
            } else {
                assert!(winding.dot(Vec3::from(a.normal)) >= 0.0);
            }
            assert!(pa.abs().max_element() <= MAP_SIZE as f32);
            down += usize::from(winding.y < -1e-6);
            total += 1;
        }
        // Нижние грани бывают только у наклонившихся камней.
        assert!(down * 50 < total, "{down} из {total}");
        assert!(total < 16 * MAP_SIZE * MAP_SIZE, "{total}");
    }

    /// Цвета руды записаны дважды: здесь для кусков и в шейдере для жил.
    #[test]
    fn ore_colors_match_the_shader() {
        let shader = include_str!("../../shaders/rock.glsl");
        let table = shader.split("ORE_COLORS[5] = vec3[](").nth(1).unwrap();
        let mut colors = table.split("vec3(").skip(1);
        for (number, ore) in Ore::ALL.into_iter().enumerate() {
            assert_eq!(ore as usize, number);
            let color = colors.next().unwrap().split(')').next().unwrap();
            let color: Vec<f32> = color.split(", ").map(|v| v.parse().unwrap()).collect();
            assert_eq!(color, ore.color().to_array(), "{ore:?}");
        }
    }

    #[test]
    fn only_nearby_chunks_change() {
        assert_eq!(
            changed_chunks(&[(24, 24)], MAP_SIZE).len(),
            1,
            "посередине куска"
        );
        assert_eq!(changed_chunks(&[(33, 24)], MAP_SIZE).len(), 2, "у границы");
        assert_eq!(
            changed_chunks(&[(32, 32), (31, 31)], MAP_SIZE).len(),
            4,
            "на углу"
        );
        assert_eq!(
            changed_chunks(&[(0, 0)], MAP_SIZE).len(),
            1,
            "за краем карты кусков нет"
        );
    }
}
