//! Столбик кнопок в левом нижнем углу и окно, которое он открывает.
//!
//! Приказы, которые отдают целой области, лежат отдельно от строительства. Что
//! за какой кнопкой, записано в `categories.rs`, раскладка окна в
//! `tool_window.rs`.

use glam::Vec2;
use winit::keyboard::KeyCode;

use super::{
    build_tool::Tool,
    categories::{Category, Group},
    tool_window::{BUTTON, ToolWindow},
};
use crate::config::ConstructionConfig;
use crate::ui::{Look, Rect, Widget};
use crate::world::Material;

/// Что нажали на панели.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Press {
    Category(Category),
    /// Раздел построек.
    Group(Group),
    Tool(Tool),
    Material(Material),
    /// Таблица приоритетов.
    Duties,
    /// Крестик в углу окна.
    Close,
}

/// Всё, от чего зависит вид панели.
pub struct View<'a> {
    /// Выбранный инструмент.
    pub active: Option<Tool>,
    /// Где мышь.
    pub cursor: Option<Vec2>,
    /// Чем заменить подсказку, когда игрок уже примеряет постройку.
    pub note: Option<String>,
    /// Цены для подсказок.
    pub costs: &'a ConstructionConfig,
    /// Размер буквы и окна в пикселях.
    pub cell: Vec2,
    pub screen: Vec2,
}

#[derive(Default)]
pub struct Toolbar {
    pub open: Option<Category>,
    /// Раздел построек. Запоминается, пока окно закрыто.
    pub group: Group,
    /// Из чего строить. Выбор общий для всех построек и запоминается.
    pub material: Material,
    /// Открыта ли таблица приоритетов. Вместе с категорией не бывает.
    pub is_table_open: bool,
}

impl Toolbar {
    /// Открывает категорию, а если она уже открыта, закрывает.
    pub fn toggle(&mut self, category: Category) {
        self.open = (self.open != Some(category)).then_some(category);
        self.is_table_open = false;
    }

    /// Открывает или закрывает таблицу приоритетов.
    pub fn toggle_table(&mut self) {
        self.is_table_open = !self.is_table_open;
        self.open = None;
    }

    /// Столбик кнопок целиком.
    pub fn column(&self, cell: Vec2, screen: Vec2) -> Rect {
        let gap = gap(cell);
        let presses = Self::column_presses();
        let letters = presses.iter().map(|&press| {
            let (hotkey, text) = self.caption(press);
            hotkey.chars().count() + text.chars().count()
        });
        let letters = letters.max().unwrap_or(0) + 3;
        let button = (Vec2::new(letters as f32, BUTTON) * cell).round();
        let height = presses.len() as f32 * (button.y + gap) - gap;
        Rect {
            min: Vec2::new(gap, (screen.y - gap - height).max(0.0)).round(),
            size: Vec2::new(button.x, height),
        }
    }

    fn column_presses() -> Vec<Press> {
        let categories = Category::ALL.into_iter().map(Press::Category);
        categories.chain([Press::Duties]).collect()
    }

    /// Правый верхний угол всего, что открыто: дальше место для других кнопок.
    pub fn corner(&self, cell: Vec2, screen: Vec2) -> Vec2 {
        let column = self.column(cell, screen);
        let window = self.window(cell, screen).map(|window| window.frame);
        let rects = [Some(column), window].into_iter().flatten();
        rects.fold(Vec2::new(0.0, screen.y), |corner, rect| {
            Vec2::new(
                corner.x.max(rect.min.x + rect.size.x),
                corner.y.min(rect.min.y),
            )
        })
    }

    fn window(&self, cell: Vec2, screen: Vec2) -> Option<ToolWindow> {
        let column = self.column(cell, screen);
        let open = self.open?;
        Some(ToolWindow::new(open, self.group, column, cell, screen))
    }

