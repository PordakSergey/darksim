//! Скорость игры: пауза, обычная и ускоренная. Кнопки в правом нижнем углу.

use glam::Vec2;
use winit::keyboard::KeyCode;

use crate::ui::{Look, Rect, Widget};

/// Во сколько раз быстрее идёт время, по порядку кнопок. Ноль это пауза.
const SPEEDS: [u8; 5] = [0, 1, 2, 3, 4];
/// Короткая, чтобы не закрывать кнопки строительства.
const HINT: &str = "Пробел: пауза, - и +";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Speed {
    current: u8,
    /// К какой скорости вернуться после паузы.
    resumed: u8,
}

impl Default for Speed {
    fn default() -> Self {
        Self {
            current: 1,
            resumed: 1,
        }
    }
}

impl Speed {
    pub fn is_paused(self) -> bool {
        self.current == 0
    }

    /// На сколько умножать прошедшее время.
    pub fn factor(self) -> f32 {
        f32::from(self.current)
    }

    pub fn set(&mut self, speed: u8) {
        self.current = speed;
        if speed > 0 {
            self.resumed = speed;
        }
    }

    /// Ставит на паузу или возвращает прежнюю скорость.
    pub fn toggle_pause(&mut self) {
        self.set(if self.is_paused() { self.resumed } else { 0 });
    }

    /// Возвращает `false`, если клавиша не про скорость.
    pub fn press_key(&mut self, key: KeyCode) -> bool {
        let fastest = SPEEDS[SPEEDS.len() - 1];
        match key {
            KeyCode::Space => self.toggle_pause(),
            KeyCode::Equal | KeyCode::NumpadAdd => self.set((self.current + 1).min(fastest)),
            KeyCode::Minus | KeyCode::NumpadSubtract => self.set(self.current.saturating_sub(1)),
            _ => return false,
        }
        true
    }
}

/// Где стоят кнопки. `toolbar_right` и `toolbar_top`: правый край нижнего
/// ряда и верх панели посередине, на неё нельзя наезжать.
#[derive(Clone, Copy)]
pub struct Layout {
    pub cell: Vec2,
    pub screen: Vec2,
    pub toolbar_right: f32,
    pub toolbar_top: f32,
}

impl Layout {
    fn gap(self) -> f32 {
        (self.cell.y * 0.35).round()
    }

    fn height(self) -> f32 {
        (self.cell.y * 1.8).round()
    }

    fn places(self) -> [(u8, Rect); SPEEDS.len()] {
        let gap = self.gap();
        let widths = SPEEDS.map(|speed| {
            let letters = caption(speed).chars().count() + 2;
            (letters as f32 * self.cell.x).round()
        });
        let whole = widths.iter().sum::<f32>() + gap * (SPEEDS.len() - 1) as f32;
        let mut left = (self.screen.x - gap - whole).max(0.0);
        let mut bottom = self.screen.y - gap;
        if left < self.toolbar_right + gap {
            // В узком окне рядом места нет: встаём над панелью и её подсказкой.
            bottom = self.toolbar_top - 2.0 * gap - (self.cell.y * 1.4).round();
        }
        let top = (bottom - self.height()).max(0.0);
        let mut index = 0;
        SPEEDS.map(|speed| {
            let rect = Rect {
                min: Vec2::new(left, top).round(),
                size: Vec2::new(widths[index], self.height()),
            };
            left += widths[index] + gap;
            index += 1;
            (speed, rect)
        })
    }

    pub fn press_at(self, point: Vec2) -> Option<u8> {
        let mut places = self.places().into_iter();
        places
            .find(|(_, rect)| rect.contains(point))
            .map(|(speed, _)| speed)
    }

    /// Закрывает ли панель эту точку, считая щели между кнопками.
    pub fn covers(self, point: Vec2) -> bool {
        let gap = self.gap();
        self.places().iter().any(|(_, rect)| {
            Rect {
                min: rect.min - gap,
                size: rect.size + 2.0 * gap,
            }
            .contains(point)
        })
    }

    pub fn widgets(self, speed: Speed, cursor: Option<Vec2>) -> Vec<Widget> {
        let hovered = cursor.and_then(|cursor| self.press_at(cursor));
        let places = self.places();
        let button = |&(value, rect): &(u8, Rect)| Widget {
            rect,
            hotkey: String::new(),
            text: caption(value),
            look: if value == speed.current {
                Look::Active
            } else if hovered == Some(value) {
                Look::Hovered
            } else {
                Look::Button
            },
        };
        let mut widgets: Vec<Widget> = places.iter().map(button).collect();
        if hovered.is_some() {
            let size = Vec2::new((HINT.chars().count() + 2) as f32, 1.4) * self.cell;
            let size = size.round();
            let left = (self.screen.x - self.gap() - size.x).max(0.0);
            let top = (places[0].1.min.y - self.gap() - size.y).max(0.0);
            widgets.push(Widget {
                rect: Rect {
                    min: Vec2::new(left, top).round(),
                    size,
                },
                hotkey: String::new(),
                text: HINT.to_owned(),
                look: Look::Label,
            });
        }
        widgets
    }
}

fn caption(speed: u8) -> String {
    match speed {
        0 => "Пауза".to_owned(),
        _ => format!("×{speed}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout(width: f32, toolbar_right: f32) -> Layout {
        Layout {
            cell: Vec2::new(9.0, 18.0),
            screen: Vec2::new(width, 720.0),
            toolbar_right,
            toolbar_top: 680.0,
        }
    }

    #[test]
    fn pause_remembers_the_speed() {
        let mut speed = Speed::default();
        assert_eq!(speed.factor(), 1.0);
        speed.set(3);
        assert!(speed.press_key(KeyCode::Space));
        assert!(speed.is_paused() && speed.factor() == 0.0);
        speed.press_key(KeyCode::Space);
        assert_eq!(speed.factor(), 3.0);
        for _ in 0..3 {
            speed.press_key(KeyCode::Equal);
        }
        assert_eq!(speed.factor(), 4.0, "быстрее некуда");
        for _ in 0..6 {
            speed.press_key(KeyCode::Minus);
        }
        assert!(speed.is_paused());
        assert!(!speed.press_key(KeyCode::KeyB));
    }

    #[test]
    fn buttons_stand_in_the_corner_and_can_be_pressed() {
        for (layout, is_beside) in [(layout(1280.0, 880.0), true), (layout(600.0, 540.0), false)] {
            for (speed, rect) in layout.places() {
                let center = rect.min + rect.size / 2.0;
                assert_eq!(layout.press_at(center), Some(speed));
                assert!(layout.covers(center));
                assert!((rect.min + rect.size).cmplt(layout.screen).all());
                if is_beside {
                    assert!(rect.min.x > layout.toolbar_right);
                } else {
                    assert!(rect.min.y + rect.size.y < layout.toolbar_top);
                }
            }
            assert!(!layout.covers(layout.screen / 2.0));
        }
    }

    #[test]
    fn current_speed_is_highlighted() {
        let mut speed = Speed::default();
        speed.set(2);
        let widgets = layout(1280.0, 880.0).widgets(speed, None);
        let active = widgets.iter().filter(|w| w.look == Look::Active);
        let active: Vec<&str> = active.map(|w| w.text.as_str()).collect();
        assert_eq!(active, ["×2"]);
        assert_eq!(widgets.len(), SPEEDS.len(), "без курсора подсказки нет");
    }
}
