//! Рельеф: гладкая поверхность земли поверх квадратных клеток.
//!
//! Правила игры знают только клетки. Но рисовать берег по их краям некрасиво:
//! получается лестница. Здесь клетки превращаются в подробную сетку высот,
//! где пляж полого уходит под воду, а линия берега извилистая.
//!
//! Клетки суши целиком остаются сушей, пляж выступает за них в воду: так
//! постройки и поселенцы не окажутся в море.

use std::{f32::consts::SQRT_2, num::NonZero, thread};

use fastnoise_lite::{FastNoiseLite, NoiseType};
use glam::{Vec2, Vec3};

use crate::world::area::TilePos;

use super::{Map, PLAIN_HEIGHT, TILE_SIZE, TileKind, rivers::FORD_HEIGHT, rocks::RockShape};

/// Шагов сетки в стороне клетки.
pub const DETAIL: usize = 4;
const STEP: f32 = TILE_SIZE / DETAIL as f32;

/// Дальше этого расстояния от суши дно нас не интересует, метры.
const REACH: f32 = 3.0;
/// Насколько круто пляж уходит вниз: метров вниз на метр в сторону.
const BEACH_SLOPE: f32 = 0.55;
/// То же у озёр и рек: берег круче, пляжа нет.
const BANK_SLOPE: f32 = 0.90;
/// Земля у озера и реки: сырая и тёмная.
const MUD: Vec3 = Vec3::new(0.066, 0.062, 0.040);
/// Насколько извилист берег, метры в каждую сторону.
const WIGGLE: f32 = 0.45;

/// Прямоугольный участок сетки: номер первой точки и размеры.
#[derive(Clone, Copy)]
struct Window {
    x: usize,
    z: usize,
    width: usize,
    height: usize,
}

impl Window {
    /// Вся карта, `points` точек вдоль стороны.
    fn all(points: usize) -> Self {
        Self {
            x: 0,
            z: 0,
            width: points,
            height: points,
        }
    }

    /// Клетка и `radius` клеток вокруг неё. `side`: сторона карты в клетках.
    fn around((x, z): TilePos, radius: i32, side: usize) -> Self {
        let side = side as i32;
        let start = |tile: i32| (tile - radius).clamp(0, side) as usize * DETAIL;
        let end = |tile: i32| (tile + radius + 1).clamp(0, side) as usize * DETAIL;
        Self {
            x: start(x),
            z: start(z),
            width: end(x) - start(x) + 1,
            height: end(z) - start(z) + 1,
        }
    }

    /// Точки участка строка за строкой, в номерах всей сетки.
    fn points(self) -> impl Iterator<Item = (usize, usize)> {
        (0..self.width * self.height)
            .map(move |index| (self.x + index % self.width, self.z + index / self.width))
    }

    /// Ставит 0 во всех точках клеток, подходящих под условие.
    fn clear_tiles(self, map: &Map, values: &mut [f32], fits: impl Fn(TileKind) -> bool) {
        for (value, (x, z)) in values.iter_mut().zip(self.points()) {
            // Точка на границе принадлежит всем клеткам, которые в ней сходятся.
            let touches = [(0, 0), (1, 0), (0, 1), (1, 1)].iter().any(|&(dx, dz)| {
                let tile = |v: usize, d: usize| (v + DETAIL - d) as i32 / DETAIL as i32 - 1;
                let tile = map.get(tile(x, dx), tile(z, dz));
                tile.is_some_and(|tile| fits(tile.kind))
            });
            if touches {
                *value = 0.0;
            }
        }
    }
}

/// Насколько далеко выкопанная клетка меняет рельеф вокруг, клетки.
pub const CHANGE_RADIUS: i32 = 4;
/// Чтобы правильно посчитать точку, нужно знать карту на столько клеток вокруг.
const NEEDED_RADIUS: i32 = 5;

