//! Крыши: скаты над каждым домом.
//!
//! Модели у крыши нет, форма получается из расстояния до её края: чем дальше
//! от края, тем выше. Над прямоугольным домом так сама выходит обычная
//! четырёхскатная крыша, а над углом сами появляются ендовы.

use std::{collections::BTreeMap, time::Instant};

use anyhow::Result;
use ash::vk;
use glam::{Mat4, Vec3};

use super::{
    context::Context,
    geometry::{Instance, Surface},
    mesh::{GpuMesh, MeshData, Vertex},
    model,
};
use crate::world::{
    Material, RoofGroup, Scene, Structure, TilePos,
    map::{PLAIN_HEIGHT, tile_corner},
};

/// Высота края над землёй: чуть выше стен.
const EAVES: f32 = 1.20;
/// На сколько метров поднимается на каждый метр.
const SLOPE: f32 = 0.55;
/// Выше этого крыша большого дома становится плоской, метры от края.
const DEEPEST: f32 = 3.5;
/// Край отступает от границы клетки внутрь, чтобы не закрывать окна сверху.
const INSET: f32 = 0.16;
/// Толщина доски по краю.
const EDGE: f32 = 0.09;
/// Точек в стороне клетки. Половинки нужны, чтобы у дома нечётной ширины
/// конёк был ровно посередине.
const DETAIL: usize = 2;

/// За сколько секунд крыша растворяется и возвращается.
const FADE_TIME: f32 = 0.18;

/// Верх трубы над скатом, как у моделей в `assets/blender/structures.py`.
const CHIMNEY_TOP: f32 = 0.72;

#[derive(Clone, Copy, PartialEq)]
struct Chimney {
    /// Из чего очаг под ней: из того же и труба.
    material: Material,
    /// Точка на скате.
    base: Vec3,
}

struct Roof {
    tiles: RoofGroup,
    /// Над какими очагами стоят трубы и где у них верх.
    chimneys: BTreeMap<TilePos, Chimney>,
    mesh: GpuMesh,
    /// 1 видна целиком, 0 спрятана.
    visibility: f32,
}

pub struct Roofs {
    /// Модели труб: деревянная и каменная.
    models: [MeshData; 2],
    roofs: Vec<Roof>,
    last_update: Instant,
}

impl Roofs {
    pub fn new() -> Result<Self> {
        Ok(Self {
            models: [
                model::load(model::CHIMNEY)?,
                model::load(model::STONE_CHIMNEY)?,
            ],
            roofs: Vec::new(),
            last_update: Instant::now(),
        })
    }

    /// Строит заново изменившиеся крыши. Видеокарта не должна рисовать в этот
    /// момент.
    pub fn set(&mut self, ctx: &mut Context, pool: vk::CommandPool, scene: &Scene) -> Result<()> {
        let mut old = std::mem::take(&mut self.roofs);
        for tiles in scene.structures().roof_groups() {
            // Крыши других домов не трогаем.
            let chimneys = find_chimneys(&tiles, scene);
            let same = |roof: &Roof| roof.tiles == tiles && roof.chimneys == chimneys;
            let same = old.iter().position(same);
            let roof = match same {
                Some(index) => old.swap_remove(index),
                None => Roof {
                    mesh: GpuMesh::upload(ctx, pool, &self.build(&tiles, &chimneys))?,
                    visibility: 1.0,
                    tiles,
                    chimneys,
                },
            };
            self.roofs.push(roof);
        }
        // Достроенная крыша не должна мигнуть: видна настолько же, насколько
        // прежняя на этом месте.
        for roof in &mut self.roofs {
            let before = old
                .iter()
                .find(|old| old.tiles.keys().any(|t| roof.tiles.contains_key(t)));
            if let Some(before) = before {
                roof.visibility = before.visibility;
            }
        }
        for mut roof in old {
            roof.mesh.destroy(ctx);
        }
        Ok(())
    }

    /// Раз в кадр: плавно прячет крыши, под которые заглянул игрок.
    pub fn update(&mut self, scene: &Scene) {
        let step = self.last_update.elapsed().as_secs_f32() / FADE_TIME;
        self.last_update = Instant::now();
        let view = &scene.roof_view;
        for roof in &mut self.roofs {
            let is_peeked = view.peeked.iter().any(|tile| roof.tiles.contains_key(tile));
            let wanted = if view.is_shown && !is_peeked {
                1.0
            } else {
                0.0
            };
            roof.visibility += (wanted - roof.visibility).clamp(-step, step);
        }
    }

