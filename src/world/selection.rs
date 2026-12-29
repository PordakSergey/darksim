//! Белое кольцо на земле вокруг выбранного. Сам объект не перекрашиваем:
//! так видно его настоящий цвет.

use glam::Vec3;

use super::{
    area::TilePos,
    map,
    scene::{MeshKind, Scene, Selection},
};

/// Рисует его `shaders/ring.glsl` прямо по поверхности земли и пола.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Ring {
    pub center: Vec3,
    pub radius: f32,
}

const SETTLER: f32 = 0.40;
/// Лежащий длиннее, и кровать не должна закрыть кольцо целиком.
const SLEEPER: f32 = 0.85;
const PILE: f32 = 0.52;
const BUSH: f32 = 0.58;
const ORE: f32 = 0.62;

impl Scene {
    /// Кольцо вокруг выбранного поселенца, дерева, куста, кучи или руды.
    /// У комнаты кольца нет, она выделяется клетками.
    pub fn selection_ring(&self) -> Option<Ring> {
        let on_tile = |tile: TilePos, radius| Ring {
            center: map::tile_center(tile.0, tile.1).with_y(self.tile_height(tile)),
            radius,
        };
        match self.selection? {
            Selection::Settler(_) => {
                let settler = self.selected_settler()?;
                let is_asleep = settler.sleeping_place().is_some();
                Some(Ring {
                    // Высота земли, а не ступней: спящий лежит на кровати.
                    center: settler.place().with_y(self.surface_height(settler.tile())),
                    radius: if is_asleep { SLEEPER } else { SETTLER },
                })
            }
            Selection::Pile(tile) => Some(on_tile(tile, PILE)),
            Selection::Bush(tile) => Some(on_tile(tile, BUSH)),
            Selection::Object(id) => {
                let object = self.objects.get(&id)?;
                // Кольцо чуть шире кроны, иначе сверху его не видно.
                let radius = match object.mesh {
                    MeshKind::Oak => 0.90,
                    MeshKind::Spruce | MeshKind::Pine => 0.72,
                    _ => 0.55,
                };
                Some(Ring {
                    center: object.transform.w_axis.truncate(),
                    radius: radius * object.transform.x_axis.truncate().length(),
                })
            }
            Selection::Tile(tile) => self.map.ore(tile).map(|_| on_tile(tile, ORE)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{Mark, items::Item, settlers::SettlerId};

    #[test]
    fn ring_surrounds_the_selected_and_keeps_its_color() {
        let mut scene = Scene::generate(1, Default::default(), Default::default());
        assert_eq!(scene.selection_ring(), None);

        let place = scene.settlers[0].place();
        let tile = scene.settlers[0].tile();
        scene.drop_items(tile, Item::Stone, 3);
        let pile = scene.piles().iter().next().unwrap().0;
        let tree = *scene.objects.keys().next().unwrap();
        for selection in [
            Selection::Settler(SettlerId(0)),
            Selection::Pile(pile),
            Selection::Object(tree),
        ] {
            scene.selection = Some(selection);
            let ring = scene.selection_ring().unwrap();
            assert!((0.3..1.5).contains(&ring.radius), "{selection:?}");
            let is_painted = |(_, mark): &(_, Mark)| *mark == Mark::Selected;
            assert!(!scene.visible().iter().any(is_painted), "{selection:?}");
        }
        scene.selection = Some(Selection::Settler(SettlerId(0)));
        let center = scene.selection_ring().unwrap().center;
        assert_eq!((center.x, center.z), (place.x, place.z));
        scene.selection = Some(Selection::Tile(tile));
        assert_eq!(scene.selection_ring(), None);
    }
}
