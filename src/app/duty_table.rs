//! Таблица приоритетов (P): кто за какую работу берётся и в каком порядке.

use glam::Vec2;

use super::settler_info::skill_name;
use crate::{
    ui::{Look, Rect, Widget},
    world::{Duty, MASTER, Scene, Settler, SettlerId},
};

/// Ширина столбцов в буквах: имена и работы.
const NAME: f32 = 11.0;
const COLUMN: f32 = 10.0;
/// Высота строки в строках текста.
const ROW: f32 = 1.5;
/// Строк над поселенцами: названия работ.
const HEADER: usize = 1;

/// Клетка таблицы: чья работа и какая.
pub type Cell = (SettlerId, Duty);

/// Где стоит таблица. `column`: столбик кнопок в левом нижнем углу.
#[derive(Clone, Copy)]
pub struct Layout {
    pub cell: Vec2,
    pub screen: Vec2,
    pub column: Rect,
}

impl Layout {
    fn gap(self) -> f32 {
        (self.cell.y * 0.15).round()
    }

    /// Вся таблица вместе с подсказкой внизу.
    fn whole(self, settlers: usize) -> Rect {
        let columns = NAME + COLUMN * Duty::ALL.len() as f32 + 1.0;
        let rows = (HEADER + settlers + 1) as f32 * ROW + 0.5;
        let size = (Vec2::new(columns, rows) * self.cell).round();
        // Посередине, но не на столбике. Снизу справа кнопки скорости.
        let speed = (self.cell.y * 2.6).round();
        let beside = self.column.min.x + self.column.size.x + self.gap();
        let mut left = ((self.screen.x - size.x) / 2.0).max(beside);
        let mut bottom = self.screen.y - speed;
        if left + size.x > self.screen.x {
            // Рядом не помещается: встаём над столбиком.
            left = ((self.screen.x - size.x) / 2.0).max(0.0);
            bottom = bottom.min(self.column.min.y - self.gap());
        }
        let top = (bottom - size.y).max(0.0);
        Rect {
            min: Vec2::new(left, top).round(),
            size,
        }
    }

    /// Место в сетке. `column` 0: имена, `row` 0: названия работ.
    fn place(self, settlers: usize, column: usize, row: usize) -> Rect {
        let start = self.whole(settlers).min + Vec2::new(0.5, 0.25) * self.cell;
        let (left, width) = match column {
            0 => (0.0, NAME),
            _ => (NAME + (column - 1) as f32 * COLUMN, COLUMN),
        };
        let min = start + Vec2::new(left, row as f32 * ROW) * self.cell;
        Rect {
            min: min.round(),
            size: (Vec2::new(width, ROW) * self.cell - self.gap()).round(),
        }
    }

    pub fn covers(self, scene: &Scene, point: Vec2) -> bool {
        self.whole(scene.settlers.len()).contains(point)
    }

    pub fn press_at(self, scene: &Scene, point: Vec2) -> Option<Cell> {
        let count = scene.settlers.len();
        let mut cells = (0..count).flat_map(|row| {
            let duties = Duty::ALL.into_iter().enumerate();
            duties.map(move |(column, duty)| (row, column, duty))
        });
        cells
            .find(|&(row, column, _)| self.place(count, column + 1, row + HEADER).contains(point))
            .map(|(row, _, duty)| (SettlerId(row), duty))
    }

    pub fn widgets(self, scene: &Scene, cursor: Option<Vec2>) -> Vec<Widget> {
        let count = scene.settlers.len();
        let hovered = cursor.and_then(|cursor| self.press_at(scene, cursor));
        let label = |rect, text: String| Widget {
            rect,
            hotkey: String::new(),
            text,
            look: Look::Label,
        };
        // Подложка: сквозь щели между клетками не должен просвечивать мир.
        let mut widgets = vec![label(self.whole(count), String::new())];
        for (column, duty) in Duty::ALL.into_iter().enumerate() {
            let rect = self.place(count, column + 1, 0);
            widgets.push(label(rect, duty_name(duty).to_owned()));
        }
        for (index, settler) in scene.settlers.iter().enumerate() {
            let row = index + HEADER;
            let name = format!("{:<9}", settler.name);
            widgets.push(label(self.place(count, 0, row), name));
            for (column, duty) in Duty::ALL.into_iter().enumerate() {
                let is_hovered = hovered == Some((SettlerId(index), duty));
                widgets.push(Widget {
                    look: if is_hovered {
                        Look::Hovered
                    } else {
                        Look::Button
                    },
                    ..label(self.place(count, column + 1, row), cell_text(settler, duty))
                });
            }
        }
        let hint = hovered.and_then(|(SettlerId(index), duty)| {
            let settler = scene.settlers.get(index)?;
            Some(cell_hint(settler, duty))
        });
        let mut rect = self.place(count, 0, count + HEADER);
        rect.size.x = self.whole(count).size.x - self.cell.x;
        widgets.push(label(rect, hint.unwrap_or_else(|| table_hint(scene))));
        widgets
    }
}

