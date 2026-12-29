//! Крыши: какие есть, на чём держатся и как делятся на отдельные дома.

use std::collections::BTreeMap;

use super::{Material, Structures};
use crate::world::area::{Area, SIDES, TilePos, offset};

/// На сколько клеток крыша может отойти от опоры: стены или скалы.
pub const SPAN: i32 = 5;

/// Крыши соприкасающихся клеток: одна общая крыша дома.
pub type RoofGroup = BTreeMap<TilePos, Material>;

impl Structures {
    pub fn roof(&self, tile: TilePos) -> Option<Material> {
        self.roofs.get(&tile).copied()
    }

    /// Есть ли рядом опора. `planned`: где ещё только задуманы стены.
    pub fn is_roof_supported(&self, tile: TilePos, planned: impl Fn(TilePos) -> bool) -> bool {
        let (x, z) = tile;
        let near = Area::between((x - SPAN, z - SPAN), (x + SPAN, z + SPAN));
        near.tiles()
            .any(|tile| self.joins_walls(tile) || planned(tile))
    }

    /// Убирает крыши, под которыми не осталось опор. Возвращает, какие.
    pub fn collapse_roofs(&mut self) -> Vec<(TilePos, Material)> {
        let roofs = self.roofs.iter().map(|(&tile, &material)| (tile, material));
        let falling: Vec<(TilePos, Material)> = roofs
            .filter(|&(tile, _)| !self.is_roof_supported(tile, |_| false))
            .collect();
        for (tile, _) in &falling {
            self.roofs.remove(tile);
        }
        falling
    }

    /// Крыши по домам.
    pub fn roof_groups(&self) -> Vec<RoofGroup> {
        let mut left = self.roofs.clone();
        let mut groups = Vec::new();
        while let Some((start, material)) = left.pop_first() {
            let mut group = RoofGroup::from([(start, material)]);
            let mut queue = vec![start];
            while let Some(tile) = queue.pop() {
                for next in SIDES.map(|side| offset(tile, side)) {
                    if let Some(material) = left.remove(&next) {
                        group.insert(next, material);
                        queue.push(next);
                    }
                }
            }
            groups.push(group);
        }
        groups
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::structures::{Design, Structure};

    fn roof_over(structures: &mut Structures, area: Area) {
        for tile in area.tiles() {
            structures.set(tile, Structure::Roof);
        }
    }

    #[test]
    fn roof_needs_a_wall_nearby() {
        let mut structures = Structures::default();
        assert!(!structures.is_roof_supported((10, 10), |_| false));
        assert!(structures.is_roof_supported((10, 10), |tile| tile == (13, 10)));
        structures.set((10, 10), Structure::Wall);
        assert!(structures.is_roof_supported((10 + SPAN, 10), |_| false));
        assert!(!structures.is_roof_supported((11 + SPAN, 10), |_| false));

        roof_over(&mut structures, Area::between((9, 9), (12, 12)));
        assert!(structures.collapse_roofs().is_empty());
        // Сначала снимается сама крыша, потом стена под ней.
        let removed = structures.remove((10, 10)).unwrap();
        assert_eq!(removed.structure, Structure::Roof);
        assert_eq!(
            structures.remove((10, 10)),
            Some(Design::from(Structure::Wall))
        );
        assert_eq!(structures.collapse_roofs().len(), 15);
        assert_eq!(structures.roof((9, 9)), None);
    }

    #[test]
    fn houses_have_separate_roofs() {
        let mut structures = Structures::default();
        roof_over(&mut structures, Area::between((10, 10), (12, 12)));
        roof_over(&mut structures, Area::between((14, 10), (15, 10)));
        let mut sizes: Vec<usize> = structures
            .roof_groups()
            .iter()
            .map(RoofGroup::len)
            .collect();
        sizes.sort();
        assert_eq!(sizes, [2, 9]);
    }
}
