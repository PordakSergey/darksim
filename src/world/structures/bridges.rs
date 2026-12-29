//! Из каких деталей собран мост: настил на сваях, перила и сходни на берег.

use super::{Material, parts::part};
use crate::world::{
    area::{SIDES, TilePos, offset},
    map::tile_center,
    scene::{MeshKind, Object},
};

/// Что находится рядом с клеткой моста.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shore {
    /// Мост продолжается.
    Bridge,
    Water,
    /// Берег, на который можно сойти.
    Land,
    Rock,
}

/// Дальше этого, выбирая направление, на соседей не смотрим.
const FAR: i32 = 24;

/// Детали моста в клетке. Перила стоят там, где можно упасть в воду, а на
/// берег ведут сходни.
pub fn objects(
    tile: TilePos,
    material: Material,
    ground: f32,
    shore: impl Fn(TilePos) -> Shore,
) -> Vec<Object> {
    let (deck, rail, end) = match material {
        Material::Wood => (
            MeshKind::BridgeDeck,
            MeshKind::BridgeRail,
            MeshKind::BridgeEnd,
        ),
        Material::Stone => (
            MeshKind::StoneBridgeDeck,
            MeshKind::StoneBridgeRail,
            MeshKind::StoneBridgeEnd,
        ),
    };
    let center = tile_center(tile.0, tile.1).with_y(ground);
    let is_along_z = runs_along_z(tile, &shore);
    let mut parts = vec![part(deck, center, i32::from(!is_along_z))];
    // Перила и сходни модели смотрят в +Z, как и плечо стены.
    for (turns, side) in (0..).zip([(0, 1), (1, 0), (0, -1), (-1, 0)]) {
        match shore(offset(tile, side)) {
            Shore::Water => parts.push(part(rail, center, turns)),
            // Сбоку, где мост идёт вдоль берега, сходни не нужны.
            Shore::Land if (side.0 == 0) == is_along_z => parts.push(part(end, center, turns)),
            Shore::Land | Shore::Bridge | Shore::Rock => {}
        }
    }
    parts
}

/// Вдоль какой оси по мосту идут. Доски лежат поперёк.
fn runs_along_z(tile: TilePos, shore: &impl Fn(TilePos) -> Shore) -> bool {
    // Мост ведёт туда, где он длиннее, а важнее всего, где он выходит на берег.
    let reach = |step: TilePos| {
        let mut place = offset(tile, step);
        let mut length = 0;
        while length < FAR && shore(place) == Shore::Bridge {
            length += 1;
            place = offset(place, step);
        }
        let is_land = shore(place) == Shore::Land;
        length + if is_land { FAR } else { 0 }
    };
    let along = |is_z: bool| -> i32 {
        let sides = SIDES.into_iter().filter(|side| (side.0 == 0) == is_z);
        sides.map(reach).sum()
    };
    along(true) >= along(false)
}

#[cfg(test)]
mod tests {
    use glam::Vec3;

    use super::*;

    /// Река течёт вдоль Z и занимает x от 0 до 2, мост идёт поперёк неё.
    #[test]
    fn bridge_joins_the_banks_and_has_rails_along_the_way() {
        let shore = |(x, z): TilePos| match (x, z) {
            (0..3, 5) => Shore::Bridge,
            (0..3, _) => Shore::Water,
            _ => Shore::Land,
        };
        let count = |tile, mesh| {
            let parts = objects(tile, Material::Wood, 0.0, shore);
            parts.iter().filter(|part| part.mesh == mesh).count()
        };
        assert_eq!(count((1, 5), MeshKind::BridgeRail), 2);
        assert_eq!(count((1, 5), MeshKind::BridgeEnd), 0);
        assert_eq!(count((0, 5), MeshKind::BridgeRail), 2);
        assert_eq!(count((0, 5), MeshKind::BridgeEnd), 1);
        // Клетка у изгиба берега: сбоку суша, но сходни только в конце моста.
        let bend = |tile| {
            if tile == (0, 6) {
                Shore::Land
            } else {
                shore(tile)
            }
        };
        let parts = objects((0, 5), Material::Wood, 0.0, bend);
        let ends = parts.iter().filter(|part| part.mesh == MeshKind::BridgeEnd);
        assert_eq!(ends.count(), 1);
        // Настил модели ведёт вдоль Z, здесь его повернули вдоль X.
        let deck = objects((1, 5), Material::Wood, 0.0, shore)[0];
        let way = deck.transform.transform_vector3(Vec3::Z).abs();
        assert!(way.abs_diff_eq(Vec3::X, 1e-5));
    }
}