pub struct Relief {
    /// Точек сетки вдоль стороны карты: на одну больше, чем шагов.
    points: usize,
    /// Строка за строкой, `points` × `points`.
    heights: Vec<f32>,
    colors: Vec<Vec3>,
    /// Насколько точка сетки сдвинута в сторону. Не ноль только в скалах.
    offsets: Vec<Vec2>,
    rocks: RockShape,
}

/// Считает `make` для каждого номера и возвращает ответы по порядку. Большую
/// работу делит между ядрами: на целой карте точек больше миллиона.
fn in_parallel<T: Send>(count: usize, make: impl Fn(usize) -> T + Sync) -> Vec<T> {
    /// Меньше этого делить невыгодно: запуск потока дороже самой работы.
    const SHARE: usize = 20_000;
    let cores = thread::available_parallelism().map_or(1, NonZero::get);
    let share = count.div_ceil(cores).max(SHARE);
    if count <= share {
        return (0..count).map(make).collect();
    }
    let make = &make;
    thread::scope(|scope| {
        let work = |start: usize| {
            let numbers = start..(start + share).min(count);
            scope.spawn(move || numbers.map(make).collect::<Vec<T>>())
        };
        let threads: Vec<_> = (0..count).step_by(share).map(work).collect();
        let answers = threads.into_iter().map(|thread| thread.join().unwrap());
        answers.flatten().collect()
    })
}

impl Relief {
    pub fn new(map: &Map) -> Self {
        Self::compute(map, Window::all(map.side() * DETAIL + 1))
    }

    /// Пересчитывает землю вокруг изменившейся клетки. Всю карту считать
    /// долго: игра заметно дёргалась бы.
    pub fn update(&mut self, map: &Map, tile: TilePos) {
        let window = Window::around(tile, CHANGE_RADIUS + NEEDED_RADIUS, map.side());
        let fresh = Self::compute(map, window);
        // У края участка не хватало соседей, эти точки не берём.
        for (x, z) in Window::around(tile, CHANGE_RADIUS, map.side()).points() {
            let from = (z - window.z) * window.width + x - window.x;
            let to = z * self.points + x;
            self.heights[to] = fresh.heights[from];
            self.colors[to] = fresh.colors[from];
            self.offsets[to] = fresh.offsets[from];
        }
    }

