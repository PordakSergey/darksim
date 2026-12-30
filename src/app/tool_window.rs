//! Окно инструментов: где в нём стоят разделы, кнопки, материалы и подсказка.
//!
//! Открывается справа от столбика кнопок. Если окно игры узкое, встаёт над ним.

use glam::Vec2;

use super::{
    categories::{Category, Group},
    toolbar::{Press, gap},
};
use crate::ui::Rect;
use crate::world::Material;

/// Ширина разделов и кнопок в буквах.
const GROUP: f32 = 14.0;
const TOOL: f32 = 13.0;
/// Больше кнопок в ряду не нужно: окно закрывало бы полмира.
const MOST_COLUMNS: usize = 3;
/// Высота кнопки и строки подсказки в строках текста.
pub const BUTTON: f32 = 1.8;
const LINE: f32 = 1.2;
/// Строк на подсказку: самая длинная должна поместиться целиком.
const HINT_LINES: usize = 2;
const NARROW_HINT_LINES: usize = 3;

pub struct ToolWindow {
    pub frame: Rect,
    pub title: Rect,
    /// «Из чего строить». У приказов материала нет.
    pub material_label: Option<Rect>,
    /// Строки подсказки внизу, сверху вниз.
    pub hint: Vec<Rect>,
    pub buttons: Vec<(Press, Rect)>,
}

impl ToolWindow {
    /// `column`: место столбика кнопок в углу экрана.
    pub fn new(open: Category, group: Group, column: Rect, cell: Vec2, screen: Vec2) -> Self {
        let gap = gap(cell);
        let row = (BUTTON * cell.y).round() + gap;
        let line = (LINE * cell.y).round();
        let is_build = open == Category::Build;
        let groups = if is_build { GROUP * cell.x + gap } else { 0.0 };
        let tool = (TOOL * cell.x).round();
        let columns_in = |width: f32| {
            let columns = (width - 2.0 * gap - groups + gap) / (tool + gap);
            (columns.floor().max(1.0) as usize).min(MOST_COLUMNS + usize::from(!is_build))
        };

        let beside = column.min.x + column.size.x + gap;
        let mut left = beside;
        let mut bottom = screen.y - gap;
        let mut columns = columns_in(screen.x - beside - gap);
        if columns < 2 {
            left = gap;
            bottom = column.min.y - gap;
            columns = columns_in(screen.x - 2.0 * gap);
        }

        let tools: Vec<Press> = if is_build {
            group.tools().iter().copied().map(Press::Tool).collect()
        } else {
            open.tools().into_iter().map(Press::Tool).collect()
        };
        // Окно строительства одной высоты во всех разделах: слева список
        // разделов, поэтому кнопки не прыгают под курсором.
        let rows = if is_build {
            Group::ALL.len()
        } else {
            tools.len().div_ceil(columns)
        };
        let inside = groups + columns as f32 * (tool + gap) - gap;
        let hint_lines = if columns < MOST_COLUMNS {
            NARROW_HINT_LINES
        } else {
            HINT_LINES
        };
        let hints = hint_lines as f32 * line;
        let size = Vec2::new(
            inside + 2.0 * gap,
            row + rows as f32 * row + hints + 2.0 * gap,
        );
        let frame = Rect {
            min: Vec2::new(left, bottom - size.y).max(Vec2::ZERO).round(),
            size: size.round(),
        };

        let start = frame.min + gap;
        let height = row - gap;
        let place = |x: f32, y: f32, width: f32| Rect {
            min: (start + Vec2::new(x, y)).round(),
            size: Vec2::new(width, height).round(),
        };
        let close = height;
        let mut buttons = vec![(Press::Close, place(inside - close, 0.0, close))];
        if is_build {
            for (index, group) in Group::ALL.into_iter().enumerate() {
                let top = (index + 1) as f32 * row;
                buttons.push((Press::Group(group), place(0.0, top, groups - gap)));
            }
        }
        let in_grid = |index: usize, top: usize| {
            let (x, y) = (index % columns, index / columns + top);
            place(groups + x as f32 * (tool + gap), y as f32 * row, tool)
        };
        let tools = tools.into_iter().enumerate();
        buttons.extend(tools.map(|(index, press)| (press, in_grid(index, 1))));
        let material_label = is_build.then(|| Rect {
            size: Vec2::new(inside - groups, height),
            ..in_grid(0, rows - 1)
        });
        if is_build {
            let materials = Material::ALL.map(Press::Material).into_iter().enumerate();
            buttons.extend(materials.map(|(index, press)| (press, in_grid(index, rows))));
        }
        let hint = (0..hint_lines).map(|index| Rect {
            size: Vec2::new(inside, line),
            ..place(0.0, (rows + 1) as f32 * row + index as f32 * line, 0.0)
        });
        Self {
            title: place(0.0, 0.0, inside - close - gap),
            hint: hint.collect(),
            material_label,
            buttons,
            frame,
        }
    }

    /// Делит подсказку на строки по словам и дополняет их пробелами: надписи
    /// ставятся посередине, а читать удобнее от левого края.
    pub fn hint_lines(&self, text: &str, cell: Vec2) -> Vec<String> {
        // По букве на поля с каждой стороны.
        let letters = (self.hint[0].size.x / cell.x) as usize - 2;
        let mut lines = vec![String::new()];
        for word in text.split(' ') {
            let last = lines.last().map_or(0, |line| line.chars().count());
            if last > 0 && last + 1 + word.chars().count() > letters {
                lines.push(String::new());
            }
            if let Some(line) = lines.last_mut() {
                if !line.is_empty() {
                    line.push(' ');
                }
                line.push_str(word);
            }
        }
        lines
            .into_iter()
            .map(|line| format!(" {line:<letters$} "))
            .collect()
    }
}