    /// Инструмент по цифре. Пока ничего не открыто, цифры относятся
    /// к строительству: им пользуются чаще всего.
    pub fn tool_for_key(&self, key: KeyCode) -> Option<Tool> {
        let digit = match key {
            KeyCode::Digit1 => 0,
            KeyCode::Digit2 => 1,
            KeyCode::Digit3 => 2,
            KeyCode::Digit4 => 3,
            KeyCode::Digit5 => 4,
            KeyCode::Digit6 => 5,
            KeyCode::Digit7 => 6,
            KeyCode::Digit8 => 7,
            KeyCode::Digit9 => 8,
            KeyCode::Digit0 => 9,
            _ => return None,
        };
        let tools = self.open.unwrap_or(Category::Build).tools();
        tools.get(digit).copied()
    }

    /// Открывает окно и раздел, где лежит инструмент.
    pub fn show(&mut self, tool: Tool) {
        let mut all = Category::ALL.into_iter();
        self.open = all.find(|category| category.tools().contains(&tool));
        self.group = Group::of(tool).unwrap_or(self.group);
        self.is_table_open = false;
    }

    /// Что под курсором.
    pub fn press_at(&self, point: Vec2, cell: Vec2, screen: Vec2) -> Option<Press> {
        self.places(cell, screen)
            .into_iter()
            .find(|(_, rect)| rect.contains(point))
            .map(|(press, _)| press)
    }

    /// Закрывает ли панель эту точку. Щелчки по ней не должны уходить в мир,
    /// даже если попали между кнопками.
    pub fn covers(&self, point: Vec2, cell: Vec2, screen: Vec2) -> bool {
        let gap = gap(cell);
        let window = self.window(cell, screen).map(|window| window.frame);
        let rects = [Some(self.column(cell, screen)), window];
        rects.into_iter().flatten().any(|rect| {
            Rect {
                min: rect.min - gap,
                size: rect.size + 2.0 * gap,
            }
            .contains(point)
        })
    }

    pub fn widgets(&self, view: &View) -> Vec<Widget> {
        let &View {
            active,
            cursor,
            cell,
            screen,
            ..
        } = view;
        let places = self.places(cell, screen);
        let hovered = cursor.and_then(|cursor| self.press_at(cursor, cell, screen));
        let mut widgets = self.window_labels(hovered, view);
        widgets.extend(places.iter().map(|&(press, rect)| {
            let is_active = match press {
                Press::Category(category) => self.open == Some(category),
                Press::Group(group) => self.group == group,
                Press::Close => false,
                Press::Tool(tool) => active == Some(tool),
                Press::Material(material) => self.material == material,
                Press::Duties => self.is_table_open,
            };
            let look = if is_active {
                Look::Active
            } else if hovered == Some(press) {
                Look::Hovered
            } else {
                Look::Button
            };
            let (hotkey, text) = self.caption(press);
            Widget {
                rect,
                hotkey,
                text,
                look,
            }
        }));
        widgets
    }

    fn caption(&self, press: Press) -> (String, String) {
        match press {
            Press::Category(category) => {
                (category.hotkey().1.to_owned(), category.name().to_owned())
            }
            Press::Duties => ("P".to_owned(), "Работы".to_owned()),
            Press::Group(group) => (String::new(), group.name().to_owned()),
            Press::Close => (String::new(), "×".to_owned()),
            Press::Tool(tool) => {
                let tools = self.open.map_or_else(Vec::new, Category::tools);
                let number = tools.iter().position(|&other| other == tool);
                // Десятый инструмент на клавише 0.
                let hotkey = number.map_or_else(String::new, |i| ((i + 1) % 10).to_string());
                (hotkey, capitalized(tool.name()))
            }
            Press::Material(material) => {
                // Клавиша подписана на том, что она включит.
                let hotkey = if self.material == material { "" } else { "M" };
                let name = match material {
                    Material::Wood => "Дерево",
                    Material::Stone => "Камень",
                };
                (hotkey.to_owned(), name.to_owned())
            }
        }
    }