    fn compute(map: &Map, window: Window) -> Self {
        let blur = |values: &[f32]| blur(values, window.width);
        let exact = distance_to_land(map, window);
        let mut distance = exact.clone();
        // Размываем расстояние: лестница из клеток превращается в плавную дугу.
        // Два раза подряд, чтобы не осталось следов от квадратной формы размытия.
        for _ in 0..2 {
            distance = blur(&distance);
        }

        let mut wiggle = FastNoiseLite::with_seed(77);
        wiggle.set_noise_type(Some(NoiseType::OpenSimplex2));
        let noise = |place: Vec2, frequency: f32| {
            wiggle.get_noise_2d(place.x * frequency * 100.0, place.y * frequency * 100.0)
        };

        let rocks = RockShape::new();
        let inside_exact = distance_into_rock(map, window);
        // Размытие скругляет углы. Вычитаем столько, чтобы у прямого края
        // снова получился ноль.
        let thickness = spread_max(&inside_exact, window.width);
        let inside_rock: Vec<f32> = blur(&inside_exact)
            .iter()
            .zip(&inside_exact)
            .zip(&thickness)
            .map(|((smooth, &exact), &thick)| {
                let wide = (smooth - 0.15).clamp(0.0, exact);
                // Стенка в одну клетку после размытия исчезла бы, а пройти сквозь
                // неё нельзя. Поэтому тонкие места поднимаются круче.
                let thin = exact / thick.max(0.5);
                let share = ((thick - 0.5) / 0.5).clamp(0.0, 1.0);
                thin + (wide - thin) * share
            })
            .collect();
        let bulk = blur(&blur(&rock_bulk(map, window)));
        // Высота, сдвиг и цвет одной точки. От соседних точек уже не зависят.
        let compute_point = |index: usize| {
            let (x, z) = (
                window.x + index % window.width,
                window.z + index / window.width,
            );
            let (smooth, exact) = (distance[index], exact[index]);
            // Размытие немного опускает и саму сушу. Там ослабляем его, иначе
            // островок в одну клетку ушёл бы под воду.
            let from_land = smooth * (0.4 + 0.6 * (exact / 0.5).min(1.0));
            let place = point(x, z);
            let bend = 0.7 * noise(place, 0.32) + 0.3 * noise(place + 50.0, 1.1);
            // На самой суше берег не гуляет, только за её пределами.
            let water = map.waters().at(place);
            let shallow = smooth_step(0.15, 0.50, water.ford);
            let shift = bend * WIGGLE * (from_land * 3.0).min(1.0) * (1.0 - shallow);
            let slope = BEACH_SLOPE + (BANK_SLOPE - BEACH_SLOPE) * water.inland;
            let height = PLAIN_HEIGHT - (from_land + shift).max(0.0) * slope;
            // На броде дно поднимается почти до поверхности.
            let ford = shallow * (exact / 0.4).min(1.0);
            let height = height + (FORD_HEIGHT - height) * ford;
            let inside = inside_rock[index];
            let height = height + rocks.height(place, inside, bulk[index]);
            let offset = rocks.jitter(place, inside);

            // Границу песка и травы тоже делаем неровной.
            let warp = Vec2::new(noise(place + 200.0, 0.8), noise(place + 300.0, 0.8)) * 0.35;
            let grain = 1.0 + 0.05 * noise(place, 3.0) + 0.06 * noise(place, 0.12);
            let shore = TileKind::Sand.color().lerp(MUD, water.inland);
            let ground = ground_color(map, place + warp, shore) * near_rock(map, place);
            (height, offset, ground * grain * wetness(height))
        };
        let mut heights = Vec::with_capacity(exact.len());
        let mut offsets = Vec::with_capacity(exact.len());
        let mut colors = Vec::with_capacity(exact.len());
        for (height, offset, color) in in_parallel(exact.len(), compute_point) {
            heights.push(height);
            offsets.push(offset);
            colors.push(color);
        }
        Self {
            points: window.width,
            heights,
            colors,
            offsets,
            rocks,
        }
    }

    /// Высота точки сетки. Клетка (x, z) начинается в точке (x, z) * DETAIL.
    pub fn height(&self, x: usize, z: usize) -> f32 {
        self.heights[z * self.points + x]
    }

    pub fn color(&self, x: usize, z: usize) -> Vec3 {
        self.colors[z * self.points + x]
    }

    /// Точка сетки в мире.
    pub fn position(&self, x: usize, z: usize) -> Vec3 {
        let place = point(x, z) + self.offsets[z * self.points + x];
        Vec3::new(place.x, self.height(x, z), place.y)
    }

    /// Шагов сетки вдоль стороны карты.
    pub fn steps(&self) -> usize {
        self.points - 1
    }

    /// Цвет грани скалы с серединой в `center`.
    pub fn rock_color(&self, center: Vec3, normal: Vec3, ground: Option<Vec3>) -> Vec3 {
        self.rocks.color(center, normal, ground)
    }

    /// Куда смотрит поверхность: по разнице высот соседних точек.
    pub fn normal(&self, x: usize, z: usize) -> Vec3 {
        let last = self.points - 1;
        let (left, right) = (x.saturating_sub(1), (x + 1).min(last));
        let (back, front) = (z.saturating_sub(1), (z + 1).min(last));
        let slope_x =
            (self.height(right, z) - self.height(left, z)) / ((right - left) as f32 * STEP);
        let slope_z =
            (self.height(x, front) - self.height(x, back)) / ((front - back) as f32 * STEP);
        Vec3::new(-slope_x, 1.0, -slope_z).normalize()
    }
}

