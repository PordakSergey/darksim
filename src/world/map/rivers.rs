//! Озёра и реки: переделывает воду, которая получилась из шума.
//!
//! Шум оставляет внутри острова узкие заливы и лужи. Здесь они либо становятся
//! озёрами, либо засыпаются, а потом от скал через озёра к морю текут реки.

use std::{cmp::Reverse, collections::BinaryHeap};

use fastnoise_lite::FastNoiseLite;
use glam::Vec2;

use super::{
    MAP_SIZE, PLAIN_HEIGHT, Tile, TileKind, WATER_LEVEL,
    waters::{distance_to, flood, neighbours},
};
use crate::world::random::random;

/// Залив уже этого (в обе стороны от середины, клетки) отрезаем от моря.
const STRAIT: f32 = 3.5;
/// Озеро не подходит к морю ближе, клетки.
const DAM: f32 = 5.0;
/// Меньше стольких клеток это лужа, её засыпаем.
const SMALLEST_LAKE: usize = 30;
/// Дальше от моря песка нет: у озёр берега заросшие.
const SAND_REACH: f32 = 4.0;

/// Рек с гор на карте не больше.
const SPRINGS: usize = 2;
/// Короче этого не река, клетки.
const SHORTEST_RIVER: usize = 9;
const SHORTEST_FROM_SPRING: usize = 24;
/// Половина ширины реки у истока и у устья, клетки.
const NARROW: f32 = 1.0;
const WIDE: f32 = 1.75;
/// Насколько река уходит в сторону, петляя, клетки.
const MEANDER: f32 = 2.6;
/// Через сколько клеток пути ищем место для следующего брода.
const FORD_STEP: usize = 11;

/// Дно брода чуть ниже воды: по нему идут, не проваливаясь.
pub const FORD_HEIGHT: f32 = WATER_LEVEL - 0.07;

const TILES: usize = MAP_SIZE * MAP_SIZE;

fn place(index: usize) -> Vec2 {
    Vec2::new((index % MAP_SIZE) as f32, (index / MAP_SIZE) as f32)
}

/// `land`: чем станет клетка, если её засыпать.
pub fn shape_waters(tiles: &mut [Tile], seed: i32, bends: &FastNoiseLite, land: &[Tile]) {
    let is_water: Vec<bool> = tiles.iter().map(|t| t.kind == TileKind::Water).collect();
    let is_sea = open_sea(&is_water);
    let to_sea = distance_to(|index| is_sea[index]);
    let mut lakes = natural_lakes(&is_water, &is_sea, &to_sea);
    if lakes.iter().all(|&is_lake| !is_lake) {
        dig_lake(&mut lakes, tiles, &to_sea, seed, bends);
    }
    for index in 0..TILES {
        let was_sand = tiles[index].kind == TileKind::Sand;
        if lakes[index] {
            tiles[index] = water(TileKind::Water);
        } else if (is_water[index] && !is_sea[index]) || (was_sand && to_sea[index] > SAND_REACH) {
            tiles[index] = land[index];
        }
        // У нового берега моря, где залив засыпали, нужен пляж.
        let is_filled = is_water[index] && !is_sea[index] && !lakes[index];
        if is_filled && to_sea[index] < 2.5 {
            tiles[index].kind = TileKind::Sand;
        }
    }
    dig_rivers(tiles, seed, bends, &lakes);
}

fn water(kind: TileKind) -> Tile {
    let height = if kind == TileKind::Ford {
        FORD_HEIGHT
    } else {
        WATER_LEVEL
    };
    Tile { kind, height }
}

/// Открытое море: туда от края карты проходит широкий корабль. Узкие проливы
/// в него не входят, как и всё, что за ними.
fn open_sea(is_water: &[bool]) -> Vec<bool> {
    let to_land = distance_to(|index| !is_water[index]);
    let is_deep = |index: usize| to_land[index] >= STRAIT;
    let starts = (0..TILES).filter(|&index| {
        let corner = place(index);
        is_deep(index) && corner.min_element() < 1.0
    });
    let deep = flood(starts, is_deep);
    let to_deep = distance_to(|index| deep[index]);
    (0..TILES)
        .map(|index| is_water[index] && to_deep[index] <= STRAIT)
        .collect()
}

