//! Меню (Esc): сохранения, а на отдельной странице настройки. Пока оно открыто,
//! игра на паузе.

use super::{
    settings::{GrassAmount, Settings},
    thing_info::moment_text,
};
use crate::{
    save::{Moment, Saves, Slot},
    ui::{Anchor, Line, Panel, Tone},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Item {
    Continue,
    Save,
    Load(Slot),
    /// Открыть страницу настроек.
    Settings,
    Volume,
    Ambience,
    Vsync,
    FpsLimit,
    Fullscreen,
    Grass,
    Sensitivity,
    DebugPanel,
    /// Вернуться из настроек.
    Back,
    Quit,
}

/// Страница меню.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
enum Page {
    #[default]
    Main,
    Settings,
}

impl Page {
    fn title(self) -> &'static str {
        match self {
            Self::Main => "Пауза",
            Self::Settings => "Настройки",
        }
    }

    fn items(self) -> &'static [Item] {
        match self {
            Self::Main => &[
                Item::Continue,
                Item::Save,
                Item::Load(Slot::Manual),
                Item::Load(Slot::Auto),
                Item::Load(Slot::Previous),
                Item::Settings,
                Item::Quit,
            ],
            Self::Settings => &[
                Item::Volume,
                Item::Ambience,
                Item::Vsync,
                Item::FpsLimit,
                Item::Fullscreen,
                Item::Grass,
                Item::Sensitivity,
                Item::DebugPanel,
                Item::Back,
            ],
        }
    }

    fn hints(self) -> [&'static str; 2] {
        match self {
            Self::Main => ["Мышь или стрелки: выбрать", "Esc: вернуться в игру"],
            Self::Settings => ["Мышь или стрелки: выбрать и изменить", "Esc: назад"],
        }
    }
}

/// Строк над первым пунктом: заголовок и пустая.
const HEADER: usize = 2;
/// Ширина столбца с названиями, в буквах.
const LABEL_WIDTH: usize = 30;
const VALUE_WIDTH: usize = 12;

/// Что должно сделать приложение после действия в меню.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Outcome {
    Nothing,
    SettingsChanged,
    /// Открылась другая страница меню. Приложению делать нечего.
    PageTurned,
    Save,
    Load(Slot),
    Close,
    Quit,
}

#[derive(Default)]
pub struct Menu {
    page: Page,
    /// Номер выбранного пункта на странице.
    selected: usize,
    /// Когда сделано каждое сохранение, в порядке `Slot::ALL`.
    saves: [Option<Moment>; Slot::ALL.len()],
}

impl Menu {
    pub fn new(saves: &Saves) -> Self {
        Self {
            page: Page::Main,
            selected: 0,
            saves: Slot::ALL.map(|slot| saves.moment(slot)),
        }
    }

    fn item(&self) -> Item {
        self.page.items()[self.selected]
    }

    fn open(&mut self, page: Page) {
        // Вернувшись из настроек, стоим на том же пункте, с которого ушли.
        let entrance = page.items().iter().position(|&item| item == Item::Settings);
        self.selected = entrance.unwrap_or(0);
        self.page = page;
    }

    /// Esc: из настроек в главное меню, а оттуда в игру.
    pub fn back(&mut self) -> Outcome {
        match self.page {
            Page::Main => Outcome::Close,
            Page::Settings => {
                self.open(Page::Main);
                Outcome::PageTurned
            }
        }
    }

    fn moment(&self, slot: Slot) -> Option<Moment> {
        self.saves[slot as usize]
    }

    /// Переходит к соседнему пункту, по кругу.
    pub fn move_selection(&mut self, step: i32) {
        let count = self.page.items().len() as i32;
        self.selected = (self.selected as i32 + step).rem_euclid(count) as usize;
    }

    /// Выбирает пункт в строке панели. Возвращает `false`, если пункта там нет.
    pub fn select_line(&mut self, line: usize) -> bool {
        let item = line
            .checked_sub(HEADER)
            .filter(|&index| index < self.page.items().len());
        if let Some(index) = item {
            self.selected = index;
        }
        item.is_some()
    }