    /// Подложка окна, заголовок и подсказка: что делает инструмент под курсором
    /// или выбранный.
    fn window_labels(&self, hovered: Option<Press>, view: &View) -> Vec<Widget> {
        let cell = view.cell;
        let (Some(open), Some(window)) = (self.open, self.window(cell, view.screen)) else {
            return Vec::new();
        };
        let tool = match hovered {
            Some(Press::Tool(tool)) => Some(tool),
            _ => view.active,
        };
        let hint = || match tool {
            Some(tool) => tool.hint_with_cost(self.material, view.costs),
            None => open.hint().to_owned(),
        };
        // Над кнопками подсказка о кнопке, а не о том, что под ними.
        let note = view.note.clone().filter(|_| hovered.is_none());
        let hint = window.hint_lines(&note.unwrap_or_else(hint), cell);
        let label = |rect, text: String| Widget {
            rect,
            hotkey: String::new(),
            text,
            look: Look::Label,
        };
        let mut labels = vec![
            label(window.frame, String::new()),
            label(window.title, open.name().to_owned()),
        ];
        let material = window.material_label;
        labels.extend(material.map(|rect| label(rect, "Из чего строить".to_owned())));
        // Пустые строки тоже рисуем: иначе полоса подсказки меняла бы высоту.
        let lines = hint.into_iter().chain(std::iter::repeat(String::new()));
        labels.extend(
            window
                .hint
                .iter()
                .zip(lines)
                .map(|(&rect, text)| label(rect, text)),
        );
        labels
    }

    /// Места всех кнопок: столбик и открытое окно.
    fn places(&self, cell: Vec2, screen: Vec2) -> Vec<(Press, Rect)> {
        let column = self.column(cell, screen);
        let gap = gap(cell);
        let presses = Self::column_presses();
        let height = (column.size.y + gap) / presses.len() as f32;
        let button = |(index, press): (usize, Press)| {
            let rect = Rect {
                min: column.min + Vec2::new(0.0, index as f32 * height),
                size: Vec2::new(column.size.x, height - gap),
            };
            (press, rect)
        };
        let mut places: Vec<(Press, Rect)> = presses.into_iter().enumerate().map(button).collect();
        places.extend(
            self.window(cell, screen)
                .into_iter()
                .flat_map(|window| window.buttons),
        );
        places
    }
}

/// Щель между кнопками.
pub fn gap(cell: Vec2) -> f32 {
    (cell.y * 0.35).round()
}