fn natural_lakes(is_water: &[bool], is_sea: &[bool], to_sea: &[f32]) -> Vec<bool> {
    let mut lakes: Vec<bool> = (0..TILES)
        .map(|index| is_water[index] && !is_sea[index] && to_sea[index] > DAM)
        .collect();
    // Сглаживаем берега: клетка становится такой, каких вокруг неё больше.
    // Исчезают протоки в одну клетку и острые мысы.
    for _ in 0..3 {
        let old = lakes.clone();
        for index in 0..TILES {
            let (x, z) = (index % MAP_SIZE, index / MAP_SIZE);
            if x.min(z) < 2 || x.max(z) > MAP_SIZE - 3 {
                continue;
            }
            let near = (0..25).filter(|i| old[index + i % 5 + i / 5 * MAP_SIZE - 2 - 2 * MAP_SIZE]);
            lakes[index] = near.count() > 12 && to_sea[index] > DAM;
        }
    }
    let mut checked = vec![false; TILES];
    for start in 0..TILES {
        if !lakes[start] || checked[start] {
            continue;
        }
        let lake = flood([start], |index| lakes[index]);
        let is_small = lake.iter().filter(|&&is_in| is_in).count() < SMALLEST_LAKE;
        for index in (0..TILES).filter(|&index| lake[index]) {
            checked[index] = true;
            lakes[index] = !is_small;
        }
    }
    lakes
}

/// Своих озёр на карте не вышло: роем одно подальше от моря и скал.
fn dig_lake(lakes: &mut [bool], tiles: &[Tile], to_sea: &[f32], seed: i32, bends: &FastNoiseLite) {
    let to_rock = distance_to(|index| tiles[index].kind == TileKind::Rock);
    let middle = Vec2::splat(MAP_SIZE as f32 / 2.0);
    // В самой середине острова высаживаются поселенцы.
    let fits = |index: usize, room: f32| {
        to_sea[index] > DAM + room
            && to_rock[index] > room
            && place(index).distance(middle) > 2.0 * room
    };
    let chance = |index: usize| random(seed, index % MAP_SIZE, index / MAP_SIZE, 71);
    // На тесном острове соглашаемся на озеро поменьше.
    let found = [8.0, 6.0, 4.5].into_iter().find_map(|room| {
        let places = (0..TILES).filter(|&index| fits(index, room));
        let center = places.max_by(|&a, &b| chance(a).total_cmp(&chance(b)))?;
        Some((center, (room - 2.0 * chance(center + 1)).max(4.0)))
    });
    let Some((center, radius)) = found else {
        return;
    };
    for (index, is_lake) in lakes.iter_mut().enumerate() {
        let shift = place(index) - place(center);
        let bend = bends.get_noise_2d(place(index).x * 1.6, place(index).y * 1.6);
        *is_lake = shift.length() < radius * (1.0 + 0.40 * bend);
    }
}

fn dig_rivers(tiles: &mut [Tile], seed: i32, bends: &FastNoiseLite, lakes: &[bool]) {
    let mut paths: Vec<Vec<usize>> = Vec::new();
    let to_rock = distance_to(|index| tiles[index].kind == TileKind::Rock);
    // Сначала стоки: из каждого озера вода уходит в море.
    let mut checked = vec![false; TILES];
    for start in 0..TILES {
        if !lakes[start] || checked[start] {
            continue;
        }
        let lake = flood([start], |index| lakes[index]);
        for index in (0..TILES).filter(|&index| lake[index]) {
            checked[index] = true;
        }
        let routes = Routes::new(tiles, seed, bends, |index| {
            is_wet(tiles, index) && !lake[index]
        });
        let shore =
            (0..TILES).filter(|&index| !lake[index] && neighbours(index).any(|near| lake[near]));
        let best = shore.min_by(|&a, &b| routes.cost[a].total_cmp(&routes.cost[b]));
        if let Some(path) = best.and_then(|start| routes.path(start))
            && path.len() >= SHORTEST_RIVER
        {
            carve(tiles, &path, &to_rock);
            paths.push(path);
        }
    }
    // Потом реки с гор: начинаются у подножия скал и впадают куда ближе,
    // в море, в озеро или в другую реку.
    for number in 0..SPRINGS {
        let routes = Routes::new(tiles, seed, bends, |index| is_wet(tiles, index));
        let is_spring = |&index: &usize| {
            is_land(tiles, index)
                && neighbours(index).any(|near| tiles[near].kind == TileKind::Rock)
        };
        let chance =
            |index: usize| random(seed, index % MAP_SIZE, index / MAP_SIZE, 80 + number as u32);
        let springs = (0..TILES).filter(is_spring);
        let springs = springs.filter_map(|index| {
            let path = routes.path(index)?;
            // Чем длиннее, тем охотнее, но не всегда самая длинная.
            let score = path.len().min(90) as f32 * (0.5 + 0.5 * chance(index));
            (path.len() >= SHORTEST_FROM_SPRING).then_some((score, path))
        });
        let Some((_, path)) = springs.max_by(|(a, _), (b, _)| a.total_cmp(b)) else {
            break;
        };
        carve(tiles, &path, &to_rock);
        paths.push(path);
    }
    for path in &paths {
        add_fords(tiles, path, &to_rock);
    }
}