    /// Enter или щелчок по пункту.
    pub fn activate(&mut self, settings: &mut Settings) -> Outcome {
        match self.item() {
            Item::Continue => Outcome::Close,
            Item::Quit => Outcome::Quit,
            Item::Settings => {
                self.open(Page::Settings);
                Outcome::PageTurned
            }
            Item::Back => self.back(),
            Item::Save => Outcome::Save,
            Item::Load(slot) if self.moment(slot).is_some() => Outcome::Load(slot),
            Item::Load(_) => Outcome::Nothing,
            _ => self.change(settings, 1),
        }
    }

    /// Меняет значение: `step` 1 вправо, -1 влево.
    pub fn change(&self, settings: &mut Settings, step: i32) -> Outcome {
        let before = settings.clone();
        match self.item() {
            Item::Continue
            | Item::Save
            | Item::Load(_)
            | Item::Settings
            | Item::Back
            | Item::Quit => {}
            Item::Volume => settings.volume = Settings::changed_volume(settings.volume, step),
            Item::Ambience => {
                settings.ambience = Settings::changed_volume(settings.ambience, step);
            }
            Item::Vsync => settings.vsync = !settings.vsync,
            Item::FpsLimit => settings.change_fps_limit(step),
            Item::Fullscreen => settings.fullscreen = !settings.fullscreen,
            Item::Grass => settings.grass = settings.grass.changed(step),
            Item::Sensitivity => settings.change_sensitivity(step),
            Item::DebugPanel => settings.debug_panel = !settings.debug_panel,
        }
        if *settings == before {
            Outcome::Nothing
        } else {
            Outcome::SettingsChanged
        }
    }

    pub fn panel(&self, settings: &Settings) -> Panel {
        let line = |text: String, tone| Line { text, tone };
        let mut lines = vec![
            line(self.page.title().to_owned(), Tone::Title),
            line(String::new(), Tone::Normal),
        ];
        for (index, &item) in self.page.items().iter().enumerate() {
            let tone = if index == self.selected {
                Tone::Selected
            } else {
                Tone::Normal
            };
            lines.push(line(self.item_text(item, settings), tone));
        }
        lines.push(line(String::new(), Tone::Normal));
        for hint in self.page.hints() {
            lines.push(line(hint.to_owned(), Tone::Hint));
        }
        Panel {
            anchor: Anchor::Center,
            lines,
            dims_screen: true,
        }
    }
}

