//! Меню: главное при запуске и меню паузы (Esc). Настройки и список сохранений
//! на отдельных страницах. Пока меню открыто, игра на паузе.

use super::{graphics::Preset, settings::Settings, thing_info::moment_text};
use crate::{
    save::{Moment, Saves, Slot},
    ui::{Anchor, Line, Panel, Tone},
    world::MapSize,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Item {
    /// Открыть страницу с размерами карты.
    NewGame,
    /// Начать игру на карте такого размера.
    Start(MapSize),
    /// Открыть страницу с сохранениями.
    Saves,
    Continue,
    Save,
    Load(Slot),
    /// Открыть страницу настроек.
    Settings,
    /// Открыть страницу графики или экрана.
    Graphics,
    Screen,
    Volume,
    Ambience,
    Vsync,
    FpsLimit,
    Fullscreen,
    /// Общее качество: меняет все пункты графики под ним.
    Quality,
    Shadows,
    Foliage,
    Grass,
    Reflections,
    Smoothing,
    Mist,
    Sharpness,
    Sensitivity,
    DebugPanel,
    /// Вернуться на страницу назад.
    Back,
    /// Из игры в главное меню.
    Leave,
    Quit,
}

/// Страница меню.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
enum Page {
    /// Главное меню.
    Title,
    /// Какого размера карта в новой игре.
    NewGame,
    #[default]
    Pause,
    Saves,
    Settings,
    /// Страницы внутри настроек.
    Graphics,
    Screen,
}

impl Page {
    fn title(self) -> &'static str {
        match self {
            Self::Title => "simrust",
            Self::NewGame => "Размер карты",
            Self::Pause => "Пауза",
            Self::Saves => "Загрузить",
            Self::Settings => "Настройки",
            Self::Graphics => "Графика",
            Self::Screen => "Экран",
        }
    }

    fn items(self) -> &'static [Item] {
        match self {
            Self::Title => &[Item::NewGame, Item::Saves, Item::Settings, Item::Quit],
            Self::NewGame => &[
                Item::Start(MapSize::Small),
                Item::Start(MapSize::Medium),
                Item::Start(MapSize::Large),
                Item::Back,
            ],
            Self::Saves => &[
                Item::Load(Slot::Auto),
                Item::Load(Slot::Manual),
                Item::Load(Slot::Previous),
                Item::Back,
            ],
            Self::Pause => &[
                Item::Continue,
                Item::Save,
                Item::Load(Slot::Manual),
                Item::Load(Slot::Auto),
                Item::Load(Slot::Previous),
                Item::Settings,
                Item::Leave,
                Item::Quit,
            ],
            Self::Settings => &[
                Item::Graphics,
                Item::Screen,
                Item::Volume,
                Item::Ambience,
                Item::Sensitivity,
                Item::DebugPanel,
                Item::Back,
            ],
            Self::Graphics => &[
                Item::Quality,
                Item::Shadows,
                Item::Foliage,
                Item::Grass,
                Item::Reflections,
                Item::Smoothing,
                Item::Mist,
                Item::Sharpness,
                Item::Back,
            ],
            Self::Screen => &[Item::Fullscreen, Item::Vsync, Item::FpsLimit, Item::Back],
        }
    }

    fn hints(self) -> &'static [&'static str] {
        match self {
            // Здесь и так всё ясно.
            Self::Title | Self::NewGame => &[],
            Self::Pause => &["Мышь или стрелки: выбрать", "Esc: вернуться в игру"],
            Self::Saves => &["Мышь или стрелки: выбрать", "Esc: назад"],
            Self::Settings | Self::Screen => {
                &["Мышь или стрелки: выбрать и изменить", "Esc: назад"]
            }
            Self::Graphics => &[
                "Чем ниже качество, тем выше FPS",
                "Мышь или стрелки: выбрать и изменить",
                "Esc: назад",
            ],
        }
    }
}

/// Строк над первым пунктом: заголовок и пустая.
const HEADER: usize = 2;
/// Ширина столбца с названиями, в буквах.
const LABEL_WIDTH: usize = 30;
const VALUE_WIDTH: usize = 12;
/// Ширина главного меню: пункты в нём стоят посередине.
const TITLE_WIDTH: usize = 26;

/// Что должно сделать приложение после действия в меню.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Outcome {
    Nothing,
    SettingsChanged,
    /// Открылась другая страница меню. Приложению делать нечего.
    PageTurned,
    Save,
    Load(Slot),
    NewGame(MapSize),
    /// Выйти в главное меню.
    Leave,
    Close,
    Quit,
}

#[derive(Default)]
pub struct Menu {
    /// Первая страница, на неё возвращаются остальные.
    root: Page,
    page: Page,
    /// Номер выбранного пункта на странице.
    selected: usize,
    /// Когда сделано каждое сохранение, в порядке `Slot::ALL`.
    saves: [Option<Moment>; Slot::ALL.len()],
}

