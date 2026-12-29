//! Список поселенцев справа: кто чем занят. Щелчок выбирает поселенца.

use glam::Vec2;

use super::{activity_name, stock};
use crate::{
    config::Config,
    ui::{Look, Rect, Widget},
    world::{Needs, Scene, SettlerId},
};

/// Сколько букв помещается в строке: самое длинное имя и самое длинное занятие.
const LETTERS: usize = 30;
/// Строки панели запасов, кроме самих запасов: дата и отступы.
const ABOVE: f32 = 3.0;

/// Строка поселенца с номером `index`. `stock`: сколько строк занимают запасы.
fn place(index: usize, stock: usize, cell: Vec2, screen: Vec2) -> Rect {
    let size = (Vec2::new(LETTERS as f32 + 2.0, 1.4) * cell).round();
    let edge = (cell.y * 0.5).round();
    let gap = (cell.y * 0.15).round();
    let top = (stock as f32 + ABOVE) * cell.y + index as f32 * (size.y + gap);
    Rect {
        min: Vec2::new((screen.x - size.x - edge).max(0.0), top).round(),
        size,
    }
}

pub fn press_at(scene: &Scene, point: Vec2, cell: Vec2, screen: Vec2) -> Option<SettlerId> {
    let stock = stock::rows(scene);
    (0..scene.settlers.len())
        .find(|&index| place(index, stock, cell, screen).contains(point))
        .map(SettlerId)
}

pub fn widgets(scene: &Scene, cursor: Option<Vec2>, cell: Vec2, screen: Vec2) -> Vec<Widget> {
    let hovered = cursor.and_then(|cursor| press_at(scene, cursor, cell, screen));
    let stock = stock::rows(scene);
    let settlers = scene.settlers.iter().enumerate();
    settlers
        .map(|(index, settler)| {
            let look = if scene.is_selected(SettlerId(index)) {
                Look::Active
            } else if hovered == Some(SettlerId(index)) {
                Look::Hovered
            } else {
                Look::Button
            };
            let needs = &settler.needs;
            let state =
                trouble(needs, &scene.config).unwrap_or_else(|| activity_name(settler.activity()));
            Widget {
                rect: place(index, stock, cell, screen),
                hotkey: String::new(),
                // Дополняем пробелами: надпись стоит посередине, а строкам
                // списка нужно начинаться друг под другом.
                text: format!("{:<9} {state:<20}", settler.name),
                look,
            }
        })
        .collect()
}

/// Беда важнее занятия: её нужно заметить сразу.
fn trouble(needs: &Needs, config: &Config) -> Option<&'static str> {
    if needs.is_freezing() {
        Some("замерзает!")
    } else if needs.is_starving() {
        Some("голодает!")
    } else if needs.is_exhausted(config) {
        Some("валится с ног!")
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CELL: Vec2 = Vec2::new(9.0, 18.0);
    const SCREEN: Vec2 = Vec2::new(1280.0, 720.0);

    #[test]
    fn click_finds_the_settler_and_the_text_fits() {
        let mut config = Config::default();
        config.settlers.count = crate::world::NAMES.len();
        let mut scene = Scene::generate(1, Default::default(), config.into());
        let rows = widgets(&scene, None, CELL, SCREEN);
        assert_eq!(rows.len(), scene.settlers.len());
        for (index, row) in rows.iter().enumerate() {
            let middle = row.rect.min + row.rect.size / 2.0;
            assert_eq!(
                press_at(&scene, middle, CELL, SCREEN),
                Some(SettlerId(index))
            );
            assert_eq!(row.text.chars().count(), LETTERS, "{}", row.text);
        }
        assert_eq!(press_at(&scene, Vec2::ZERO, CELL, SCREEN), None);

        scene.settlers[1].needs.food = 0.0;
        let row = &widgets(&scene, None, CELL, SCREEN)[1];
        assert!(row.text.contains("голодает"), "{}", row.text);
    }
}
