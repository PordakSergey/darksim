//! Настройки графики: общее качество и каждая возможность отдельно.

use serde::{Deserialize, Serialize};

use crate::render::Quality;

/// Чем меньше, тем быстрее на слабых видеокартах.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Graphics {
    pub shadows: Shadows,
    pub foliage: Foliage,
    pub grass: GrassAmount,
    pub reflections: bool,
    /// Дешёвое, поэтому включено в каждом наборе.
    pub smoothing: bool,
    /// Туман у земли.
    pub mist: bool,
    pub sharpness: Sharpness,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Shadows {
    None,
    Low,
    Medium,
    High,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Foliage {
    Sparse,
    Thick,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum GrassAmount {
    None,
    Sparse,
    Thick,
}

/// Во сколько раз картинка мира меньше окна.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Sharpness {
    Half,
    ThreeQuarters,
    Full,
}

/// Готовый набор: меняет все настройки графики сразу.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Preset {
    Low,
    Medium,
    High,
}

/// Следующий вариант (`step` = 1) или предыдущий (-1), по кругу.
fn next<T: Copy + PartialEq>(all: &[T], current: T, step: i32) -> T {
    let place = all.iter().position(|&value| value == current);
    let place = place.unwrap_or(0) as i32 + step;
    all[place.rem_euclid(all.len() as i32) as usize]
}

impl Shadows {
    const ALL: [Self; 4] = [Self::None, Self::Low, Self::Medium, Self::High];

    pub fn name(self) -> &'static str {
        match self {
            Self::None => "нет",
            Self::Low => "низкие",
            Self::Medium => "средние",
            Self::High => "высокие",
        }
    }
}

impl Foliage {
    const ALL: [Self; 2] = [Self::Sparse, Self::Thick];

    pub fn name(self) -> &'static str {
        match self {
            Self::Sparse => "редкая",
            Self::Thick => "густая",
        }
    }
}

impl GrassAmount {
    const ALL: [Self; 3] = [Self::None, Self::Sparse, Self::Thick];

    pub fn name(self) -> &'static str {
        match self {
            Self::None => "нет",
            Self::Sparse => "редкая",
            Self::Thick => "густая",
        }
    }
}

impl Sharpness {
    const ALL: [Self; 3] = [Self::Half, Self::ThreeQuarters, Self::Full];

    pub fn name(self) -> &'static str {
        match self {
            Self::Half => "50%",
            Self::ThreeQuarters => "75%",
            Self::Full => "100%",
        }
    }
}

impl Preset {
    const ALL: [Self; 3] = [Self::Low, Self::Medium, Self::High];

    pub fn name(self) -> &'static str {
        match self {
            Self::Low => "низкое",
            Self::Medium => "среднее",
            Self::High => "высокое",
        }
    }

    fn graphics(self) -> Graphics {
        match self {
            Self::Low => Graphics {
                shadows: Shadows::Low,
                foliage: Foliage::Sparse,
                grass: GrassAmount::Sparse,
                reflections: false,
                smoothing: true,
                mist: false,
                sharpness: Sharpness::ThreeQuarters,
            },
            Self::Medium => Graphics {
                shadows: Shadows::Medium,
                foliage: Foliage::Thick,
                grass: GrassAmount::Sparse,
                reflections: true,
                smoothing: true,
                mist: true,
                sharpness: Sharpness::Full,
            },
            Self::High => Graphics {
                shadows: Shadows::High,
                foliage: Foliage::Thick,
                grass: GrassAmount::Thick,
                reflections: true,
                smoothing: true,
                mist: true,
                sharpness: Sharpness::Full,
            },
        }
    }
}

impl Default for Graphics {
    fn default() -> Self {
        Preset::High.graphics()
    }
}

impl Graphics {
    /// Какой это набор. `None`, если игрок настроил по-своему.
    pub fn preset(&self) -> Option<Preset> {
        let mut presets = Preset::ALL.into_iter();
        presets.find(|preset| preset.graphics() == *self)
    }

    /// Соседний набор. От своих настроек вправо идёт низкое, влево высокое.
    pub fn change_preset(&mut self, step: i32) {
        let preset = match self.preset() {
            Some(preset) => next(&Preset::ALL, preset, step),
            None if step > 0 => Preset::Low,
            None => Preset::High,
        };
        *self = preset.graphics();
    }

    pub fn change_shadows(&mut self, step: i32) {
        self.shadows = next(&Shadows::ALL, self.shadows, step);
    }

    pub fn change_foliage(&mut self, step: i32) {
        self.foliage = next(&Foliage::ALL, self.foliage, step);
    }

    pub fn change_grass(&mut self, step: i32) {
        self.grass = next(&GrassAmount::ALL, self.grass, step);
    }

    pub fn change_sharpness(&mut self, step: i32) {
        self.sharpness = next(&Sharpness::ALL, self.sharpness, step);
    }

    /// То же самое числами для рендера.
    pub fn quality(&self) -> Quality {
        Quality {
            shadow_size: match self.shadows {
                Shadows::None => None,
                Shadows::Low => Some(1024),
                Shadows::Medium => Some(2048),
                Shadows::High => Some(4096),
            },
            sparse_foliage: self.foliage == Foliage::Sparse,
            grass: match self.grass {
                GrassAmount::None => 0.0,
                GrassAmount::Sparse => 0.4,
                GrassAmount::Thick => 1.0,
            },
            reflections: self.reflections,
            smoothing: self.smoothing,
            mist: self.mist,
            scale: match self.sharpness {
                Sharpness::Half => 0.5,
                Sharpness::ThreeQuarters => 0.75,
                Sharpness::Full => 1.0,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_go_in_a_circle_and_notice_changes() {
        let mut graphics = Graphics::default();
        assert_eq!(graphics.quality(), Quality::BEST);
        let mut seen = Vec::new();
        for _ in 0..3 {
            seen.push(graphics.preset());
            graphics.change_preset(1);
        }
        let expected = [Preset::High, Preset::Low, Preset::Medium].map(Some);
        assert_eq!(seen, expected);
        assert_eq!(graphics, Graphics::default());

        graphics.change_shadows(1);
        assert_eq!((graphics.shadows, graphics.preset()), (Shadows::None, None));
        assert_eq!(graphics.quality().shadow_size, None);
        graphics.change_preset(-1);
        assert_eq!(graphics.preset(), Some(Preset::High));
    }
}