impl Menu {
    /// Меню паузы.
    pub fn pause(saves: &Saves) -> Self {
        Self::new(Page::Pause, saves)
    }

    /// Главное меню.
    pub fn title(saves: &Saves) -> Self {
        Self::new(Page::Title, saves)
    }

    fn new(root: Page, saves: &Saves) -> Self {
        Self {
            root,
            page: root,
            selected: 0,
            saves: Slot::ALL.map(|slot| saves.moment(slot)),
        }
    }

    fn item(&self) -> Item {
        self.page.items()[self.selected]
    }

    fn open(&mut self, page: Page) -> Outcome {
        self.page = page;
        self.selected = 0;
        Outcome::PageTurned
    }

    /// Выбирает пункт на открытой странице.
    fn select(&mut self, item: Item) {
        let place = self.page.items().iter().position(|&other| other == item);
        self.selected = place.unwrap_or(0);
    }

    /// Esc: на страницу назад, а с первой в игру. Из главного меню идти некуда.
    pub fn back(&mut self) -> Outcome {
        match self.page {
            Page::Title => Outcome::Nothing,
            Page::Pause => Outcome::Close,
            Page::NewGame | Page::Saves | Page::Settings | Page::Graphics | Page::Screen => {
                // Стоим на том же пункте, с которого ушли.
                let (page, entrance) = match self.page {
                    Page::NewGame => (self.root, Item::NewGame),
                    Page::Saves => (self.root, Item::Saves),
                    Page::Graphics => (Page::Settings, Item::Graphics),
                    Page::Screen => (Page::Settings, Item::Screen),
                    _ => (self.root, Item::Settings),
                };
                self.page = page;
                self.select(entrance);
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
            Item::Settings => self.open(Page::Settings),
            Item::Graphics => self.open(Page::Graphics),
            Item::Screen => self.open(Page::Screen),
            Item::Saves => self.open(Page::Saves),
            Item::NewGame => {
                self.open(Page::NewGame);
                self.select(Item::Start(MapSize::default()));
                Outcome::PageTurned
            }
            Item::Start(size) => Outcome::NewGame(size),
            Item::Leave => Outcome::Leave,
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
            Item::NewGame
            | Item::Start(_)
            | Item::Saves
            | Item::Leave
            | Item::Continue
            | Item::Save
            | Item::Load(_)
            | Item::Settings
            | Item::Graphics
            | Item::Screen
            | Item::Back
            | Item::Quit => {}
            Item::Volume => settings.volume = Settings::changed_volume(settings.volume, step),
            Item::Ambience => {
                settings.ambience = Settings::changed_volume(settings.ambience, step);
            }
            Item::Vsync => settings.vsync = !settings.vsync,
            Item::FpsLimit => settings.change_fps_limit(step),
            Item::Fullscreen => settings.fullscreen = !settings.fullscreen,
            Item::Quality => settings.graphics.change_preset(step),
            Item::Shadows => settings.graphics.change_shadows(step),
            Item::Foliage => settings.graphics.change_foliage(step),
            Item::Grass => settings.graphics.change_grass(step),
            Item::Reflections => settings.graphics.reflections = !settings.graphics.reflections,
            Item::Smoothing => settings.graphics.smoothing = !settings.graphics.smoothing,
            Item::Mist => settings.graphics.mist = !settings.graphics.mist,
            Item::Sharpness => settings.graphics.change_sharpness(step),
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
        let is_centered = matches!(self.page, Page::Title | Page::NewGame);
        let line = |text: String, tone| Line {
            text: if is_centered {
                format!("{text:^TITLE_WIDTH$}")
            } else {
                text
            },
            tone,
        };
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
        if !self.page.hints().is_empty() {
            lines.push(line(String::new(), Tone::Normal));
        }
        for &hint in self.page.hints() {
            lines.push(line(hint.to_owned(), Tone::Hint));
        }
        Panel {
            anchor: Anchor::Center,
            lines,
            // За главным меню виден остров, затемнять его жалко.
            dims_screen: self.root != Page::Title,
        }
    }
}

impl Menu {
    fn item_text(&self, item: Item, settings: &Settings) -> String {
        let on_off = |on: bool| if on { "вкл" } else { "выкл" }.to_owned();
        let (label, value) = match item {
            Item::Continue => return "Продолжить".to_owned(),
            Item::NewGame => return "Новая игра".to_owned(),
            Item::Start(size) => {
                return format!("{} ({side}×{side})", size.name(), side = size.side());
            }
            Item::Saves => return "Загрузить".to_owned(),
            Item::Leave => return "Выйти в главное меню".to_owned(),
            Item::Quit if self.root == Page::Title => return "Выход".to_owned(),
            Item::Quit => return "Выйти из игры".to_owned(),
            Item::Settings => return "Настройки".to_owned(),
            Item::Graphics => return "Графика".to_owned(),
            Item::Screen => return "Экран".to_owned(),
            Item::Back => return "Назад".to_owned(),
            Item::Save => return "Сохранить (F6)".to_owned(),
            Item::Load(slot) => {
                let label = match slot {
                    Slot::Manual if self.page == Page::Saves => "Сохранение",
                    Slot::Auto if self.page == Page::Saves => "Автосохранение",
                    Slot::Previous if self.page == Page::Saves => "Прежний мир",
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
            Item::Quality => {
                let preset = settings.graphics.preset();
                ("Качество", preset.map_or("своё", Preset::name).to_owned())
            }
            Item::Shadows => ("Тени", settings.graphics.shadows.name().to_owned()),
            Item::Foliage => ("Листва", settings.graphics.foliage.name().to_owned()),
            Item::Grass => ("Трава", settings.graphics.grass.name().to_owned()),
            Item::Reflections => ("Отражения в воде", on_off(settings.graphics.reflections)),
            Item::Smoothing => ("Сглаживание", on_off(settings.graphics.smoothing)),
            Item::Mist => ("Туман у земли", on_off(settings.graphics.mist)),
            Item::Sharpness => (
                "Чёткость картинки",
                settings.graphics.sharpness.name().to_owned(),
            ),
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
        for page in [Page::Pause, Page::Settings, Page::Graphics, Page::Screen] {
            if item == Item::Back && page != Page::Settings {
                continue;
            }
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
        assert_eq!(back.page, Page::Pause);
        assert_eq!(settings, Settings::default());
    }

    #[test]
    fn graphics_and_screen_are_pages_inside_settings() {
        let mut settings = Settings::default();
        for (entrance, inside) in [
            (Item::Graphics, "Тени"),
            (Item::Screen, "Вертикальная синхронизация"),
        ] {
            let mut menu = select(entrance);
            assert_eq!(menu.activate(&mut settings), Outcome::PageTurned);
            let lines = menu.panel(&settings).lines;
            assert!(lines.iter().any(|line| line.text.starts_with(inside)));
            assert_eq!(menu.back(), Outcome::PageTurned);
            assert_eq!((menu.page, menu.item()), (Page::Settings, entrance));
            assert_eq!(menu.back(), Outcome::PageTurned);
            assert_eq!(menu.page, Page::Pause);
        }
        // Общее качество меняет остальные пункты, а они его.
        let mut quality = select(Item::Quality);
        let text = |settings: &Settings| select(Item::Quality).item_text(Item::Quality, settings);
        assert!(text(&settings).contains("высокое"));
        assert_eq!(quality.activate(&mut settings), Outcome::SettingsChanged);
        assert!(text(&settings).contains("низкое") && !settings.graphics.reflections);
        select(Item::Reflections).activate(&mut settings);
        assert!(text(&settings).contains("своё"));
    }

    #[test]
    fn title_menu_has_four_items_and_nowhere_to_escape() {
        let mut settings = Settings::default();
        let mut menu = Menu {
            root: Page::Title,
            page: Page::Title,
            ..Menu::default()
        };
        let items = |menu: &Menu| {
            let lines = menu.panel(&Settings::default()).lines;
            let lines = lines.iter().map(|line| line.text.trim().to_owned());
            lines.filter(|line| !line.is_empty()).collect::<Vec<_>>()
        };
        let expected = ["simrust", "Новая игра", "Загрузить", "Настройки", "Выход"];
        assert_eq!(items(&menu), expected);
        assert_eq!(menu.back(), Outcome::Nothing);
        // Каждая страница возвращает в главное меню, а не в меню паузы.
        for item in [Item::NewGame, Item::Saves, Item::Settings] {
            let index = Page::Title.items().iter().position(|&i| i == item);
            assert!(menu.select_line(index.unwrap() + HEADER));
            assert_eq!(menu.activate(&mut settings), Outcome::PageTurned);
            assert_ne!(items(&menu), expected);
            assert_eq!(menu.back(), Outcome::PageTurned);
            assert_eq!(items(&menu), expected);
            assert_eq!(menu.item(), item);
        }
    }

    #[test]
    fn new_game_asks_for_the_map_size() {
        let mut settings = Settings::default();
        let mut menu = Menu {
            root: Page::Title,
            page: Page::Title,
            ..Menu::default()
        };
        assert_eq!(menu.activate(&mut settings), Outcome::PageTurned);
        // Дважды нажать Enter: обычная карта.
        let medium = Outcome::NewGame(MapSize::Medium);
        assert_eq!(menu.activate(&mut settings), medium);
        for (index, size) in MapSize::ALL.into_iter().enumerate() {
            assert!(menu.select_line(index + HEADER));
            assert_eq!(menu.activate(&mut settings), Outcome::NewGame(size));
            let text = &menu.panel(&settings).lines[index + HEADER].text;
            assert!(text.contains(&size.side().to_string()), "{text}");
        }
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
        assert_eq!(select(Item::Leave).activate(&mut settings), Outcome::Leave);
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
