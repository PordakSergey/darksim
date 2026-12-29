//! Атлас: одна картинка, на которой заранее нарисованы все буквы.
//!
//! Шрифт моноширинный, поэтому атлас это ровная сетка одинаковых ячеек.

use ab_glyph::{Font, FontRef, PxScale, ScaleFont};
use anyhow::Result;

const FONT: &[u8] = include_bytes!("../../../assets/fonts/JetBrainsMono-Regular.ttf");

/// Ячеек в строке атласа.
const COLUMNS: usize = 16;
/// Чем заменить символ, которого нет в атласе.
const UNKNOWN: char = '?';

pub struct Atlas {
    /// Сколько процентов пикселя закрыто буквой: 0..255, строка за строкой.
    pub pixels: Vec<u8>,
    pub width: usize,
    pub height: usize,
    /// Размер одной буквы в пикселях.
    pub cell: (usize, usize),
}

/// Ячейка 0 закрашена целиком (для фона), дальше идут символы.
fn symbols() -> impl Iterator<Item = char> {
    (' '..='~').chain('А'..='я').chain("Ёё×·°²■□«»".chars())
}

impl Atlas {
    /// `size`: высота строки в пикселях.
    pub fn new(size: f32) -> Result<Self> {
        let font = FontRef::try_from_slice(FONT)?;
        let scale = PxScale::from(size);
        let scaled = font.as_scaled(scale);
        let cell = (
            scaled.h_advance(font.glyph_id('0')).ceil() as usize,
            scaled.height().ceil() as usize,
        );
        let rows = (symbols().count() + 1).div_ceil(COLUMNS);
        let (width, height) = (COLUMNS * cell.0, rows * cell.1);
        let mut atlas = Self {
            pixels: vec![0; width * height],
            width,
            height,
            cell,
        };

        for y in 0..cell.1 {
            atlas.pixels[y * width..y * width + cell.0].fill(255);
        }
        for (index, symbol) in (1..).zip(symbols()) {
            let glyph = font
                .glyph_id(symbol)
                .with_scale_and_position(scale, ab_glyph::point(0.0, scaled.ascent()));
            // У пробела контура нет.
            let Some(outline) = font.outline_glyph(glyph) else {
                continue;
            };
            let bounds = outline.px_bounds();
            let (left, top) = atlas.corner(index);
            outline.draw(|x, y, coverage| {
                let x = x as i32 + bounds.min.x as i32;
                let y = y as i32 + bounds.min.y as i32;
                // Хвостик, вылезший из ячейки, испортил бы соседнюю букву.
                if (0..cell.0 as i32).contains(&x) && (0..cell.1 as i32).contains(&y) {
                    let pixel = (top + y as usize) * width + left + x as usize;
                    atlas.pixels[pixel] = (coverage * 255.0).round() as u8;
                }
            });
        }
        Ok(atlas)
    }

    /// Левый верхний угол ячейки в пикселях.
    fn corner(&self, index: usize) -> (usize, usize) {
        (index % COLUMNS * self.cell.0, index / COLUMNS * self.cell.1)
    }

    /// Место символа в атласе: угол и размер в долях картинки.
    pub fn uv(&self, symbol: char) -> [f32; 4] {
        let find = |wanted| symbols().position(|symbol| symbol == wanted);
        let index = find(symbol).or_else(|| find(UNKNOWN)).unwrap_or(0) + 1;
        let (x, y) = self.corner(index);
        [
            x as f32 / self.width as f32,
            y as f32 / self.height as f32,
            self.cell.0 as f32 / self.width as f32,
            self.cell.1 as f32 / self.height as f32,
        ]
    }

    /// Точка внутри закрашенной ячейки.
    pub fn solid_uv(&self) -> [f32; 4] {
        [
            self.cell.0 as f32 / 2.0 / self.width as f32,
            self.cell.1 as f32 / 2.0 / self.height as f32,
            0.0,
            0.0,
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_are_drawn_in_their_cells() {
        let atlas = Atlas::new(20.0).unwrap();
        let ink = |symbol| {
            let [u, v, ..] = atlas.uv(symbol);
            let left = (u * atlas.width as f32).round() as usize;
            let top = (v * atlas.height as f32).round() as usize;
            (0..atlas.cell.1)
                .flat_map(|y| (0..atlas.cell.0).map(move |x| (x, y)))
                .map(|(x, y)| u32::from(atlas.pixels[(top + y) * atlas.width + left + x]))
                .sum::<u32>()
        };
        assert_eq!(ink(' '), 0);
        for symbol in symbols().filter(|&symbol| symbol != ' ') {
            assert!(ink(symbol) > 0, "{symbol}");
        }
        assert!(ink('Ж') > ink('.'));
        assert_eq!(atlas.uv('☃'), atlas.uv('?'));
    }
}