pub fn capitalized(text: &str) -> String {
    let mut letters = text.chars();
    letters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(letters).collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::Structure;

    const CELL: Vec2 = Vec2::new(9.0, 18.0);
    const SCREEN: Vec2 = Vec2::new(1280.0, 720.0);

    fn opened(category: Category) -> Toolbar {
        Toolbar {
            open: Some(category),
            ..Toolbar::default()
        }
    }

    fn is_inside(rect: Rect, outer: Rect) -> bool {
        rect.min.cmpge(outer.min).all()
            && (rect.min + rect.size).cmple(outer.min + outer.size).all()
    }

    #[test]
    fn every_button_can_be_pressed_and_stays_on_screen() {
        let costs = crate::config::Config::default().construction;
        // Обычное окно, узкое и совсем узкое: там окно инструментов над столбиком.
        for screen in [SCREEN, Vec2::new(640.0, 480.0), Vec2::new(420.0, 600.0)] {
            let whole = Rect {
                min: Vec2::ZERO,
                size: screen,
            };
            let orders = (Category::Orders, Group::default());
            let groups = Group::ALL.map(|group| (Category::Build, group));
            for (open, group) in groups.into_iter().chain([orders]) {
                let toolbar = Toolbar {
                    group,
                    ..opened(open)
                };
                let places = toolbar.places(CELL, screen);
                let window = toolbar.window(CELL, screen).unwrap();
                for &(press, rect) in &places {
                    let center = rect.min + rect.size / 2.0;
                    // Кнопки не перекрываются: в середине каждой только она сама.
                    let found = places.iter().filter(|(_, rect)| rect.contains(center));
                    assert_eq!(found.count(), 1, "{press:?} {screen}");
                    assert_eq!(toolbar.press_at(center, CELL, screen), Some(press));
                    assert!(is_inside(rect, whole), "{press:?} {screen}");
                    assert!(toolbar.covers(center, CELL, screen));
                    let letters = toolbar.caption(press);
                    let letters = letters.0.chars().count() + letters.1.chars().count() + 1;
                    assert!(letters as f32 * CELL.x <= rect.size.x, "{press:?}");
                }
                for (_, rect) in &window.buttons {
                    assert!(is_inside(*rect, window.frame));
                }
                // Подсказка к любому инструменту помещается целиком.
                for tool in open.tools() {
                    let hint = tool.hint_with_cost(Material::Stone, &costs);
                    let lines = window.hint_lines(&hint, CELL);
                    assert!(lines.len() <= window.hint.len(), "{hint} {screen}");
                }
            }
        }
        let middle = SCREEN / 2.0;
        assert!(!Toolbar::default().covers(middle, CELL, SCREEN));
    }

    #[test]
    fn every_building_is_in_one_group() {
        let tools = Category::Build.tools();
        assert_eq!(tools.len(), 10, "у каждой постройки своя цифра");
        for (index, &tool) in tools.iter().enumerate() {
            assert_eq!(tools.iter().position(|&other| other == tool), Some(index));
            let mut toolbar = Toolbar::default();
            toolbar.show(tool);
            assert_eq!(toolbar.open, Some(Category::Build));
            assert!(toolbar.group.tools().contains(&tool));
        }
        assert_eq!(Group::of(Tool::Chop), None);
    }

    #[test]
    fn digits_belong_to_the_open_category() {
        let mut toolbar = Toolbar::default();
        assert_eq!(
            toolbar.tool_for_key(KeyCode::Digit1),
            Some(Tool::Build(Structure::Wall))
        );
        toolbar.toggle(Category::Orders);
        assert_eq!(toolbar.tool_for_key(KeyCode::Digit1), Some(Tool::Chop));
        assert_eq!(toolbar.tool_for_key(KeyCode::Digit8), None);
        let hearth = Tool::Build(Structure::Hearth);
        let mut fresh = Toolbar::default();
        assert_eq!(fresh.tool_for_key(KeyCode::Digit0), Some(hearth));
        fresh.show(hearth);
        assert_eq!(fresh.caption(Press::Tool(hearth)).0, "0");
        toolbar.toggle(Category::Orders);
        assert_eq!(toolbar.open, None, "второе нажатие закрывает");
        toolbar.toggle_table();
        assert!(toolbar.is_table_open);
        toolbar.show(Tool::Demolish);
        assert!(!toolbar.is_table_open, "таблица уступает место категории");
        assert_eq!(toolbar.open, Some(Category::Orders));
    }

    #[test]
    fn active_and_hovered_buttons_stand_out() {
        let toolbar = opened(Category::Build);
        let places = toolbar.places(CELL, SCREEN);
        let (_, door) = places
            .iter()
            .find(|(press, _)| *press == Press::Tool(Tool::Build(Structure::Door)))
            .unwrap();
        let cursor = Some(door.min + door.size / 2.0);
        let costs = crate::config::Config::default().construction;
        let widgets = toolbar.widgets(&View {
            active: Some(Tool::Build(Structure::Wall)),
            cursor,
            note: None,
            costs: &costs,
            cell: CELL,
            screen: SCREEN,
        });
        // Заголовок окна называется так же, как кнопка: ищем только кнопки.
        let buttons = widgets.iter().filter(|w| w.look != Look::Label);
        let buttons: Vec<&Widget> = buttons.collect();
        let look = |text: &str| buttons.iter().find(|w| w.text == text).unwrap().look;
        assert_eq!(look("Стена"), Look::Active);
        assert_eq!(look("Дверь"), Look::Hovered);
        assert_eq!(look("Окно"), Look::Button);
        assert_eq!(look("Строительство"), Look::Active);
        assert_eq!(
            (look("Дерево"), look("Камень")),
            (Look::Active, Look::Button)
        );
        let hint = Tool::Build(Structure::Door).hint_with_cost(Material::Wood, &costs);
        let start: String = hint.chars().take(20).collect();
        let is_shown = |w: &Widget| w.look == Look::Label && w.text.contains(&start);
        assert!(widgets.iter().any(is_shown), "подсказка под курсором");
    }
}
