//! Какая вода где: море, озеро или река, и куда она течёт.
//!
//! Ничего из этого не хранится, всё видно по самой карте. Поэтому и в старых
//! мирах замкнутая вода считается озером.

use glam::Vec2;

use super::{MAP_SIZE, Map, TILE_SIZE, TileKind, relief::spread_distance};

/// На сколько клеток от воды берег ещё знает, какая она.
const BANK: usize = 3;
/// По клеткам на таком расстоянии решаем, куда течёт река.
const FLOW_RADIUS: i32 = 2;

/// Что знает о воде одна клетка. Между клетками всё меняется плавно.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct WaterInfo {
    /// Течение: направление и сила от 0 до 1.
    pub flow: Vec2,
    /// 0 у моря, 1 у озера и реки.
    pub inland: f32,
    /// 1 на броде.
    pub ford: f32,
}

impl WaterInfo {
    fn scaled(self, share: f32) -> Self {
        Self {
            flow: self.flow * share,
            inland: self.inland * share,
            ford: self.ford * share,
        }
    }

    fn plus(self, other: Self) -> Self {
        Self {
            flow: self.flow + other.flow,
            inland: self.inland + other.inland,
            ford: self.ford + other.ford,
        }
    }
}

pub struct Waters {
    is_sea: Vec<bool>,
    info: Vec<WaterInfo>,
}

impl Waters {
    pub fn new(map: &Map) -> Self {
        let kinds: Vec<TileKind> = map.tiles().map(|(.., tile)| tile.kind).collect();
        // Море: вода, до которой можно доплыть от края карты. Реки это
        // отдельный вид клеток, поэтому через них море в озёра не попадает.
        let on_edge = |index: usize| {
            let (x, z) = (index % MAP_SIZE, index / MAP_SIZE);
            [x, z].iter().any(|&i| i == 0 || i == MAP_SIZE - 1)
        };
        let is_water = |index: usize| kinds[index] == TileKind::Water;
        let starts = (0..kinds.len()).filter(|&i| on_edge(i) && is_water(i));
        let is_sea = flood(starts, is_water);
        let flow = flow(&kinds, &is_sea);

        // Берег спрашивает, какая вода к нему ближе.
        let mut nearest: Vec<Option<usize>> = (0..kinds.len())
            .map(|index| kinds[index].is_wet().then_some(index))
            .collect();
        for _ in 0..BANK {
            let known = nearest.clone();
            for (index, place) in nearest.iter_mut().enumerate() {
                *place = place.or_else(|| neighbours(index).find_map(|near| known[near]));
            }
        }
        let info = nearest
            .iter()
            .map(|&near| {
                near.map_or(WaterInfo::default(), |near| WaterInfo {
                    flow: flow[near],
                    inland: f32::from(!is_sea[near]),
                    ford: f32::from(kinds[near] == TileKind::Ford),
                })
            })
            .collect::<Vec<_>>();
        Self {
            is_sea,
            info: soften(&info),
        }
    }

    /// Море ли это. За краем карты тоже море.
    pub fn is_sea(&self, x: i32, z: i32) -> bool {
        index_of(x, z).is_none_or(|index| self.is_sea[index])
    }

    /// Строка за строкой, по одному на клетку.
    pub fn info(&self) -> &[WaterInfo] {
        &self.info
    }

    /// Что за вода возле этой точки мира (x, z).
    pub fn at(&self, place: Vec2) -> WaterInfo {
        // Значения записаны в серединах клеток, между ними смешиваем четыре.
        let tile = (place + super::MAP_LENGTH / 2.0) / TILE_SIZE - 0.5;
        let corner = tile.floor();
        let part = tile - corner;
        let mut sum = WaterInfo::default();
        for (dx, dz) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            let share = |part: f32, d: i32| if d == 1 { part } else { 1.0 - part };
            if let Some(index) = index_of(corner.x as i32 + dx, corner.y as i32 + dz) {
                sum = sum.plus(self.info[index].scaled(share(part.x, dx) * share(part.y, dz)));
            }
        }
        sum
    }
}

fn index_of(x: i32, z: i32) -> Option<usize> {
    let size = MAP_SIZE as i32;
    ((0..size).contains(&x) && (0..size).contains(&z)).then(|| (z * size + x) as usize)
}

/// Клетки не дальше `radius` по каждой оси, без самой клетки, и сдвиг до них.
fn square(index: usize, radius: i32) -> impl Iterator<Item = (usize, Vec2)> {
    let (x, z) = ((index % MAP_SIZE) as i32, (index / MAP_SIZE) as i32);
    let side = 2 * radius + 1;
    (0..side * side).filter_map(move |i| {
        let (dx, dz) = (i % side - radius, i / side - radius);
        let near = index_of(x + dx, z + dz).filter(|&near| near != index)?;
        Some((near, Vec2::new(dx as f32, dz as f32)))
    })
}

/// Четыре соседа по сторонам.
pub(super) fn neighbours(index: usize) -> impl Iterator<Item = usize> {
    square(index, 1)
        .filter(|(_, shift)| shift.x * shift.y == 0.0)
        .map(|(near, _)| near)
}