fn is_wet(tiles: &[Tile], index: usize) -> bool {
    tiles[index].kind.is_wet()
}

fn is_land(tiles: &[Tile], index: usize) -> bool {
    !is_wet(tiles, index) && tiles[index].kind != TileKind::Rock
}

/// Самые лёгкие дороги воды от любой клетки до цели.
struct Routes {
    cost: Vec<f32>,
    next: Vec<Option<usize>>,
}

impl Routes {
    fn new(
        tiles: &[Tile],
        seed: i32,
        bends: &FastNoiseLite,
        is_goal: impl Fn(usize) -> bool,
    ) -> Self {
        let to_rock = distance_to(|index| tiles[index].kind == TileKind::Rock);
        let shift = (seed as u32 % 997) as f32 * 3.0;
        // Земля где-то мягче, где-то твёрже: вода обходит твёрдое, и русло петляет.
        let hardness = |index: usize| {
            let place = place(index) * 2.6 + shift;
            let hill = bends.get_noise_2d(place.x, place.y) * 0.5 + 0.5;
            let near_rock = (3.0 - to_rock[index]).max(0.0);
            1.0 + 24.0 * hill * hill + 2.0 * near_rock
        };
        let mut routes = Self {
            cost: vec![f32::INFINITY; TILES],
            next: vec![None; TILES],
        };
        // Целые числа: дробные в такую очередь положить нельзя.
        let key = |cost: f32| Reverse((cost * 100.0) as u64);
        let mut queue = BinaryHeap::new();
        for goal in (0..TILES).filter(|&index| is_goal(index)) {
            routes.cost[goal] = 0.0;
            queue.push((key(0.0), goal));
        }
        while let Some((reached, index)) = queue.pop() {
            if reached != key(routes.cost[index]) {
                continue;
            }
            for near in neighbours(index).filter(|&near| is_land(tiles, near)) {
                let cost = routes.cost[index] + hardness(near);
                if cost < routes.cost[near] {
                    routes.cost[near] = cost;
                    routes.next[near] = Some(index);
                    queue.push((key(cost), near));
                }
            }
        }
        routes
    }

    /// Путь по земле, вместе с первой клеткой цели.
    fn path(&self, start: usize) -> Option<Vec<usize>> {
        self.cost[start]
            .is_finite()
            .then(|| std::iter::successors(Some(start), |&index| self.next[index]).collect())
    }
}

/// Середина русла: путь идёт по клеткам углами, а вода течёт плавно.
/// `to_rock`: расстояние до скал, сквозь них русло не гнётся.
fn smooth(path: &[usize], to_rock: &[f32]) -> Vec<Vec2> {
    const NEAR: usize = 3;
    let line: Vec<Vec2> = (0..path.len())
        .map(|i| {
            // У концов окно меньше, чтобы они остались на месте.
            let reach = NEAR.min(i).min(path.len() - 1 - i);
            let near = &path[i - reach..=i + reach];
            near.iter().map(|&index| place(index)).sum::<Vec2>() / near.len() as f32
        })
        .collect();
    // На ровном месте река петляет сама, у каждой свой узор.
    let own = (path[0] % 97) as f32;
    (0..line.len())
        .map(|i| {
            let to_end = i.min(line.len() - 1 - i);
            let (before, after) = (
                line[i.saturating_sub(NEAR)],
                line[(i + NEAR).min(line.len() - 1)],
            );
            let across = (after - before).normalize_or_zero().perp();
            let room = (to_rock[path[i]] - WIDE - 1.0).clamp(0.0, MEANDER);
            let bend = 0.75 * (i as f32 * 0.31 + own).sin() + 0.35 * (i as f32 * 0.73 + own).sin();
            line[i] + across * bend * room * (to_end as f32 / 7.0).min(1.0)
        })
        .collect()
}

/// Клетки не дальше `radius` от точки.
fn disc(center: Vec2, radius: f32) -> impl Iterator<Item = usize> {
    let last = MAP_SIZE as f32 - 1.0;
    let from = (center - radius).floor().max(Vec2::ZERO);
    let to = (center + radius).ceil().min(Vec2::splat(last));
    let columns = from.x as usize..=to.x as usize;
    (from.y as usize..=to.y as usize)
        .flat_map(move |z| columns.clone().map(move |x| z * MAP_SIZE + x))
        .filter(move |&index| place(index).distance(center) <= radius)
}

