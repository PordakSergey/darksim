//! Панель внизу экрана: категории и их инструменты.
//!
//! Категория открывается кнопкой, и над ней появляются инструменты. Приказы,
//! которые отдают целой области, лежат отдельно от строительства.

use glam::Vec2;
use winit::keyboard::KeyCode;

use super::build_tool::Tool;
use crate::config::ConstructionConfig;
use crate::ui::{Look, Rect, Widget};
use crate::world::{Material, Structure};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Category {
    Build,
    Orders,
}

const CATEGORIES: [Category; 2] = [Category::Build, Category::Orders];

impl Category {
    pub fn from_key(key: KeyCode) -> Option<Self> {
        CATEGORIES
            .into_iter()
            .find(|category| category.hotkey().0 == key)
    }

    /// Клавиша и как она подписана на кнопке.
    fn hotkey(self) -> (KeyCode, &'static str) {
        match self {
            Self::Build => (KeyCode::KeyB, "B"),
            Self::Orders => (KeyCode::KeyZ, "Z"),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Build => "Строительство",
            Self::Orders => "Приказы",
        }
    }

    /// Инструменты по порядку: первый на клавише 1, второй на 2 и так далее.
    fn tools(self) -> &'static [Tool] {
        match self {
            Self::Build => &[
                Tool::Build(Structure::Wall),
                Tool::Build(Structure::Door),
                Tool::Build(Structure::Window),
                Tool::Build(Structure::Floor),
                Tool::Build(Structure::Torch),
                Tool::Build(Structure::Bed),
                Tool::Build(Structure::Hearth),
                Tool::Build(Structure::Roof),
                Tool::Build(Structure::Bridge),
            ],
            Self::Orders => &[
                Tool::Chop,
                Tool::Demolish,
                Tool::Gather,
                Tool::Stock,
                Tool::Mine,
                Tool::Farm,
                Tool::Fish,
            ],
        }
    }

    fn hint(self) -> &'static str {
        match self {
            Self::Build => "Что построить?",
            Self::Orders => "Приказ для целой области: выберите и протяните",
        }
    }
}

