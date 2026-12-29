//! Экран загрузки: закрывает всю игру, пока готовится другой мир.

use glam::Vec2;

use super::Rect;

/// Ширина полосы в буквах.
const BAR_WIDTH: f32 = 40.0;

pub struct Curtain {
    pub title: String,
    /// Что делается сейчас, строка под полосой.
    pub step: String,
    /// Какая часть готова, от 0 до 1.
    pub progress: f32,
    /// 1: игры за экраном не видно, 0: экрана уже нет.
    pub opacity: f32,
}

impl Curtain {
    /// Место всей полосы. `cell`: размер одной буквы, `screen`: размер окна.
    pub fn bar(&self, cell: Vec2, screen: Vec2) -> Rect {
        let width = (BAR_WIDTH * cell.x).min(screen.x - 4.0 * cell.x).max(0.0);
        let size = Vec2::new(width, cell.y * 0.5).round();
        Rect {
            min: ((screen - size) / 2.0).round(),
            size,
        }
    }

    /// Заполненная часть полосы.
    pub fn filled(&self, cell: Vec2, screen: Vec2) -> Rect {
        let bar = self.bar(cell, screen);
        let width = (bar.size.x * self.progress.clamp(0.0, 1.0)).round();
        Rect {
            size: bar.size.with_x(width),
            ..bar
        }
    }

    /// Где начинаются название (над полосой) и нынешнее дело (под ней).
    pub fn text_starts(&self, cell: Vec2, screen: Vec2) -> [Vec2; 2] {
        let bar = self.bar(cell, screen);
        let left = |text: &str| (screen.x - text.chars().count() as f32 * cell.x) / 2.0;
        [
            Vec2::new(left(&self.title), bar.min.y - 2.0 * cell.y).round(),
            Vec2::new(left(&self.step), bar.min.y + bar.size.y + cell.y).round(),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CELL: Vec2 = Vec2::new(10.0, 20.0);
    const SCREEN: Vec2 = Vec2::new(800.0, 600.0);

    fn curtain(progress: f32) -> Curtain {
        Curtain {
            title: "Загрузка".to_owned(),
            step: "Читаем".to_owned(),
            progress,
            opacity: 1.0,
        }
    }

    #[test]
    fn bar_fills_from_left_to_right() {
        let bar = curtain(0.0).bar(CELL, SCREEN);
        assert_eq!(bar.min.x * 2.0 + bar.size.x, SCREEN.x);
        let width = |progress| curtain(progress).filled(CELL, SCREEN).size.x;
        assert_eq!(width(0.0), 0.0);
        assert_eq!(width(0.5), bar.size.x / 2.0);
        assert_eq!(width(1.5), bar.size.x);
        assert_eq!(curtain(0.5).filled(CELL, SCREEN).min, bar.min);
    }

    #[test]
    fn texts_do_not_touch_the_bar() {
        let curtain = curtain(0.5);
        let bar = curtain.bar(CELL, SCREEN);
        let [title, step] = curtain.text_starts(CELL, SCREEN);
        assert!(title.y + CELL.y < bar.min.y);
        assert!(step.y > bar.min.y + bar.size.y);
        // В крошечном окне полоса исчезает, но ничего не ломается.
        assert_eq!(curtain.bar(CELL, Vec2::splat(20.0)).size.x, 0.0);
    }
}
