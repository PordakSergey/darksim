//! Квадратная сетка клеток: номера, соседи, заливка и расстояния.
//!
//! Клетки карты лежат одним массивом, строка за строкой. Размер карты бывает
//! разным, поэтому переводить номер в координаты и обратно умеет только сетка.

use glam::Vec2;

use super::{MapSize, relief::spread_distance};
use crate::world::area::TilePos;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Grid {
    side: usize,
}

impl Default for Grid {
    fn default() -> Self {
        Self::new(MapSize::default().side())
    }
}

impl Grid {
    pub fn new(side: usize) -> Self {
        Self { side }
    }

    /// Клеток вдоль стороны.
    pub fn side(self) -> usize {
        self.side
    }

    /// Сколько всего клеток.
    pub fn len(self) -> usize {
        self.side * self.side
    }

    /// Номер клетки в массиве. `None` за краем карты.
    pub fn index(self, (x, z): TilePos) -> Option<usize> {
        let size = self.side as i32;
        ((0..size).contains(&x) && (0..size).contains(&z)).then(|| (z * size + x) as usize)
    }

    /// Обратно: клетка с этим номером.
    pub fn tile(self, index: usize) -> TilePos {
        ((index % self.side) as i32, (index / self.side) as i32)
    }

    /// То же дробными числами: удобно мерить расстояния.
    pub fn place(self, index: usize) -> Vec2 {
        Vec2::new((index % self.side) as f32, (index / self.side) as f32)
    }

    /// Клетки не дальше `radius` по каждой оси, без самой клетки, и сдвиг до них.
    pub fn square(self, index: usize, radius: i32) -> impl Iterator<Item = (usize, Vec2)> {
        let (x, z) = self.tile(index);
        let side = 2 * radius + 1;
        (0..side * side).filter_map(move |i| {
            let (dx, dz) = (i % side - radius, i / side - radius);
            let near = self.index((x + dx, z + dz)).filter(|&near| near != index)?;
            Some((near, Vec2::new(dx as f32, dz as f32)))
        })
    }

    /// Четыре соседа по сторонам.
    pub fn neighbours(self, index: usize) -> impl Iterator<Item = usize> {
        self.square(index, 1)
            .filter(|(_, shift)| shift.x * shift.y == 0.0)
            .map(|(near, _)| near)
    }

    /// Все клетки, куда можно дойти от `starts` по подходящим.
    pub fn flood(
        self,
        starts: impl IntoIterator<Item = usize>,
        fits: impl Fn(usize) -> bool,
    ) -> Vec<bool> {
        let mut seen = vec![false; self.len()];
        let mut queue: Vec<usize> = starts.into_iter().collect();
        for &start in &queue {
            seen[start] = true;
        }
        while let Some(index) = queue.pop() {
            for near in self.neighbours(index) {
                if !seen[near] && fits(near) {
                    seen[near] = true;
                    queue.push(near);
                }
            }
        }
        seen
    }

    /// Расстояние от каждой клетки до ближайшей отмеченной, в клетках.
    pub fn distance_to(self, is_marked: impl Fn(usize) -> bool) -> Vec<f32> {
        let far = self.side as f32;
        let mut distance: Vec<f32> = (0..self.len())
            .map(|index| if is_marked(index) { 0.0 } else { far })
            .collect();
        spread_distance(&mut distance, self.side, 1.0);
        distance
    }
}