/// Место точки сетки в мире (x, z).
fn point(x: usize, z: usize) -> Vec2 {
    Vec2::new(x as f32, z as f32) * STEP
}

fn kind_at(map: &Map, place: Vec2) -> TileKind {
    let tile = place / TILE_SIZE;
    map.get(tile.x.floor() as i32, tile.y.floor() as i32)
        .map_or(TileKind::Water, |tile| tile.kind)
}

/// Цвет смешивается из соседних клеток. На месте воды дно (`shore`), а под
/// скалой та же земля, что вокруг: она видна у самого подножия.
fn ground_color(map: &Map, place: Vec2, shore: Vec3) -> Vec3 {
    let mut sum = Vec3::ZERO;
    let mut count = 0.0;
    for offset in around(0.4) {
        sum += match kind_at(map, place + offset) {
            TileKind::Rock => continue,
            kind if kind.is_water() => shore,
            kind => kind.color(),
        };
        count += 1.0;
    }
    if count > 0.0 {
        sum / count
    } else {
        TileKind::Grass.color()
    }
}

/// У подножия скалы земля темнее: туда попадает меньше света и летит щебень.
fn near_rock(map: &Map, place: Vec2) -> f32 {
    let is_rock = |offset: &Vec2| kind_at(map, place + *offset) == TileKind::Rock;
    let share = around(0.35).iter().filter(|offset| is_rock(offset)).count() as f32 / 9.0;
    1.0 - 0.35 * share
}

/// Точка и восемь вокруг неё.
fn around(radius: f32) -> [Vec2; 9] {
    std::array::from_fn(|i| Vec2::new((i % 3) as f32 - 1.0, (i / 3) as f32 - 1.0) * radius)
}

/// Плавный переход от 0 к 1, пока `value` растёт от `from` до `to`.
fn smooth_step(from: f32, to: f32, value: f32) -> f32 {
    let share = ((value - from) / (to - from)).clamp(0.0, 1.0);
    share * share * (3.0 - 2.0 * share)
}

/// У самой воды песок мокрый и потому тёмный.
fn wetness(height: f32) -> f32 {
    let dry = ((height + 0.01) / 0.085).clamp(0.0, 1.0);
    0.50 + 0.50 * dry * dry * (3.0 - 2.0 * dry)
}

/// Расстояние от каждой точки до ближайшей клетки суши, но не больше `REACH`.
fn distance_to_land(map: &Map, window: Window) -> Vec<f32> {
    let mut distance = vec![REACH; window.width * window.height];
    window.clear_tiles(map, &mut distance, |kind| !kind.is_wet());
    spread_distance(&mut distance, window.width, STEP);
    distance
}

/// Расстояние от точек внутри скал до ближайшего края скалы.
fn distance_into_rock(map: &Map, window: Window) -> Vec<f32> {
    let mut distance = vec![REACH; window.width * window.height];
    window.clear_tiles(map, &mut distance, |kind| kind != TileKind::Rock);
    spread_distance(&mut distance, window.width, STEP);
    distance
}

/// Наибольшее значение не дальше трёх шагов от каждой точки. Из расстояний до
/// края скалы получается, насколько она здесь толстая.
fn spread_max(values: &[f32], width: usize) -> Vec<f32> {
    combine(values, width, 3, |near| near.fold(0.0, f32::max))
}

/// Насколько клетки скал выше равнины. Вне скал 0.
fn rock_bulk(map: &Map, window: Window) -> Vec<f32> {
    window
        .points()
        .map(|(x, z)| {
            // Точка на границе относится к клетке справа и снизу. Потом всё
            // равно размоется.
            let tile = map.get((x / DETAIL) as i32, (z / DETAIL) as i32);
            tile.filter(|tile| tile.kind == TileKind::Rock)
                .map_or(0.0, |tile| tile.height - PLAIN_HEIGHT)
        })
        .collect()
}

