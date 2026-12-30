//! Что лежит за кнопками «Строительство» и «Приказы»: инструменты и разделы.

use winit::keyboard::KeyCode;

use super::build_tool::Tool;
use crate::world::Structure;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Category {
    Build,
    Orders,
}

/// Раздел в окне строительства.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Group {
    #[default]
    Walls,
    Surfaces,
    Furniture,
    Lighting,
    Heating,
}

impl Category {
    pub const ALL: [Self; 2] = [Self::Build, Self::Orders];

    pub fn from_key(key: KeyCode) -> Option<Self> {
        let mut all = Self::ALL.into_iter();
        all.find(|category| category.hotkey().0 == key)
    }

    /// Клавиша и как она подписана на кнопке.
    pub fn hotkey(self) -> (KeyCode, &'static str) {
        match self {
            Self::Build => (KeyCode::KeyB, "B"),
            Self::Orders => (KeyCode::KeyZ, "Z"),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Build => "Строительство",
            Self::Orders => "Приказы",
        }
    }

    /// Все инструменты по порядку: первый на клавише 1, второй на 2 и так
    /// далее. У построек номера сквозные, от раздела они не зависят.
    pub fn tools(self) -> Vec<Tool> {
        match self {
            Self::Build => {
                let groups = Group::ALL.into_iter();
                groups.flat_map(|group| group.tools()).copied().collect()
            }
            Self::Orders => vec![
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

    pub fn hint(self) -> &'static str {
        match self {
            Self::Build => "Выберите раздел и постройку",
            Self::Orders => "Приказ для целой области: выберите и протяните",
        }
    }
}

impl Group {
    pub const ALL: [Self; 5] = [
        Self::Walls,
        Self::Surfaces,
        Self::Furniture,
        Self::Lighting,
        Self::Heating,
    ];

    /// Раздел, где лежит инструмент.
    pub fn of(tool: Tool) -> Option<Self> {
        let mut all = Self::ALL.into_iter();
        all.find(|group| group.tools().contains(&tool))
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Walls => "Стены",
            Self::Surfaces => "Пол и крыша",
            Self::Furniture => "Мебель",
            Self::Lighting => "Освещение",
            Self::Heating => "Отопление",
        }
    }

    pub fn tools(self) -> &'static [Tool] {
        match self {
            Self::Walls => &[
                Tool::Build(Structure::Wall),
                Tool::Build(Structure::Door),
                Tool::Build(Structure::Window),
            ],
            Self::Surfaces => &[
                Tool::Build(Structure::Floor),
                Tool::Build(Structure::Roof),
                Tool::Build(Structure::Bridge),
            ],
            Self::Furniture => &[Tool::Build(Structure::Bed)],
            Self::Lighting => &[
                Tool::Build(Structure::Torch),
                Tool::Build(Structure::WallTorch),
            ],
            Self::Heating => &[Tool::Build(Structure::Hearth)],
        }
    }
}
