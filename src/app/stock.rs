//! Запасы в правом верхнем углу: чего и сколько лежит на карте.

use super::{thing_info::material_name, toolbar::capitalized};
use crate::world::{Item, Scene};

/// Что показывать. Дерево, камень и еда видны всегда, а руда, только когда её
/// добыли: иначе список занял бы пол-экрана.
fn items(scene: &Scene) -> impl Iterator<Item = Item> {
    Item::ALL.into_iter().filter(|&item| {
        !matches!(item, Item::Ore(_)) || scene.piles().count(item) > 0 || scene.missing(item) > 0
    })
}

/// Сколько строк займут запасы: под ними стоит список поселенцев.
pub fn rows(scene: &Scene) -> usize {
    items(scene).count()
}

pub fn text(scene: &Scene) -> String {
    let lines = items(scene).map(|item| {
        let (count, missing) = (scene.piles().count(item), scene.missing(item));
        let mut line = format!("{:<9} {count}", capitalized(material_name(item)));
        if missing > 0 {
            line += &format!(", нужно {missing}");
        }
        line
    });
    lines.collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::Ore;

    #[test]
    fn ore_appears_when_it_is_dug() {
        let mut scene = Scene::generate(1, Default::default(), Default::default());
        let before = rows(&scene);
        assert_eq!(text(&scene).lines().count(), before);
        assert!(!text(&scene).contains("Золото"));
        let tile = scene.settlers[0].tile();
        scene.drop_items(tile, Item::Ore(Ore::Gold), 2);
        assert_eq!(rows(&scene), before + 1);
        assert!(text(&scene).contains("Золото    2"));
    }
}
