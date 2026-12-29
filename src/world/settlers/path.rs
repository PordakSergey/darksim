//! Поиск пути: алгоритм A*.
//!
//! Проверяем клетки начиная с тех, через которые дорога выглядит самой короткой:
//! «сколько уже прошли» плюс «сколько осталось по прямой». Поэтому к цели
//! движемся целенаправленно, а не заливаем всю карту во все стороны.

use std::{
    cmp::Reverse,
    collections::{BTreeMap, BinaryHeap},
    f32::consts::SQRT_2,
};

use crate::world::area::{TilePos, offset};

const STRAIGHT: [TilePos; 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];
const DIAGONAL: [TilePos; 4] = [(1, 1), (1, -1), (-1, 1), (-1, -1)];

/// Стоимость в сотых долях: очередь требует точного сравнения, а у дробных
/// чисел его нет.
type Cost = u32;

fn to_cost(value: f32) -> Cost {
    (value * 100.0).round() as Cost
}

/// Ищет путь. Возвращает клетки по порядку, без начальной; `None`, если дойти нельзя.
///
/// `enter(from, to)`: во сколько раз клетка `to` медленнее обычной (не меньше 1),
/// или `None`, если из соседней `from` в неё не попасть.
/// `limit`: сколько клеток проверить, прежде чем сдаться.
pub fn find(
    start: TilePos,
    goal: TilePos,
    limit: usize,
    enter: impl Fn(TilePos, TilePos) -> Option<f32>,
) -> Option<Vec<TilePos>> {
    // Очередь отдаёт сначала наименьшую оценку, для этого и нужен Reverse.
    let mut queue = BinaryHeap::from([Reverse((estimate(start, goal), start))]);
    // Для каждой найденной клетки: лучшая стоимость и откуда пришли.
    let mut found: BTreeMap<TilePos, (Cost, TilePos)> = BTreeMap::from([(start, (0, start))]);
    let mut checked = 0;

    while let Some(Reverse((guess, tile))) = queue.pop() {
        if tile == goal {
            return Some(restore(&found, start, goal));
        }
        let (spent, _) = found[&tile];
        // Устаревшая запись: сюда уже нашли дорогу короче.
        if guess > spent + estimate(tile, goal) {
            continue;
        }
        checked += 1;
        if checked > limit {
            return None;
        }
        for (next, price) in neighbours(tile, &enter) {
            let total = spent + to_cost(price);
            if found.get(&next).is_none_or(|&(known, _)| total < known) {
                found.insert(next, (total, tile));
                queue.push(Reverse((total + estimate(next, goal), next)));
            }
        }
    }
    None
}

/// Соседние клетки, куда можно шагнуть, и цена шага.
fn neighbours(
    tile: TilePos,
    enter: &impl Fn(TilePos, TilePos) -> Option<f32>,
) -> impl Iterator<Item = (TilePos, f32)> {
    let step = move |by: TilePos| {
        let next = offset(tile, by);
        enter(tile, next).map(|price| (next, price))
    };
    let diagonal = move |(x, z): TilePos| {
        // Наискосок только если свободны обе клетки сбоку: не срезаем углы стен.
        step((x, 0))?;
        step((0, z))?;
        step((x, z)).map(|(next, price)| (next, price * SQRT_2))
    };
    STRAIGHT
        .into_iter()
        .filter_map(step)
        .chain(DIAGONAL.into_iter().filter_map(diagonal))
}

/// Сколько осталось, если бы ничего не мешало. Не должно быть больше правды,
/// иначе путь может оказаться не самым коротким.
fn estimate(from: TilePos, to: TilePos) -> Cost {
    let (dx, dz) = (from.0.abs_diff(to.0), from.1.abs_diff(to.1));
    let diagonal = dx.min(dz);
    diagonal * to_cost(SQRT_2) + (dx.max(dz) - diagonal) * to_cost(1.0)
}

fn restore(
    found: &BTreeMap<TilePos, (Cost, TilePos)>,
    start: TilePos,
    goal: TilePos,
) -> Vec<TilePos> {
    let mut path = Vec::new();
    let mut tile = goal;
    while tile != start {
        path.push(tile);
        tile = found[&tile].1;
    }
    path.reverse();
    path
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Карта из строк: `#` стена, `~` медленная клетка, `S` начало, `G` цель.
    fn solve(map: &[&str]) -> Option<Vec<TilePos>> {
        let at = |(x, z): TilePos| {
            let row = map.get(usize::try_from(z).ok()?)?;
            row.chars().nth(usize::try_from(x).ok()?)
        };
        let find_symbol = |wanted| {
            (0..map.len() as i32)
                .flat_map(|z| (0..map[0].len() as i32).map(move |x| (x, z)))
                .find(|&tile| at(tile) == Some(wanted))
                .unwrap()
        };
        find(
            find_symbol('S'),
            find_symbol('G'),
            1000,
            |_, to| match at(to)? {
                '#' => None,
                '~' => Some(5.0),
                _ => Some(1.0),
            },
        )
    }

    #[test]
    fn walks_straight_and_around_walls() {
        assert_eq!(solve(&["S..G"]).unwrap(), [(1, 0), (2, 0), (3, 0)]);
        let around = solve(&["S#G", ".#.", "..."]).unwrap();
        assert_eq!(around.last(), Some(&(2, 0)));
        assert_eq!(around.len(), 6, "угол стены не срезаем: {around:?}");
    }

    #[test]
    fn gives_up_when_there_is_no_way() {
        assert_eq!(solve(&["S#G", "##.", "..."]), None);
        assert_eq!(solve(&["S#", "#G"]), None, "мимо угла наискосок");
        assert_eq!(find((0, 0), (90, 0), 10, |_, _| Some(1.0)), None);
        assert_eq!(find((3, 3), (3, 3), 10, |_, _| None), Some(Vec::new()));
    }

    #[test]
    fn prefers_a_detour_over_slow_ground() {
        let path = solve(&["S~~~G", "....."]).unwrap();
        assert!(path.contains(&(2, 1)), "{path:?}");
    }
}
