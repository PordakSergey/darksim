//! Трава в памяти видеокарты.
//!
//! Меняется, только когда игрок что-то построил, поэтому лежит в постоянных
//! буферах, а не пересылается каждый кадр, как остальные объекты. Поделена на
//! куски карты: рисуются только те, что в кадре и недалеко от камеры.

use std::{collections::BTreeMap, ops::Range};

use anyhow::Result;
use ash::vk;
use glam::Vec3;

use super::{
    buffer::Buffer,
    context::Context,
    culling::{Sphere, View},
    geometry::{Instance, Surface},
};
use crate::world::{MeshKind, Tuft};

/// Сторона куска, метры.
const CHUNK: f32 = 16.0;
/// Дальше этого расстояния от камеры трава сжимается до нуля. Совпадает с
/// GRASS_FADE_END в `shaders/scene.vert`.
const FADE_END: f32 = 80.0;
/// Насколько пучок может выступать за точку, где растёт, метры.
const REACH: f32 = 2.5;

struct Chunk {
    /// Строки буфера с пучками этого куска. Порядок в них случайный, поэтому
    /// первая половина покрывает весь кусок, а не его часть.
    numbers: Range<u32>,
    bounds: Sphere,
}

struct Batch {
    kind: MeshKind,
    buffer: Buffer,
    chunks: Vec<Chunk>,
}

pub struct Grass {
    /// По буферу на каждый вид пучка: одна команда рисует один вид.
    batches: Vec<Batch>,
    /// Какую долю пучков рисовать, от 0 до 1.
    pub density: f32,
}

impl Grass {
    pub fn upload(
        ctx: &mut Context,
        pool: vk::CommandPool,
        tufts: &[Tuft],
        density: f32,
    ) -> Result<Self> {
        let mut batches = Vec::new();
        for kind in Tuft::KINDS {
            let (sorted, chunks) = into_chunks(tufts.iter().filter(|tuft| tuft.mesh == kind));
            let instances: Vec<Instance> = sorted
                .into_iter()
                .map(|tuft| Instance {
                    flexibility: kind.flexibility(),
                    ..Instance::solid(tuft.transform, tuft.color, Surface::Grass)
                })
                .collect();
            // Пустых буферов в Vulkan не бывает.
            if instances.is_empty() {
                continue;
            }
            let usage = vk::BufferUsageFlags::VERTEX_BUFFER;
            let buffer = Buffer::upload(ctx, pool, "трава", &instances, usage)?;
            batches.push(Batch {
                kind,
                buffer,
                chunks,
            });
        }
        Ok(Self { batches, density })
    }

    /// Что рисовать: вид пучка, буфер и строки в нём. `eye`: где камера.
    pub fn visible(
        &self,
        view: &View,
        eye: Vec3,
    ) -> impl Iterator<Item = (MeshKind, vk::Buffer, Range<u32>)> {
        self.batches.iter().flat_map(move |batch| {
            let chunks = batch.chunks.iter().filter(move |chunk| {
                is_near(batch.kind, chunk.bounds, eye) && view.sees(chunk.bounds)
            });
            chunks.filter_map(|chunk| {
                let Range { start, end } = chunk.numbers;
                let count = ((end - start) as f32 * self.density).round() as u32;
                (count > 0).then_some((batch.kind, batch.buffer.handle, start..start + count))
            })
        })
    }

    pub fn destroy(&mut self, ctx: &mut Context) {
        for batch in &mut self.batches {
            batch.buffer.destroy(ctx);
        }
    }
}

/// Не сжалась ли трава в этом куске до нуля. Кувшинки и так плоские: они видны
/// с любого расстояния.
fn is_near(kind: MeshKind, bounds: Sphere, eye: Vec3) -> bool {
    kind == MeshKind::Lily || bounds.center.distance(eye) - bounds.radius < FADE_END
}

/// Раскладывает пучки по кускам карты: сначала все из первого, потом из второго.
fn into_chunks<'a>(tufts: impl Iterator<Item = &'a Tuft>) -> (Vec<&'a Tuft>, Vec<Chunk>) {
    let mut by_place: BTreeMap<(i32, i32), Vec<&Tuft>> = BTreeMap::new();
    for tuft in tufts {
        let place = (tuft.transform.w_axis / CHUNK).floor();
        let chunk = by_place.entry((place.z as i32, place.x as i32));
        chunk.or_default().push(tuft);
    }
    let mut sorted = Vec::new();
    let mut chunks = Vec::new();
    for tufts in by_place.into_values() {
        let start = sorted.len() as u32;
        let roots = tufts.iter().map(|tuft| tuft.transform.w_axis.truncate());
        let bounds = Sphere::around(roots);
        sorted.extend(tufts);
        chunks.push(Chunk {
            numbers: start..sorted.len() as u32,
            bounds: Sphere {
                radius: bounds.radius + REACH,
                ..bounds
            },
        });
    }
    (sorted, chunks)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{
        grow_grass,
        map::{Relief, generate},
    };

    #[test]
    fn chunks_hold_every_tuft_once() {
        let map = generate(1, Default::default());
        let tufts = grow_grass(&map, &Relief::new(&map));
        let (sorted, chunks) = into_chunks(tufts.iter());
        assert_eq!(sorted.len(), tufts.len());
        let mut next = 0;
        for chunk in &chunks {
            assert_eq!(chunk.numbers.start, next);
            next = chunk.numbers.end;
            for tuft in &sorted[chunk.numbers.start as usize..next as usize] {
                let root = tuft.transform.w_axis.truncate();
                assert!(root.distance(chunk.bounds.center) <= chunk.bounds.radius - REACH + 1e-3);
            }
            assert!(chunk.bounds.radius < CHUNK);
        }
        assert_eq!(next as usize, sorted.len());
    }

    #[test]
    fn far_grass_is_skipped_but_lilies_are_not() {
        let bounds = Sphere {
            center: Vec3::new(100.0, 0.0, 0.0),
            radius: 10.0,
        };
        assert!(!is_near(MeshKind::GrassShort, bounds, Vec3::ZERO));
        assert!(is_near(MeshKind::GrassShort, bounds, Vec3::X * 11.0));
        assert!(is_near(MeshKind::Lily, bounds, Vec3::ZERO));
    }
}