    /// Верх трубы над этой клеткой и насколько её сейчас видно.
    pub fn chimney(&self, tile: TilePos) -> Option<(Vec3, f32)> {
        self.roofs.iter().find_map(|roof| {
            let chimney = roof.chimneys.get(&tile)?;
            Some((chimney.base + Vec3::Y * CHIMNEY_TOP, roof.visibility))
        })
    }

    /// Скаты и трубы одним мешем: растворяются они вместе.
    fn build(&self, tiles: &RoofGroup, chimneys: &BTreeMap<TilePos, Chimney>) -> MeshData {
        let mut mesh = build_mesh(tiles);
        for chimney in chimneys.values() {
            let model = &self.models[chimney.material as usize];
            let first = mesh.vertices.len() as u32;
            mesh.vertices
                .extend(model.vertices.iter().map(|vertex| Vertex {
                    position: (Vec3::from(vertex.position) + chimney.base).to_array(),
                    ..*vertex
                }));
            mesh.indices
                .extend(model.indices.iter().map(|index| first + index));
        }
        mesh
    }

    /// Данные крыш для шейдера, по одной на крышу.
    pub fn instances(&self) -> impl Iterator<Item = Instance> {
        self.roofs.iter().map(|roof| Instance {
            // В силе выделения лежит видимость: крыши не выделяются.
            overlay: [0.0, 0.0, 0.0, roof.visibility],
            // Отрицательная гибкость: не отбрасывать тени (см. `shadow.vert`).
            flexibility: if roof.visibility > 0.5 { 0.0 } else { -1.0 },
            ..Instance::solid(Mat4::IDENTITY, Vec3::ONE, Surface::Roof)
        })
    }

    /// Меши видимых крыш и номера их данных в `instances`.
    pub fn visible(&self) -> impl Iterator<Item = (&GpuMesh, u32)> {
        let roofs = self.roofs.iter().zip(0..);
        let visible = roofs.filter(|(roof, _)| roof.visibility > 0.0);
        visible.map(|(roof, number)| (&roof.mesh, number))
    }

    pub fn destroy(&mut self, ctx: &mut Context) {
        for roof in &mut self.roofs {
            roof.mesh.destroy(ctx);
        }
        self.roofs.clear();
    }
}

fn find_chimneys(tiles: &RoofGroup, scene: &Scene) -> BTreeMap<TilePos, Chimney> {
    let grid = Grid::new(tiles);
    let chimney = |&tile: &TilePos| {
        let design = scene.structures().standing_design(tile)?;
        let is_hearth = design.structure == Structure::Hearth;
        let chimney = Chimney {
            material: design.material,
            base: grid.middle(tile),
        };
        is_hearth.then_some((tile, chimney))
    };
    tiles.keys().filter_map(chimney).collect()
}

fn color(material: Material) -> Vec3 {
    match material {
        // Дранка, потемневшая от дождей, и сланец.
        Material::Wood => Vec3::new(0.088, 0.058, 0.040),
        Material::Stone => Vec3::new(0.058, 0.062, 0.076),
    }
}

/// Сетка точек над крышей: по `DETAIL` на клетку.
struct Grid<'a> {
    tiles: &'a RoofGroup,
    /// Первая клетка и размеры в точках.
    start: (i32, i32),
    width: usize,
    height: usize,
    /// Шагов до края крыши.
    steps: Vec<u32>,
}

impl<'a> Grid<'a> {
    fn new(tiles: &'a RoofGroup) -> Self {
        let xs = || tiles.keys().map(|tile| tile.0);
        let zs = || tiles.keys().map(|tile| tile.1);
        let start = (xs().min().unwrap_or(0), zs().min().unwrap_or(0));
        let size = |low: i32, high: i32| (high - low + 1) as usize * DETAIL + 1;
        let mut grid = Self {
            tiles,
            start,
            width: size(start.0, xs().max().unwrap_or(0)),
            height: size(start.1, zs().max().unwrap_or(0)),
            steps: Vec::new(),
        };
        let count = grid.width * grid.height;
        let is_inner = |index: usize| {
            let around = grid.around(index % grid.width, index / grid.width);
            around.iter().all(|&(_, is_roof)| is_roof)
        };
        let mut steps: Vec<u32> = (0..count)
            .map(|i| if is_inner(i) { u32::MAX } else { 0 })
            .collect();
        // Два прохода, туда и обратно: каждая точка на шаг дальше ближайшей из
        // уже посчитанных соседок.
        let (width, height) = (grid.width as i32, grid.height as i32);
        let mut relax = |x: i32, z: i32, near: [(i32, i32); 4]| {
            for (dx, dz) in near {
                let (nx, nz) = (x + dx, z + dz);
                if (0..width).contains(&nx) && (0..height).contains(&nz) {
                    let through = steps[(nz * width + nx) as usize].saturating_add(1);
                    let here = &mut steps[(z * width + x) as usize];
                    *here = (*here).min(through);
                }
            }
        };
        for z in 0..height {
            for x in 0..width {
                relax(x, z, [(-1, 0), (0, -1), (-1, -1), (1, -1)]);
            }
        }
        for z in (0..height).rev() {
            for x in (0..width).rev() {
                relax(x, z, [(1, 0), (0, 1), (1, 1), (-1, 1)]);
            }
        }
        grid.steps = steps;
        grid
    }

