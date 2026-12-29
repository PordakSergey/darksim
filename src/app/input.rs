//! Состояние клавиатуры и мыши.
//!
//! Система присылает события («клавиша нажата», «отпущена»), а игре удобнее
//! спрашивать «зажата ли W прямо сейчас?». Этот модуль превращает одно в другое.

use std::collections::HashSet;

use glam::Vec2;
use winit::keyboard::KeyCode;

#[derive(Default)]
pub struct Input {
    pressed: HashSet<KeyCode>,
    mouse_delta: Vec2,
    scroll: f32,
    /// Положение курсора в пикселях от левого верхнего угла окна.
    /// `None`, пока мышь ни разу не побывала над окном.
    pub cursor: Option<Vec2>,
}

impl Input {
    pub fn set_key(&mut self, key: KeyCode, is_pressed: bool) {
        if is_pressed {
            self.pressed.insert(key);
        } else {
            self.pressed.remove(&key);
        }
    }

    pub fn is_pressed(&self, key: KeyCode) -> bool {
        self.pressed.contains(&key)
    }

    /// Ось из двух клавиш: +1, -1 или 0, если не нажата ни одна (или обе).
    pub fn axis(&self, positive: KeyCode, negative: KeyCode) -> f32 {
        f32::from(self.is_pressed(positive)) - f32::from(self.is_pressed(negative))
    }

    pub fn add_mouse_delta(&mut self, delta: Vec2) {
        self.mouse_delta += delta;
    }

    /// Возвращает накопленное за кадр движение мыши и обнуляет его.
    pub fn take_mouse_delta(&mut self) -> Vec2 {
        std::mem::take(&mut self.mouse_delta)
    }

    pub fn add_scroll(&mut self, steps: f32) {
        self.scroll += steps;
    }

    /// Возвращает накопленное за кадр вращение колеса и обнуляет его.
    pub fn take_scroll(&mut self) -> f32 {
        std::mem::take(&mut self.scroll)
    }

    /// Отпускает все клавиши. Нужно при потере фокуса: событие «клавиша
    /// отпущена» уйдёт другому окну, и клавиша «залипла» бы.
    pub fn release_all(&mut self) {
        self.pressed.clear();
        self.mouse_delta = Vec2::ZERO;
        self.scroll = 0.0;
    }
}