/// Все клетки, куда можно дойти от `starts` по подходящим.
pub(super) fn flood(
    starts: impl IntoIterator<Item = usize>,
    fits: impl Fn(usize) -> bool,
) -> Vec<bool> {
    let mut seen = vec![false; MAP_SIZE * MAP_SIZE];
    let mut queue: Vec<usize> = starts.into_iter().collect();
    for &start in &queue {
        seen[start] = true;
    }
    while let Some(index) = queue.pop() {
        for near in neighbours(index) {
            if !seen[near] && fits(near) {
                seen[near] = true;
                queue.push(near);
            }
        }
    }
    seen
}

/// Течение рек: туда, откуда ближе до моря. В озёрах и море его нет.
fn flow(kinds: &[TileKind], is_sea: &[bool]) -> Vec<Vec2> {
    let is_river = |index: usize| matches!(kinds[index], TileKind::River | TileKind::Ford);
    let far = (MAP_SIZE * MAP_SIZE) as f32;
    // Река может кончаться и озером без стока. Тогда до моря по воде не
    // добраться, и озеро само считается концом пути.
    let to_sea = distance_by_water(kinds, |index| is_sea[index]);
    let to_lake = distance_by_water(kinds, |index| {
        is_sea[index] || (kinds[index] == TileKind::Water && to_sea[index] >= far)
    });
    let mut flow = vec![Vec2::ZERO; kinds.len()];
    for index in (0..kinds.len()).filter(|&index| is_river(index)) {
        let distance = if to_sea[index] < far {
            &to_sea
        } else {
            &to_lake
        };
        let here = distance[index];
        let near = square(index, FLOW_RADIUS).filter(|&(near, _)| distance[near] < far);
        let sum: Vec2 = near
            .map(|(near, shift)| shift * (here - distance[near]) / shift.length_squared())
            .sum();
        flow[index] = sum.normalize_or_zero();
    }
    flow
}

/// Сколько плыть от каждой клетки воды до ближайшей из `ends`.
fn distance_by_water(kinds: &[TileKind], is_end: impl Fn(usize) -> bool) -> Vec<f32> {
    let far = (MAP_SIZE * MAP_SIZE) as f32;
    let mut distance = vec![far; kinds.len()];
    let mut queue = std::collections::VecDeque::new();
    for index in (0..kinds.len()).filter(|&index| is_end(index)) {
        distance[index] = 0.0;
        queue.push_back(index);
    }
    while let Some(index) = queue.pop_front() {
        for (near, shift) in square(index, 1) {
            let through = distance[index] + shift.length();
            if kinds[near].is_wet() && through < distance[near] - 1e-3 {
                distance[near] = through;
                queue.push_back(near);
            }
        }
    }
    distance
}

/// Среднее по соседям: вода меняется плавно, а не по краям клеток.
fn soften(info: &[WaterInfo]) -> Vec<WaterInfo> {
    let average = |index: usize| {
        let near = square(index, 1).map(|(near, _)| info[near]);
        let sum = near.fold(info[index].scaled(4.0), WaterInfo::plus);
        sum.scaled(1.0 / 12.0)
    };
    (0..info.len()).map(average).collect()
}

/// Расстояние от каждой клетки до ближайшей отмеченной, в клетках.
pub(super) fn distance_to(is_marked: impl Fn(usize) -> bool) -> Vec<f32> {
    let far = MAP_SIZE as f32;
    let mut distance: Vec<f32> = (0..MAP_SIZE * MAP_SIZE)
        .map(|index| if is_marked(index) { 0.0 } else { far })
        .collect();
    spread_distance(&mut distance, MAP_SIZE, 1.0);
    distance
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::map::{Tile, tile_center};

    /// Море слева, озеро справа, между ними река с бродом.
    fn map() -> Map {
        Map::from_fn(|x, z| {
            let kind = match (x, z) {
                (0..20, _) => TileKind::Water,
                (39..42, 60..63) => TileKind::Ford,
                (20..70, 60..63) => TileKind::River,
                (70..90, 50..72) => TileKind::Water,
                _ => TileKind::Grass,
            };
            Tile { kind, height: 0.0 }
        })
    }

    #[test]
    fn sea_lake_and_river_are_told_apart() {
        let waters = Waters::new(&map());
        assert!(waters.is_sea(5, 60) && waters.is_sea(-1, 0));
        assert!(!waters.is_sea(80, 60) && !waters.is_sea(50, 61));
        let at = |x, z| {
            let place = tile_center(x, z);
            waters.at(Vec2::new(place.x, place.z))
        };
        assert_eq!((at(5, 60).inland, at(80, 60).inland), (0.0, 1.0));
        assert_eq!(at(80, 60).flow, Vec2::ZERO);
        assert!(at(50, 61).flow.x < -0.95, "{:?}", at(50, 61));
        assert!(at(40, 61).ford > 0.6 && at(50, 61).ford == 0.0);
        assert!(at(80, 73).inland > 0.9, "берег знает, что он у озера");
    }
}