    /// Четыре направления от точки: в какую сторону и есть ли там крыша.
    /// Если точка внутри клетки, все четыре смотрят в неё же.
    fn around(&self, x: usize, z: usize) -> [((f32, f32), bool); 4] {
        [(-1, -1), (1, -1), (-1, 1), (1, 1)].map(|(dx, dz)| {
            // Клетка, в которую попадаем, чуть отойдя от точки.
            let tile = |start: i32, point: usize, by: i32| {
                start + (2 * point as i32 + by).div_euclid(2 * DETAIL as i32)
            };
            let tile = (tile(self.start.0, x, dx), tile(self.start.1, z, dz));
            ((dx as f32, dz as f32), self.tiles.contains_key(&tile))
        })
    }

    /// Середина ската над клеткой.
    fn middle(&self, (x, z): TilePos) -> Vec3 {
        let half = DETAIL / 2;
        let x = (x - self.start.0) as usize * DETAIL + half;
        self.point(x, (z - self.start.1) as usize * DETAIL + half)
    }

    fn point(&self, x: usize, z: usize) -> Vec3 {
        let step = 1.0 / DETAIL as f32;
        let corner = tile_corner(self.start.0, self.start.1);
        let away = self.steps[z * self.width + x] as f32 * step;
        let mut place = corner + Vec3::new(x as f32, 0.0, z as f32) * step;
        place.y = PLAIN_HEIGHT + EAVES + away.min(DEEPEST) * SLOPE;
        if away == 0.0 {
            // Край: отступает от той стороны, где крыши нет.
            let around = self.around(x, z);
            let side = |pick: fn((f32, f32)) -> f32| {
                let empty = |sign: f32| {
                    let mut half = around.iter().filter(|(by, _)| pick(*by) == sign);
                    half.all(|(_, is_roof)| !is_roof)
                };
                match (empty(-1.0), empty(1.0)) {
                    (true, false) => 1.0,
                    (false, true) => -1.0,
                    // Внутренний угол: пусто только в одной четверти.
                    _ => {
                        let hole = around.iter().find(|(_, is_roof)| !is_roof);
                        hole.map_or(0.0, |(by, _)| -pick(*by))
                    }
                }
            };
            place.x += INSET * side(|by| by.0);
            place.z += INSET * side(|by| by.1);
        }
        place
    }
}

fn build_mesh(tiles: &RoofGroup) -> MeshData {
    let grid = Grid::new(tiles);
    let mut mesh = MeshData::default();
    for (&(x, z), &material) in tiles {
        let color = color(material);
        let first = (
            (x - grid.start.0) as usize * DETAIL,
            (z - grid.start.1) as usize * DETAIL,
        );
        for dz in 0..DETAIL {
            for dx in 0..DETAIL {
                let (x, z) = (first.0 + dx, first.1 + dz);
                let corners = [(x, z), (x, z + 1), (x + 1, z + 1), (x + 1, z)];
                let [a, b, c, d] = corners.map(|(x, z)| grid.point(x, z));
                // Ребро крыши идёт по той диагонали, вдоль которой она
                // поднимается.
                let facets = if (a.y - c.y).abs() >= (b.y - d.y).abs() {
                    [[a, b, c], [a, c, d]]
                } else {
                    [[a, b, d], [b, c, d]]
                };
                for facet in facets {
                    add_facet(&mut mesh, facet, color);
                }
            }
        }
        // Доска по краю, там, где дальше крыши нет.
        let sides = [
            ((0, -1), (0, 0), (1, 0)),
            ((0, 1), (0, DETAIL), (1, 0)),
            ((-1, 0), (0, 0), (0, 1)),
            ((1, 0), (DETAIL, 0), (0, 1)),
        ];
        for ((nx, nz), start, along) in sides {
            if tiles.contains_key(&(x + nx, z + nz)) {
                continue;
            }
            let point = |step: usize| {
                let x = first.0 + start.0 + along.0 * step;
                grid.point(x, first.1 + start.1 + along.1 * step)
            };
            let outside = Vec3::new(nx as f32, 0.0, nz as f32);
            for step in 0..DETAIL {
                let (a, b) = (point(step), point(step + 1));
                let down = Vec3::NEG_Y * EDGE;
                let facets = [[a, b, b + down], [a, b + down, a + down]];
                for [a, b, c] in facets {
                    let faces_out = (b - a).cross(c - a).dot(outside) > 0.0;
                    let facet = if faces_out { [a, b, c] } else { [a, c, b] };
                    add_facet(&mut mesh, facet, color * 0.6);
                }
            }
        }
    }
    mesh
}

