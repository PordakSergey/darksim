//! Всё, что нужно посчитать о карте до отправки в видеокарту.
//!
//! Это самая долгая часть загрузки, и видеокарта для неё не нужна. Поэтому
//! `MapData` можно готовить в другом потоке, а игра тем временем рисует экран
//! загрузки.

use std::time::Instant;

use super::{
    mesh::MeshData,
    terrain::{build_chunk, chunk_count},
    water::pack,
};
use crate::world::{
    Tuft, grow_grass, grow_water_plants,
    map::{Map, Relief, shore_distance},
};

pub struct MapData {
    /// Сторона карты в клетках.
    pub(super) side: usize,
    pub(super) relief: Relief,
    /// Куски земли по порядку (см. `Terrain`).
    pub(super) chunks: Vec<MeshData>,
    /// Картинка «расстояние до берега».
    pub(super) shore: Vec<u8>,
    /// Картинка «вид воды».
    pub(super) water_kinds: Vec<u8>,
    pub(super) tufts: Vec<Tuft>,
}

impl MapData {
    /// `report` получает готовую часть работы, от 0 до 1.
    pub fn new(map: &Map, report: &dyn Fn(f32)) -> Self {
        // Доли примерные, по замерам: полоса должна идти ровно.
        const RELIEF: f32 = 0.2;
        const CHUNKS: f32 = 0.5;
        const SHORE: f32 = 0.1;
        let started = Instant::now();
        let relief = Relief::new(map);
        report(RELIEF);
        let relief_time = started.elapsed();
        let count = chunk_count(map.side());
        let chunks = (0..count)
            .map(|index| {
                let chunk = build_chunk(map, &relief, index);
                report(RELIEF + CHUNKS * (index + 1) as f32 / count as f32);
                chunk
            })
            .collect();
        let chunks_time = started.elapsed();
        let shore = shore_distance(&relief);
        let water_kinds = map.waters().info().iter().flat_map(pack).collect();
        report(RELIEF + CHUNKS + SHORE);
        let shore_time = started.elapsed();
        let mut tufts = grow_grass(map, &relief);
        tufts.extend(grow_water_plants(map, &relief));
        report(1.0);
        log::debug!(
            "Карта посчитана: рельеф {relief_time:.0?}, земля {:.0?}, берег {:.0?}, трава {:.0?}",
            chunks_time - relief_time,
            shore_time - chunks_time,
            started.elapsed() - shore_time,
        );
        Self {
            side: map.side(),
            relief,
            chunks,
            shore,
            water_kinds,
            tufts,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;
    use crate::world::map::{MapSize, generate};

    #[test]
    fn progress_only_grows_and_reaches_the_end() {
        let map = generate(1, MapSize::Small);
        let seen = RefCell::new(vec![0.0]);
        let data = MapData::new(&map, &|share| seen.borrow_mut().push(share));
        let seen = seen.into_inner();
        assert!(seen.is_sorted(), "{seen:?}");
        assert_eq!(seen.last(), Some(&1.0));
        assert_eq!(data.chunks.len(), chunk_count(map.side()));
        assert!(!data.tufts.is_empty());
    }
}