/// Что нажали на панели.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Press {
    Category(Category),
    Tool(Tool),
    Material(Material),
    /// Таблица приоритетов.
    Duties,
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

    /// Верхний край кнопок.
    pub fn top(&self, cell: Vec2, screen: Vec2) -> f32 {
        let places = self.places(cell, screen);
        let tops = places.iter().map(|(_, rect)| rect.min.y);
        tops.fold(screen.y, f32::min)
    }

    /// Правый край нижнего ряда: рядом с ним стоят кнопки скорости.
    pub fn right(&self, cell: Vec2, screen: Vec2) -> f32 {
        let places = self.places(cell, screen);
        let bottom = places
            .iter()
            .map(|(_, rect)| rect.min.y)
            .fold(0.0, f32::max);
        let row = places.iter().filter(|(_, rect)| rect.min.y == bottom);
        row.map(|(_, rect)| rect.min.x + rect.size.x)
            .fold(0.0, f32::max)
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
            _ => return None,
        };
        let tools = self.open.unwrap_or(Category::Build).tools();
        tools.get(digit).copied()
    }

    /// Открывает категорию, где лежит инструмент.
    pub fn show(&mut self, tool: Tool) {
        self.open = CATEGORIES
            .into_iter()
            .find(|category| category.tools().contains(&tool));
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
        self.places(cell, screen).iter().any(|(_, rect)| {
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
        let mut widgets: Vec<Widget> = places
            .iter()
            .map(|&(press, rect)| {
                let is_active = match press {
                    Press::Category(category) => self.open == Some(category),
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
            })
            .collect();
        widgets.extend(self.hint_widget(hovered, view));
        widgets
    }

    fn caption(&self, press: Press) -> (String, String) {
        match press {
            Press::Category(category) => {
                (category.hotkey().1.to_owned(), category.name().to_owned())
            }
            Press::Duties => ("P".to_owned(), "Работы".to_owned()),
            Press::Tool(tool) => {
                let tools = self.open.map_or(&[][..], Category::tools);
                let number = tools.iter().position(|&other| other == tool);
                let hotkey = number.map_or_else(String::new, |i| (i + 1).to_string());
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

    /// Строка над кнопками: что делает инструмент под курсором или выбранный.
    fn hint_widget(&self, hovered: Option<Press>, view: &View) -> Option<Widget> {
        let open = self.open?;
        let (cell, screen) = (view.cell, view.screen);
        let tool = match hovered {
            Some(Press::Tool(tool)) => Some(tool),
            _ => view.active,
        };
        let hint = || match tool {
            Some(tool) => tool.hint_with_cost(self.material, view.costs),
            None => open.hint().to_owned(),
        };
        // Над кнопками подсказка о кнопке, а не о том, что под ними.
        let text = view
            .note
            .clone()
            .filter(|_| hovered.is_none())
            .unwrap_or_else(hint);
        let top = self.top(cell, screen);
        let size = Vec2::new((text.chars().count() + 2) as f32, 1.4) * cell;
        let size = size.round();
        Some(Widget {
            rect: Rect {
                min: Vec2::new((screen.x - size.x) / 2.0, top - gap(cell) - size.y)
                    .max(Vec2::ZERO)
                    .round(),
                size,
            },
            hotkey: String::new(),
            text,
            look: Look::Label,
        })
    }

    /// Места всех кнопок. Снизу вверх: категории, инструменты,
    /// материалы.
    fn places(&self, cell: Vec2, screen: Vec2) -> Vec<(Press, Rect)> {
        let mut bottom = screen.y - gap(cell);
        let mut places = Vec::new();
        let mut categories: Vec<Press> = CATEGORIES.map(Press::Category).to_vec();
        categories.push(Press::Duties);
        self.add_rows(&mut places, &mut bottom, &categories, cell, screen);
        if let Some(open) = self.open {
            let tools: Vec<Press> = open.tools().iter().copied().map(Press::Tool).collect();
            self.add_rows(&mut places, &mut bottom, &tools, cell, screen);
            if open == Category::Build {
                let materials = Material::ALL.map(Press::Material);
                self.add_rows(&mut places, &mut bottom, &materials, cell, screen);
            }
        }
        places
    }

    /// Кладёт кнопки рядами по середине экрана, снизу вверх. Если окно узкое,
    /// рядов будет несколько.
    fn add_rows(
        &self,
        places: &mut Vec<(Press, Rect)>,
        bottom: &mut f32,
        presses: &[Press],
        cell: Vec2,
        screen: Vec2,
    ) {
        let gap = gap(cell);
        // Все кнопки ряда одной ширины, по самой длинной надписи.
        let letters = presses.iter().map(|&press| {
            let (hotkey, text) = self.caption(press);
            hotkey.chars().count() + text.chars().count()
        });
        let letters = letters.max().unwrap_or(0) + 3;
        let size = (Vec2::new(letters as f32, 1.8) * cell).round();

        let fits = ((screen.x - gap) / (size.x + gap)).floor().max(1.0) as usize;
        for row in presses.chunks(fits).rev() {
            let width = row.len() as f32 * (size.x + gap) - gap;
            let start = ((screen.x - width) / 2.0).max(0.0).round();
            for (index, &press) in row.iter().enumerate() {
                let min = Vec2::new(start + index as f32 * (size.x + gap), *bottom - size.y);
                places.push((press, Rect { min, size }));
            }
            *bottom -= size.y + gap;
        }
    }
}

fn gap(cell: Vec2) -> f32 {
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

    const CELL: Vec2 = Vec2::new(9.0, 18.0);
    const SCREEN: Vec2 = Vec2::new(1280.0, 720.0);

    fn opened(category: Category) -> Toolbar {
        Toolbar {
            open: Some(category),
            ..Toolbar::default()
        }
    }

    #[test]
    fn every_button_can_be_pressed_and_stays_on_screen() {
        for screen in [SCREEN, Vec2::new(330.0, 400.0)] {
            for category in CATEGORIES {
                let toolbar = opened(category);
                let places = toolbar.places(CELL, screen);
                let materials = if category == Category::Build { 2 } else { 0 };
                // Ещё одна кнопка открывает таблицу приоритетов.
                let count = CATEGORIES.len() + 1 + category.tools().len() + materials;
                assert_eq!(places.len(), count);
                for &(press, rect) in &places {
                    let center = rect.min + rect.size / 2.0;
                    // Кнопки не перекрываются: в середине каждой только она сама.
                    assert_eq!(toolbar.press_at(center, CELL, screen), Some(press));
                    assert!(rect.min.cmpge(Vec2::ZERO).all(), "{press:?} {screen}");
                    assert!((rect.min + rect.size).cmple(screen).all(), "{press:?}");
                    assert!(toolbar.covers(center, CELL, screen));
                }
            }
        }
        // Открытая категория не сдвигает кнопки скорости.
        let edge = opened(Category::Build).right(CELL, SCREEN);
        assert_eq!(edge, Toolbar::default().right(CELL, SCREEN));
        let middle = SCREEN / 2.0;
        assert!(!opened(Category::Build).covers(middle, CELL, SCREEN));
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
        let look = |text: &str| widgets.iter().find(|w| w.text == text).unwrap().look;
        assert_eq!(look("Стена"), Look::Active);
        assert_eq!(look("Дверь"), Look::Hovered);
        assert_eq!(look("Окно"), Look::Button);
        assert_eq!(look("Строительство"), Look::Active);
        assert_eq!(
            (look("Дерево"), look("Камень")),
            (Look::Active, Look::Button)
        );
        assert_eq!(
            look(&Tool::Build(Structure::Door).hint_with_cost(Material::Wood, &costs)),
            Look::Label,
            "подсказка под курсором"
        );
    }
}