impl Menu {
    fn item_text(&self, item: Item, settings: &Settings) -> String {
        let on_off = |on: bool| if on { "вкл" } else { "выкл" }.to_owned();
        let (label, value) = match item {
            Item::Continue => return "Продолжить".to_owned(),
            Item::Quit => return "Выйти из игры".to_owned(),
            Item::Settings => return "Настройки".to_owned(),
            Item::Back => return "Назад".to_owned(),
            Item::Save => return "Сохранить (F6)".to_owned(),
            Item::Load(slot) => {
                let label = match slot {
                    Slot::Manual => "Загрузить сохранение (F9)",
                    Slot::Auto => "Загрузить автосохранение",
                    Slot::Previous => "Вернуть прежний мир",
                };
                let moment = self.moment(slot);
                let date = moment.map_or_else(|| "нет".to_owned(), moment_text);
                return format!("{label:<LABEL_WIDTH$}{date}");
            }
            Item::Volume => ("Громкость", format!("{}%", settings.volume)),
            Item::Ambience => ("Ветер, море, огонь", format!("{}%", settings.ambience)),
            Item::Vsync => ("Вертикальная синхронизация", on_off(settings.vsync)),
            Item::FpsLimit => (
                "Предел FPS",
                settings
                    .fps_limit
                    .map_or_else(|| "нет".to_owned(), |limit| limit.to_string()),
            ),
            Item::Fullscreen => ("Полный экран", on_off(settings.fullscreen)),
            Item::Grass => {
                let amount = match settings.grass {
                    GrassAmount::None => "нет",
                    GrassAmount::Sparse => "редкая",
                    GrassAmount::Thick => "густая",
                };
                ("Трава", amount.to_owned())
            }
            Item::Sensitivity => (
                "Чувствительность мыши",
                format!("{:.2}", settings.mouse_sensitivity),
            ),
            Item::DebugPanel => ("Отладочная панель (F3)", on_off(settings.debug_panel)),
        };
        format!(
            "{label:<LABEL_WIDTH$}< {value:^width$} >",
            width = VALUE_WIDTH - 4
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{Date, Season};

    /// Меню, где выбран этот пункт, на какой бы странице он ни был.
    fn select(item: Item) -> Menu {
        let mut menu = Menu::default();
        for page in [Page::Main, Page::Settings] {
            if let Some(index) = page.items().iter().position(|&other| other == item) {
                menu.page = page;
                assert!(menu.select_line(index + HEADER));
            }
        }
        assert_eq!(menu.item(), item);
        menu
    }

    #[test]
    fn settings_have_their_own_page() {
        let mut settings = Settings::default();
        let mut menu = Menu::default();
        let has = |menu: &Menu, text: &str| {
            let lines = menu.panel(&Settings::default()).lines;
            lines.iter().any(|line| line.text.contains(text))
        };
        assert!(has(&menu, "Сохранить") && !has(&menu, "Громкость"));
        menu = Menu {
            selected: select(Item::Settings).selected,
            ..menu
        };
        assert_eq!(menu.activate(&mut settings), Outcome::PageTurned);
        assert!(!has(&menu, "Сохранить") && has(&menu, "Громкость"));
        // Esc возвращает на тот же пункт, а второй закрывает меню.
        assert_eq!(menu.back(), Outcome::PageTurned);
        assert_eq!(menu.item(), Item::Settings);
        assert_eq!(menu.back(), Outcome::Close);

        let mut back = select(Item::Back);
        assert_eq!(back.activate(&mut settings), Outcome::PageTurned);
        assert_eq!(back.page, Page::Main);
        assert_eq!(settings, Settings::default());
    }

    #[test]
    fn items_do_what_they_say() {
        let mut settings = Settings::default();
        let mut vsync = select(Item::Vsync);
        assert_eq!(vsync.activate(&mut settings), Outcome::SettingsChanged);
        assert!(!settings.vsync);
        assert_eq!(vsync.change(&mut settings, -1), Outcome::SettingsChanged);
        assert!(settings.vsync);

        assert_eq!(
            select(Item::Continue).activate(&mut settings),
            Outcome::Close
        );
        assert_eq!(select(Item::Quit).activate(&mut settings), Outcome::Quit);
        // Стрелка на «Выйти» не должна закрывать игру.
        let quit = select(Item::Quit);
        assert_eq!(quit.change(&mut settings, 1), Outcome::Nothing);
        assert_eq!(settings, Settings::default());
    }

    #[test]
    fn empty_saves_cannot_be_loaded() {
        let mut settings = Settings::default();
        let mut menu = select(Item::Load(Slot::Auto));
        assert_eq!(menu.activate(&mut settings), Outcome::Nothing);
        menu.saves[Slot::Auto as usize] = Some(Moment {
            date: Date {
                season: Season::Winter,
                day: 2,
            },
            hours: 14.5,
        });
        assert_eq!(menu.activate(&mut settings), Outcome::Load(Slot::Auto));
        let panel = menu.panel(&settings);
        assert!(
            panel
                .lines
                .iter()
                .any(|line| line.text.contains("Зима, день 2, 14:30"))
        );
        assert_eq!(select(Item::Save).activate(&mut settings), Outcome::Save);
    }

    #[test]
    fn clicks_outside_items_do_nothing() {
        let mut menu = Menu::default();
        menu.move_selection(-1);
        assert_eq!(menu.item(), Item::Quit, "по кругу");
        assert!(!menu.select_line(0));
        assert!(!menu.select_line(HEADER + menu.page.items().len()));
        assert_eq!(menu.item(), Item::Quit);
    }

    #[test]
    fn panel_lines_match_items() {
        let menu = select(Item::Vsync);
        let panel = menu.panel(&Settings::default());
        let selected: Vec<_> = panel
            .lines
            .iter()
            .filter(|line| line.tone == Tone::Selected)
            .collect();
        assert_eq!(selected.len(), 1);
        assert!(selected[0].text.starts_with("Вертикальная синхронизация"));
        assert!(selected[0].text.contains("вкл"));
    }
}