fn carve(tiles: &mut [Tile], path: &[usize], to_rock: &[f32]) {
    for (i, center) in smooth(path, to_rock).into_iter().enumerate() {
        let share = i as f32 / path.len() as f32;
        let radius = NARROW + (WIDE - NARROW) * share;
        for index in disc(center, radius) {
            if is_land(tiles, index) {
                tiles[index] = water(TileKind::River);
            }
        }
    }
}

/// Река не должна отрезать половину острова: через каждые несколько клеток
/// в ней есть мелкое место, где её переходят.
fn add_fords(tiles: &mut [Tile], path: &[usize], to_rock: &[f32]) {
    let line = smooth(path, to_rock);
    let mut i = 5;
    while i + 4 < line.len() {
        let crossing = (i..(i + FORD_STEP / 2).min(line.len() - 4))
            .find_map(|i| crossing(tiles, line[i], line[i + 3] - line[i - 3]));
        if let Some(crossing) = crossing {
            for index in crossing {
                tiles[index] = water(TileKind::Ford);
            }
            i += FORD_STEP;
        } else {
            i += FORD_STEP / 2;
        }
    }
}

/// Клетки реки поперёк течения в этом месте. `None`, если хоть на одном берегу
/// не выйти из воды.
fn crossing(tiles: &[Tile], center: Vec2, along: Vec2) -> Option<Vec<usize>> {
    const REACH: f32 = 5.0;
    let along = along.normalize_or_zero();
    let across = along.perp();
    let mut river = Vec::new();
    let (mut left, mut right) = (false, false);
    for index in disc(center, REACH) {
        let shift = place(index) - center;
        if shift.dot(along).abs() > 1.1 {
            continue;
        }
        let side = shift.dot(across);
        match tiles[index].kind {
            TileKind::River if side.abs() < 3.2 => river.push(index),
            TileKind::River | TileKind::Ford | TileKind::Water | TileKind::Rock => {
                if side.abs() < 4.0 {
                    return None;
                }
            }
            _ if side < 0.0 => left = true,
            _ => right = true,
        }
    }
    (left && right).then_some(river)
}

/// Земля вместо засыпанной воды.
pub fn plain(kind: TileKind) -> Tile {
    Tile {
        kind,
        height: PLAIN_HEIGHT,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::map::generate;

    /// Самая большая часть острова, которую можно обойти пешком, в клетках.
    fn largest_part(is_open: &[bool]) -> usize {
        let mut seen = vec![false; TILES];
        let mut largest = 0;
        for start in 0..TILES {
            if !is_open[start] || seen[start] {
                continue;
            }
            let part = flood([start], |index| is_open[index]);
            largest = largest.max(part.iter().filter(|&&is_in| is_in).count());
            for index in (0..TILES).filter(|&index| part[index]) {
                seen[index] = true;
            }
        }
        largest
    }

    /// Реки не запирают поселенцев: по бродам доступно почти всё, до чего можно
    /// было бы дойти без рек.
    #[test]
    fn rivers_do_not_cut_the_island() {
        for seed in 1..=30 {
            let map = generate(seed);
            let kinds: Vec<TileKind> = map.tiles().map(|(.., tile)| tile.kind).collect();
            let open = |fits: &dyn Fn(TileKind) -> bool| -> Vec<bool> {
                let walkable = |&kind: &TileKind| kind != TileKind::Rock && fits(kind);
                kinds.iter().map(walkable).collect()
            };
            let without = largest_part(&open(&|kind| kind != TileKind::Water));
            let with = largest_part(&open(&|kind| !kind.is_water()));
            let share = with as f32 / without as f32;
            println!("seed {seed}: {with} из {without}, {share:.2}");
            assert!(share > 0.80, "seed {seed}: доступно {share:.2}");
        }
    }

    #[test]
    fn maps_have_lakes_and_rivers_away_from_the_sea() {
        for seed in 1..=30 {
            let map = generate(seed);
            let count = |kind| map.tiles().filter(|(.., t)| t.kind == kind).count();
            let (rivers, fords) = (count(TileKind::River), count(TileKind::Ford));
            let waters = map.waters();
            let lakes = map.tiles().filter(|&(x, z, tile)| {
                tile.kind == TileKind::Water && !waters.is_sea(x as i32, z as i32)
            });
            let lakes = lakes.count();
            println!("seed {seed}: реки {rivers}, броды {fords}, озёра {lakes}");
            assert!(rivers >= 40 && fords >= 3, "seed {seed}: {rivers} {fords}");
            assert!(lakes >= SMALLEST_LAKE, "seed {seed}: {lakes}");
        }
    }
}