fn duty_name(duty: Duty) -> &'static str {
    match duty {
        Duty::Hearth => "Очаг",
        Duty::Build => "Стройка",
        Duty::Farm => "Огород",
        Duty::Gather => "Ягоды",
        Duty::Fish => "Рыбалка",
        Duty::Chop => "Рубка",
        Duty::Mine => "Копание",
        Duty::Haul => "Склад",
    }
}

fn priority_text(settler: &Settler, duty: Duty) -> String {
    let priority = settler.duties.priority(duty);
    priority.map_or_else(|| "-".to_owned(), |level| level.to_string())
}

/// Приоритет, а за ним умение: пять квадратиков, по два уровня в каждом.
fn cell_text(settler: &Settler, duty: Duty) -> String {
    const SQUARES: usize = 5;
    let priority = priority_text(settler, duty);
    let Some(skill) = duty.skill() else {
        return priority;
    };
    let level = settler.character().level(skill).min(MASTER);
    let full = (level as usize * SQUARES).div_ceil(MASTER as usize);
    format!(
        "{priority} {}{}",
        "■".repeat(full),
        "□".repeat(SQUARES - full)
    )
}

fn cell_hint(settler: &Settler, duty: Duty) -> String {
    let name = duty_name(duty).to_lowercase();
    let priority = match settler.duties.priority(duty) {
        Some(level) => format!("приоритет {level}"),
        None => "не делает".to_owned(),
    };
    let skill = duty.skill().map_or_else(String::new, |skill| {
        let level = settler.character().level(skill);
        format!(", умение «{}» {level}", skill_name(skill).to_lowercase())
    });
    format!("{}, {name}: {priority}{skill}", settler.name)
}

/// О работе, которую некому делать, предупреждаем: иначе не понять, почему
/// чертежи стоят нетронутыми.
fn table_hint(scene: &Scene) -> String {
    let is_idle = |duty: &Duty| !scene.settlers.iter().any(|one| one.duties.does(*duty));
    let idle: Vec<String> = Duty::ALL
        .into_iter()
        .filter(is_idle)
        .map(|duty| duty_name(duty).to_lowercase())
        .collect();
    if idle.is_empty() || scene.settlers.is_empty() {
        "1 первым, 4 последним, - не делает. Щелчок: важнее, правой кнопкой: наоборот".to_owned()
    } else {
        format!("Некому делать: {}", idle.join(", "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LAYOUT: Layout = Layout {
        cell: Vec2::new(9.0, 18.0),
        screen: Vec2::new(1280.0, 720.0),
        column: Rect {
            min: Vec2::new(6.0, 600.0),
            size: Vec2::new(153.0, 114.0),
        },
    };

    #[test]
    fn every_cell_can_be_pressed_and_texts_fit() {
        let mut config = crate::config::Config::default();
        config.settlers.count = crate::world::NAMES.len();
        let mut scene = Scene::generate(1, Default::default(), config.into());
        let widgets = LAYOUT.widgets(&scene, None);
        let mut pressed = Vec::new();
        for widget in &widgets {
            let letters = widget.text.chars().count() as f32;
            assert!(
                letters * LAYOUT.cell.x <= widget.rect.size.x,
                "{}",
                widget.text
            );
            let middle = widget.rect.min + widget.rect.size / 2.0;
            assert!(LAYOUT.covers(&scene, middle));
            if widget.look == Look::Button {
                pressed.push(LAYOUT.press_at(&scene, middle).unwrap());
                let hint = LAYOUT.widgets(&scene, Some(middle)).pop().unwrap();
                let width = hint.text.chars().count() as f32 * LAYOUT.cell.x;
                assert!(width <= hint.rect.size.x, "{}", hint.text);
            }
        }
        assert_eq!(pressed.len(), scene.settlers.len() * Duty::ALL.len());
        pressed.dedup();
        assert_eq!(pressed.len(), scene.settlers.len() * Duty::ALL.len());

        // Стройку бросили все: таблица об этом говорит.
        for index in 0..scene.settlers.len() {
            for _ in 0..3 {
                scene.change_duty(SettlerId(index), Duty::Build, 1);
            }
        }
        assert_eq!(table_hint(&scene), "Некому делать: стройка");
    }
}
