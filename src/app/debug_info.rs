//! Отладочная панель: скорость игры и что под курсором.

use std::{fmt::Write, time::Duration};

use super::{
    activity_name,
    thing_info::{item_name, material_name, structure_name},
};
use crate::{
    render::{MAX_LIGHTS, PASSES, RenderStats},
    world::{Camera, Scene, TilePos, map::TileKind},
};

/// Как часто обновлять частоту кадров. Чаще прочитать не успеть.
const REFRESH: Duration = Duration::from_millis(500);

/// Собирает длительности кадров и раз в `REFRESH` подводит итог.
#[derive(Default)]
pub struct FrameTimes {
    count: u32,
    total: Duration,
    worst: Duration,
    busy: Duration,
    shown: Summary,
}

#[derive(Clone, Copy, Default)]
struct Summary {
    average: Duration,
    /// Самый долгий кадр: рывки видны по нему, а не по среднему.
    worst: Duration,
    /// Сколько процессор работал, а не ждал.
    busy: Duration,
}

impl FrameTimes {
    /// `frame`: сколько прошло с прошлого кадра.
    pub fn add_frame(&mut self, frame: Duration) {
        self.count += 1;
        self.total += frame;
        self.worst = self.worst.max(frame);
        if self.total >= REFRESH {
            self.shown = Summary {
                average: self.total / self.count,
                worst: self.worst,
                busy: self.busy / self.count,
            };
            *self = Self {
                shown: self.shown,
                ..Self::default()
            };
        }
    }

    /// `busy`: сколько в этом кадре работал процессор.
    pub fn add_busy(&mut self, busy: Duration) {
        self.busy += busy;
    }
}

/// Всё, о чём рассказывает панель.
pub struct DebugInfo<'a> {
    pub times: &'a FrameTimes,
    pub stats: RenderStats<'a>,
    pub scene: &'a Scene,
    pub camera: &'a Camera,
    pub seed: i32,
    /// Клетка под курсором.
    pub tile: Option<TilePos>,
}

impl DebugInfo<'_> {
    pub fn text(&self) -> String {
        let mut text = String::new();
        // Запись в строку не может завершиться ошибкой.
        let _ = self.write(&mut text);
        text
    }

    fn write(&self, out: &mut String) -> std::fmt::Result {
        let Summary {
            average,
            worst,
            busy,
        } = self.times.shown;
        let fps = if average.is_zero() {
            0.0
        } else {
            1.0 / average.as_secs_f32()
        };
        writeln!(
            out,
            "{fps:.0} FPS   кадр {:.1} мс, худший {:.1} мс",
            ms(average),
            ms(worst)
        )?;
        writeln!(out, "Процессор  {:.2} мс", ms(busy))?;
        match self.stats.gpu_times {
            Some(times) => {
                write!(out, "Видеокарта {:.2} мс:", times.iter().sum::<f32>())?;
                for (name, time) in PASSES.iter().zip(times) {
                    write!(out, " {name} {time:.2}")?;
                }
                writeln!(out)?;
            }
            None => writeln!(out, "Видеокарта: время неизвестно")?,
        }

        let counts = self.stats.counts;
        let (width, height) = self.stats.size;
        writeln!(out, "{}, {width}×{height}", self.stats.gpu_name)?;
        writeln!(
            out,
            "Память {:.0} МБ, выделено {:.0} МБ",
            megabytes(self.stats.memory_used),
            megabytes(self.stats.memory_reserved)
        )?;
        writeln!(
            out,
            "Объектов {}, треугольников {} тыс., вызовов {}",
            counts.instances,
            counts.triangles / 1000,
            counts.draw_calls
        )?;
        writeln!(out, "Огней {} из {MAX_LIGHTS}", counts.lights)?;
        writeln!(out)?;

        let minutes = (self.scene.time.hours() * 60.0) as u32;
        writeln!(
            out,
            "Время {:02}:{:02}, карта {}",
            minutes / 60,
            minutes % 60,
            self.seed
        )?;
        writeln!(out, "Ветер {:.0}%", self.scene.wind.strength() * 100.0)?;
        let target = self.camera.target();
        writeln!(
            out,
            "Камера {:.1}, {:.1}, расстояние {:.0} м",
            target.x,
            target.z,
            self.camera.distance()
        )?;
        for settler in &self.scene.settlers {
            let (x, z) = settler.tile();
            let (state, left) = (activity_name(settler.activity()), settler.path().count());
            writeln!(
                out,
                "{}: {state}, клетка {x}, {z}, осталось {left}",
                settler.name
            )?;
        }
        self.write_tile(out)
    }

    fn write_tile(&self, out: &mut String) -> std::fmt::Result {
        let Some((x, z)) = self.tile else {
            return write!(out, "Клетка: нет");
        };
        write!(out, "Клетка {x}, {z}: ")?;
        let Some(tile) = self.scene.map.get(x, z) else {
            return write!(out, "за краем карты");
        };
        let kind = match tile.kind {
            TileKind::Water if self.scene.map.waters().is_sea(x, z) => "море",
            TileKind::Water => "озеро",
            TileKind::River => "река",
            TileKind::Ford => "брод",
            TileKind::Sand => "песок",
            TileKind::Grass => "трава",
            TileKind::Forest => "лес",
            TileKind::Rock => "скала",
            TileKind::Stone => "камень",
        };
        write!(out, "{kind}, высота {:.2}", tile.height)?;
        if let Some(ore) = self.scene.map.ore((x, z)) {
            write!(out, ", {}", item_name(crate::world::Item::Ore(ore)))?;
        }

        let structures = self.scene.structures();
        if let Some(material) = structures.floor((x, z)) {
            write!(out, ", пол ({})", material_name(material.item()))?;
        }
        if let Some(material) = structures.bridge((x, z)) {
            write!(out, ", мост ({})", material_name(material.item()))?;
        }
        if let Some(material) = structures.roof((x, z)) {
            write!(out, ", крыша ({})", material_name(material.item()))?;
        }
        if let Some(design) = structures.standing_design((x, z)) {
            let name = structure_name(design.structure);
            let material = material_name(design.material.item());
            write!(out, ", {name} ({material})")?;
        }
        if self.scene.stockpile().contains((x, z)) {
            write!(out, ", склад")?;
        }
        if let Some(pile) = self.scene.piles().get((x, z)) {
            write!(out, ", {}: {}", item_name(pile.item), pile.count)?;
        }
        if let Some(room) = structures.room_at((x, z)) {
            write!(out, ", комната {} м²", room.tiles.len())?;
        }
        Ok(())
    }
}

fn ms(time: Duration) -> f32 {
    time.as_secs_f32() * 1000.0
}

fn megabytes(bytes: u64) -> f32 {
    bytes as f32 / (1024.0 * 1024.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summary_appears_after_half_a_second() {
        let mut times = FrameTimes::default();
        for _ in 0..9 {
            times.add_busy(Duration::from_millis(5));
            times.add_frame(Duration::from_millis(50));
        }
        assert!(times.shown.average.is_zero(), "ещё рано");
        times.add_busy(Duration::from_millis(5));
        times.add_frame(Duration::from_millis(150));
        assert_eq!(times.shown.average, Duration::from_millis(60));
        assert_eq!(times.shown.worst, Duration::from_millis(150));
        assert_eq!(times.shown.busy, Duration::from_millis(5));
        assert_eq!(times.count, 0, "счёт начинается заново");
    }
}
