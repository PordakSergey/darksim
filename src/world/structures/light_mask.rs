//! Карта преград для света: вид сверху, где отмечены стены.
//!
//! По ней шейдер проверяет, не стоит ли между факелом и точкой стена.
//! Стена тоньше клетки, поэтому клетка поделена на 4×4 части.

use super::{Structure, Structures, parts};
use crate::world::area::offset;

/// Частей в стороне клетки.
pub const MASK_DETAIL: usize = 4;

const OPAQUE: u8 = 255;
/// Мутное стекло и переплёт задерживают примерно треть света.
const WINDOW: u8 = 90;

/// Строка за строкой, по байту на часть: 0 свет проходит, 255 не проходит.
pub fn build(structures: &Structures) -> Vec<u8> {
    let size = structures.grid.side() * MASK_DETAIL;
    let mut mask = vec![0; size * size];
    let is_barrier = |tile| structures.joins_walls(tile);
    // Скала задерживает свет так же, как стена той же формы: край у неё пологий,
    // и сплошная клетка затемнила бы сам склон.
    let rocks = structures.rocks.iter().map(|&tile| (tile, Structure::Wall));
    let built = structures
        .iter()
        .map(|(tile, design)| (tile, design.structure));
    for (tile, structure) in built.chain(rocks) {
        let value = match structure {
            Structure::Wall | Structure::Door => OPAQUE,
            Structure::Window => WINDOW,
            Structure::Torch
            | Structure::WallTorch
            | Structure::Bed
            | Structure::Hearth
            | Structure::Floor
            | Structure::Bridge
            | Structure::Roof => continue,
        };
        // Построек за краем карты не бывает.
        let (Ok(left), Ok(top)) = (usize::try_from(tile.0), usize::try_from(tile.1)) else {
            continue;
        };
        let mut fill = |xs: std::ops::Range<usize>, zs: std::ops::Range<usize>| {
            for z in zs {
                let start = (top * MASK_DETAIL + z) * size + left * MASK_DETAIL;
                mask[start + xs.start..start + xs.end].fill(value);
            }
        };
        if structure == Structure::Wall {
            // Середина и плечи к соседям, как у самой модели.
            fill(1..3, 1..3);
            let has = |by| is_barrier(offset(tile, by));
            if has((-1, 0)) {
                fill(0..1, 1..3);
            }
            if has((1, 0)) {
                fill(3..4, 1..3);
            }
            if has((0, -1)) {
                fill(1..3, 0..1);
            }
            if has((0, 1)) {
                fill(1..3, 3..4);
            }
        } else if parts::runs_along_z(tile, is_barrier) {
            fill(1..3, 0..4);
        } else {
            fill(0..4, 1..3);
        }
    }
    mask
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn walls_and_windows_leave_marks_in_place() {
        let mut structures = Structures::default();
        structures.set((3, 5), Structure::Wall);
        structures.set((4, 5), Structure::Window);
        structures.set((9, 9), Structure::Torch);
        let size = structures.grid.side() * MASK_DETAIL;
        let mask = structures.light_mask();
        assert_eq!(mask.len(), size * size);
        let at = |x: usize, z: usize| mask[z * size + x];
        // Клетка (3, 5) начинается в (12, 20). Слева стена не дотягивается до
        // края, справа примыкает к окну.
        assert_eq!([12, 13, 14, 15].map(|x| at(x, 21)), [0, 255, 255, 255]);
        assert_eq!([16, 17, 18, 19].map(|x| at(x, 21)), [WINDOW; 4]);
        assert_eq!([20, 21, 22, 23].map(|z| at(14, z)), [0, 255, 255, 0]);
        let filled = mask.iter().filter(|&&value| value > 0).count();
        assert_eq!(filled, 6 + 8, "факел свет не задерживает");
    }
}