fn add_facet(mesh: &mut MeshData, points: [Vec3; 3], color: Vec3) {
    let [a, b, c] = points;
    let normal = (b - a).cross(c - a).normalize_or(Vec3::Y);
    let first = mesh.vertices.len() as u32;
    mesh.vertices.extend(points.map(|point| Vertex {
        position: point.to_array(),
        normal: normal.to_array(),
        color: color.extend(0.0).to_array(),
        leaf: [0.0; 3],
    }));
    mesh.indices.extend([first, first + 1, first + 2]);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::Area;

    fn roof(areas: &[Area]) -> RoofGroup {
        let tiles = areas.iter().flat_map(|area| area.tiles());
        tiles.map(|tile| (tile, Material::Wood)).collect()
    }

    #[test]
    fn ridge_runs_along_the_middle() {
        let tiles = roof(&[Area::between((10, 10), (16, 14))]);
        let grid = Grid::new(&tiles);
        let height = |x: usize, z: usize| grid.point(x, z).y - PLAIN_HEIGHT - EAVES;
        assert_eq!(height(0, 4), 0.0, "край");
        // Дом 7×5: конёк на высоте двух с половиной метров от края.
        assert!((height(7, 5) - 2.5 * SLOPE).abs() < 1e-5);
        assert!((height(5, 5) - height(9, 5)).abs() < 1e-5, "конёк ровный");
        assert!(height(2, 5) < height(5, 5), "и по торцам скаты");
    }

    #[test]
    fn chimney_stands_on_the_slope_above_the_hearth() {
        use crate::world::{
            Plan,
            map::{Map, Tile, TileKind},
        };

        let tile = Tile {
            kind: TileKind::Grass,
            height: PLAIN_HEIGHT,
        };
        let mut scene = Scene::empty(Map::from_fn(|_, _| tile));
        let area = Area::between((60, 60), (66, 66));
        scene.build_now(Plan::walls(area));
        scene.build_now(Plan::roof(area));
        let roof = |scene: &Scene| scene.structures().roof_groups().remove(0);
        assert!(find_chimneys(&roof(&scene), &scene).is_empty());
        scene.build_now(Plan::single(Structure::Hearth, (62, 63)).in_stone());
        let chimneys = find_chimneys(&roof(&scene), &scene);
        let chimney = chimneys[&(62, 63)];
        assert_eq!((chimneys.len(), chimney.material), (1, Material::Stone));
        assert!((chimney.base.y - PLAIN_HEIGHT - EAVES - 2.5 * SLOPE).abs() < 1e-5);

        let roofs = Roofs::new().unwrap();
        let mesh = roofs.build(&roof(&scene), &chimneys);
        let top = mesh.vertices.iter().map(|vertex| vertex.position[1]);
        let top = top.fold(0.0, f32::max);
        assert!((top - chimney.base.y - CHIMNEY_TOP).abs() < 0.06, "{top}");
    }

    /// Дом буквой Г, дом в одну клетку: дыр нет, всё смотрит наружу.
    #[test]
    fn any_shape_is_covered_and_faces_out() {
        let shapes = [
            roof(&[Area::between((10, 10), (10, 10))]),
            roof(&[
                Area::between((10, 10), (17, 13)),
                Area::between((10, 14), (13, 19)),
            ]),
            roof(&[Area::between((10, 10), (30, 30))]),
        ];
        for tiles in shapes {
            let mesh = build_mesh(&tiles);
            let mut covered = 0.0;
            for triangle in mesh.indices.chunks(3) {
                let [a, b, c] =
                    [0, 1, 2].map(|i| Vec3::from(mesh.vertices[triangle[i] as usize].position));
                assert!(a.is_finite() && a.y >= PLAIN_HEIGHT + EAVES - EDGE - 1e-4);
                assert!(a.y <= PLAIN_HEIGHT + EAVES + DEEPEST * SLOPE + 1e-4);
                let up = (b - a).cross(c - a).y / 2.0;
                assert!(up > -1e-4, "изнанкой вверх");
                covered += up;
            }
            // Площадь сверху: все клетки минус отступ по краям.
            let area = tiles.len() as f32;
            assert!(
                covered < area && covered > area * 0.4,
                "{covered} из {area}"
            );
        }
    }
}
