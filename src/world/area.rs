//! Координаты клеток и прямоугольные области, которые протягивают мышью.

/// Клетка карты (x, z). Может быть и за краем карты.
pub type TilePos = (i32, i32);

/// Четыре соседа по сторонам.
pub const SIDES: [TilePos; 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];

pub fn offset(tile: TilePos, by: TilePos) -> TilePos {
    (tile.0 + by.0, tile.1 + by.1)
}

/// Прямоугольник между двумя клетками, включая обе.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Area {
    min: TilePos,
    max: TilePos,
}

impl Area {
    pub fn between(a: TilePos, b: TilePos) -> Self {
        Self {
            min: (a.0.min(b.0), a.1.min(b.1)),
            max: (a.0.max(b.0), a.1.max(b.1)),
        }
    }

    pub fn contains(self, (x, z): TilePos) -> bool {
        (self.min.0..=self.max.0).contains(&x) && (self.min.1..=self.max.1).contains(&z)
    }

    pub fn tiles(self) -> impl Iterator<Item = TilePos> {
        (self.min.1..=self.max.1).flat_map(move |z| (self.min.0..=self.max.0).map(move |x| (x, z)))
    }

    /// Только край. У полоски шириной в клетку край это она вся,
    /// поэтому одним движением можно вести и линию, и стены комнаты.
    pub fn outline(self) -> impl Iterator<Item = TilePos> {
        self.tiles().filter(move |&(x, z)| {
            x == self.min.0 || x == self.max.0 || z == self.min.1 || z == self.max.1
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outline_of_room_and_line() {
        let room = Area::between((5, 4), (1, 1));
        assert_eq!(room.tiles().count(), 20);
        assert_eq!(room.outline().count(), 14);
        let line = Area::between((3, 2), (7, 2));
        assert_eq!(line.outline().count(), 5);
        assert_eq!(Area::between((0, 0), (0, 0)).outline().count(), 1);
    }
}