/// Заполняет расстояния, зная только нули. Два прохода: сверху вниз и снизу
/// вверх. Каждая точка спрашивает уже посчитанных соседей: «сколько от вас?»
/// и прибавляет шаг. По диагонали выходит чуть неточно, но это незаметно.
pub(super) fn spread_distance(distance: &mut [f32], width: usize, step: f32) {
    let height = distance.len() / width;
    let relax = |distance: &mut [f32], x: usize, z: usize, dx: isize, dz: isize| {
        let (Some(nx), Some(nz)) = (x.checked_add_signed(dx), z.checked_add_signed(dz)) else {
            return;
        };
        if nx < width && nz < height {
            let length = if dx != 0 && dz != 0 { SQRT_2 } else { 1.0 };
            let through = distance[nz * width + nx] + length * step;
            let here = &mut distance[z * width + x];
            *here = here.min(through);
        }
    };
    for z in 0..height {
        for x in 0..width {
            for (dx, dz) in [(-1, 0), (0, -1), (-1, -1), (1, -1)] {
                relax(distance, x, z, dx, dz);
            }
        }
    }
    for z in (0..height).rev() {
        for x in (0..width).rev() {
            for (dx, dz) in [(1, 0), (0, 1), (1, 1), (-1, 1)] {
                relax(distance, x, z, dx, dz);
            }
        }
    }
}

/// Заменяет каждую точку средним по соседям.
fn blur(values: &[f32], width: usize) -> Vec<f32> {
    // Два размытия подряд захватывают ровно одну клетку. На это рассчитывает
    // `is_uniform` в render/terrain.rs.
    const RADIUS: isize = 2;
    let average = |near: &mut dyn Iterator<Item = f32>| near.sum::<f32>() / (2 * RADIUS + 1) as f32;
    combine(values, width, RADIUS, average)
}

