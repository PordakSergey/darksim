//! Текстовые панели интерфейса: что написано и где стоит.
//! Ничего не знает о Vulkan: рисует их `render/text`.

mod curtain;

use glam::Vec2;

pub use curtain::Curtain;

/// Отступ панели от края окна и поля вокруг текста, в долях высоты строки.
const MARGIN: f32 = 0.5;

/// Роль строки. Цвет для неё выбирает рендер.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tone {
    Normal,
    Title,
    /// Выбранный пункт меню: подсвечен полосой.
    Selected,
    /// Подсказка мелочью.
    Hint,
}

pub struct Line {
    pub text: String,
    pub tone: Tone,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Anchor {
    TopLeft,
    TopRight,
    /// Столько пикселей слева уже занято.
    BottomLeft(u32),
    Center,
}

pub struct Panel {
    pub anchor: Anchor,
    pub lines: Vec<Line>,
    /// Затемнить всё, что под панелью.
    pub dims_screen: bool,
}

/// Как выглядит виджет.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Look {
    Button,
    Hovered,
    Active,
    /// Просто надпись на тёмном фоне.
    Label,
}

/// Прямоугольник с одной строкой: кнопка или надпись.
pub struct Widget {
    pub rect: Rect,
    /// Клавиша, на которой висит кнопка. Пусто, если такой нет.
    pub hotkey: String,
    pub text: String,
    pub look: Look,
}

impl Widget {
    /// Где начинается надпись: вместе с клавишей она стоит посередине.
    pub fn text_start(&self, cell: Vec2) -> Vec2 {
        let hotkey = self.hotkey.chars().count();
        let space = usize::from(hotkey > 0);
        let letters = hotkey + space + self.text.chars().count();
        let text = Vec2::new(letters as f32, 1.0) * cell;
        (self.rect.min + (self.rect.size - text) / 2.0).round()
    }
}

/// Весь интерфейс одного кадра. Панели рисуются поверх виджетов.
#[derive(Default)]
pub struct Ui {
    pub widgets: Vec<Widget>,
    pub panels: Vec<Panel>,
    /// Экран загрузки поверх всего остального.
    pub curtain: Option<Curtain>,
}

/// Прямоугольник в пикселях, y растёт вниз.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Rect {
    pub min: Vec2,
    pub size: Vec2,
}

impl Rect {
    pub fn contains(self, point: Vec2) -> bool {
        point.cmpge(self.min).all() && point.cmplt(self.min + self.size).all()
    }
}

impl Panel {
    /// Обычный текст в левом верхнем углу.
    pub fn plain(text: &str) -> Self {
        let line = |text: &str| Line {
            text: text.to_owned(),
            tone: Tone::Normal,
        };
        Self {
            anchor: Anchor::TopLeft,
            lines: text.lines().map(line).collect(),
            dims_screen: false,
        }
    }

    /// Место всей панели. `cell`: размер одной буквы, `screen`: размер окна.
    pub fn rect(&self, cell: Vec2, screen: Vec2) -> Rect {
        let columns = self.lines.iter().map(|line| line.text.chars().count());
        let columns = columns.max().unwrap_or(0);
        let text = Vec2::new(columns as f32, self.lines.len() as f32) * cell;
        let size = text + 2.0 * margin(cell);
        let min = match self.anchor {
            Anchor::TopLeft => Vec2::splat(margin(cell)),
            Anchor::TopRight => Vec2::new(screen.x - size.x - margin(cell), margin(cell)),
            Anchor::BottomLeft(taken) => Vec2::new(
                taken as f32 + margin(cell),
                screen.y - size.y - margin(cell),
            ),
            Anchor::Center => (screen - size) / 2.0,
        };
        // Целые пиксели, иначе буквы станут рваными. В крошечном окне панель
        // не помещается: пусть обрежется конец, а не начало.
        Rect {
            min: min.max(Vec2::ZERO).round(),
            size,
        }
    }

    /// Место строки, во всю ширину панели.
    pub fn line_rect(&self, index: usize, cell: Vec2, screen: Vec2) -> Rect {
        let panel = self.rect(cell, screen);
        Rect {
            min: panel.min + Vec2::new(0.0, margin(cell) + index as f32 * cell.y),
            size: Vec2::new(panel.size.x, cell.y),
        }
    }

    /// Где начинается текст строки.
    pub fn text_start(&self, index: usize, cell: Vec2, screen: Vec2) -> Vec2 {
        self.line_rect(index, cell, screen).min + Vec2::new(margin(cell), 0.0)
    }

    /// Номер строки под точкой.
    pub fn line_at(&self, point: Vec2, cell: Vec2, screen: Vec2) -> Option<usize> {
        (0..self.lines.len()).find(|&i| self.line_rect(i, cell, screen).contains(point))
    }
}

fn margin(cell: Vec2) -> f32 {
    (cell.y * MARGIN).round()
}

#[cfg(test)]
mod tests {
    use super::*;

    const CELL: Vec2 = Vec2::new(10.0, 20.0);
    const SCREEN: Vec2 = Vec2::new(801.0, 601.0);

    #[test]
    fn centered_panel_finds_its_lines() {
        let mut panel = Panel::plain("раз\nдлинная строка\nтри");
        panel.anchor = Anchor::Center;
        let rect = panel.rect(CELL, SCREEN);
        assert_eq!(rect.size, Vec2::new(14.0 * 10.0 + 20.0, 3.0 * 20.0 + 20.0));
        assert_eq!(rect.min, rect.min.round());
        assert!((rect.min + rect.size / 2.0 - SCREEN / 2.0).length() < 1.0);

        for index in 0..3 {
            let start = panel.text_start(index, CELL, SCREEN);
            let point = start + CELL / 2.0;
            assert_eq!(panel.line_at(point, CELL, SCREEN), Some(index));
        }
        assert_eq!(panel.line_at(Vec2::ZERO, CELL, SCREEN), None);
    }

    #[test]
    fn top_right_panel_touches_the_right_edge() {
        let mut panel = Panel::plain("Древесина 12");
        panel.anchor = Anchor::TopRight;
        let rect = panel.rect(CELL, SCREEN);
        assert_eq!(rect.min.x + rect.size.x + margin(CELL), SCREEN.x);
    }

    #[test]
    fn panel_stays_visible_in_a_tiny_window() {
        let mut panel = Panel::plain("очень длинная строка");
        panel.anchor = Anchor::Center;
        assert_eq!(panel.rect(CELL, Vec2::splat(30.0)).min, Vec2::ZERO);
    }
}
