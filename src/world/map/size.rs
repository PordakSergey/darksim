//! Размер карты: его выбирают, начиная новую игру.

/// Меньше и больше карт не бывает: такая может прийти только из чужого файла.
pub const SIDES: std::ops::RangeInclusive<usize> = 16..=512;

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum MapSize {
    Small,
    #[default]
    Medium,
    Large,
}

impl MapSize {
    pub const ALL: [Self; 3] = [Self::Small, Self::Medium, Self::Large];

    /// Сколько клеток вдоль стороны карты.
    pub fn side(self) -> usize {
        match self {
            Self::Small => 128,
            Self::Medium => 192,
            Self::Large => 288,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Small => "Маленькая",
            Self::Medium => "Средняя",
            Self::Large => "Большая",
        }
    }

    /// Размер карты с такой стороной.
    pub fn of(side: usize) -> Self {
        let known = Self::ALL.into_iter().find(|size| size.side() == side);
        known.unwrap_or_default()
    }
}