/// Объединяет каждую точку с соседями: сначала вдоль строк, потом вдоль
/// столбцов. Это намного быстрее, чем обходить весь квадрат сразу.
fn combine(
    values: &[f32],
    width: usize,
    radius: isize,
    join: impl Fn(&mut dyn Iterator<Item = f32>) -> f32,
) -> Vec<f32> {
    let height = values.len() / width;
    let pass = |values: &[f32], step_x: isize, step_z: isize| -> Vec<f32> {
        (0..values.len())
            .map(|index| {
                let (x, z) = ((index % width) as isize, (index / width) as isize);
                join(&mut (-radius..=radius).map(|i| {
                    let x = (x + i * step_x).clamp(0, width as isize - 1) as usize;
                    let z = (z + i * step_z).clamp(0, height as isize - 1) as usize;
                    values[z * width + x]
                }))
            })
            .collect()
    };
    pass(&pass(values, 1, 0), 0, 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::map::{MAP_SIZE, Tile, generate};

    /// Любая клетка суши остаётся сушей, и её середина на своей высоте:
    /// там стоят постройки и ходят поселенцы.
    #[test]
    fn land_tiles_stay_dry_and_keep_their_height() {
        for seed in 1..=5 {
            let map = generate(seed, Default::default());
            let relief = Relief::new(&map);
            for (x, z, tile) in map.land() {
                if tile.kind == TileKind::Rock {
                    continue;
                }
                if tile.kind == TileKind::Ford {
                    let bottom = relief.height(x * DETAIL + 2, z * DETAIL + 2);
                    assert!((-0.45..0.05).contains(&bottom), "{seed}: {x} {z} {bottom}");
                    continue;
                }
                let middle = relief.height(x * DETAIL + 2, z * DETAIL + 2);
                assert!(middle <= tile.height + 0.01, "{seed}: {x} {z} {middle}");
                assert!(middle > tile.height - 0.09, "{seed}: {x} {z} {middle}");
            }
        }
    }

    #[test]
    fn open_sea_has_no_ground() {
        let map = generate(1, Default::default());
        let relief = Relief::new(&map);
        assert!(relief.height(0, 0) < -0.5);
    }

    /// Прямой край карты клеток: пляж выступает в воду примерно на полметра
    /// и при этом нигде не идёт по линейке.
    #[test]
    fn beach_is_gentle_and_wavy() {
        let map = Map::from_fn(|x, _| {
            let (kind, height) = if x < 64 {
                (TileKind::Sand, PLAIN_HEIGHT)
            } else {
                (TileKind::Water, 0.0)
            };
            Tile { kind, height }
        });
        let relief = Relief::new(&map);
        let shoreline: Vec<usize> = (40..470)
            .map(|z| {
                (0..relief.points)
                    .find(|&x| relief.height(x, z) < 0.0)
                    .unwrap()
            })
            .collect();
        let edge = 64 * DETAIL;
        let nearest = shoreline.iter().min().unwrap();
        let furthest = shoreline.iter().max().unwrap();
        assert!(*nearest >= edge, "берег не заходит на сушу");
        assert!(*furthest <= edge + 6, "{furthest}");
        assert!(furthest - nearest >= 2, "берег извилистый");
    }

    /// Пересчёт кусочка даёт то же самое, что и всей карты.
    #[test]
    fn local_update_matches_the_full_one() {
        let mut map = generate(1, Default::default());
        let mut relief = Relief::new(&map);
        let rocks: Vec<_> = map
            .tiles()
            .filter(|(.., t)| t.kind == TileKind::Rock)
            .collect();
        let stone = Tile {
            kind: TileKind::Stone,
            height: PLAIN_HEIGHT,
        };
        for &(x, z, _) in rocks.iter().step_by(rocks.len() / 12) {
            for tile in [(x as i32, z as i32), (x as i32 + 1, z as i32)] {
                map.set(tile, stone);
                relief.update(&map, tile);
            }
        }
        let full = Relief::new(&map);
        for index in 0..relief.points * relief.points {
            assert!(
                (relief.heights[index] - full.heights[index]).abs() < 1e-3,
                "{index}"
            );
            assert!(
                relief.colors[index].distance(full.colors[index]) < 1e-3,
                "{index}"
            );
            assert!(
                relief.offsets[index].distance(full.offsets[index]) < 1e-3,
                "{index}"
            );
        }
    }

    /// От скалы осталась стенка или столбик в одну клетку: пройти нельзя,
    /// значит, её должно быть видно. А выкопанное место ровное.
    #[test]
    fn thin_rocks_are_visible_and_dug_out_tiles_are_flat() {
        let is_rock = |x: usize, z: usize| z == 40 || (x % 8 == 0 && z % 8 == 0) || z > 100;
        let map = Map::from_fn(|x, z| Tile {
            kind: if is_rock(x, z) {
                TileKind::Rock
            } else {
                TileKind::Stone
            },
            height: if is_rock(x, z) { 0.8 } else { PLAIN_HEIGHT },
        });
        let relief = Relief::new(&map);
        for (x, z, tile) in map.tiles() {
            let points = (1..DETAIL).flat_map(|dz| (1..DETAIL).map(move |dx| (dx, dz)));
            let heights = points.map(|(dx, dz)| relief.height(x * DETAIL + dx, z * DETAIL + dz));
            let highest = heights.fold(0.0, f32::max) - PLAIN_HEIGHT;
            // По краю карты всегда море, скал там не бывает.
            if tile.kind == TileKind::Rock && x.min(z) > 0 {
                assert!(highest > 0.2, "{x} {z}: {highest}");
            } else if x.min(z) > 3 && x.max(z) < MAP_SIZE - 4 {
                assert!(highest.abs() < 0.01, "{x} {z}: {highest}");
            }
        }
    }

    #[test]
    fn parallel_answers_keep_their_order() {
        for count in [0, 7, 20_001, 123_457] {
            assert!(in_parallel(count, |number| number).into_iter().eq(0..count));
        }
    }
}
