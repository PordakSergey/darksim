//! Поиск комнат: областей, полностью окружённых стенами и дверями.

use super::{Design, Material, Structure};
use crate::world::{
    area::{SIDES, TilePos, offset},
    map::MAP_SIZE,
};

/// Замкнутая комната.
#[derive(Debug)]
pub struct Room {
    pub tiles: Vec<TilePos>,
    /// Сколько дверей в неё ведёт.
    pub doors: usize,
    pub torches: usize,
    pub hearths: Vec<TilePos>,
    pub walls: Walls,
    /// Над сколькими клетками есть крыша.
    pub roofed: usize,
}

/// Из чего стены и крыша комнаты: сколько отрезков какого вида смотрит внутрь.
#[derive(Clone, Copy, Default, Debug)]
pub struct Walls {
    pub wood: usize,
    pub stone: usize,
    pub rock: usize,
}

#[derive(Default)]
pub struct Rooms {
    rooms: Vec<Room>,
    /// Номер комнаты для каждой клетки карты. Пусто, пока ничего не построено.
    by_tile: Vec<Option<usize>>,
}

impl Rooms {
    /// Заливка: из каждой свободной клетки «разливаемся» по соседним, пока не
    /// упрёмся в преграды. Если дошли до края карты, это улица, иначе комната.
    /// По диагонали между стенами не протечь.
    /// `design_at`: что стоит в клетке, `is_rock`: скала ли там. Скала держит комнату
    /// наравне со стеной, но долина среди скал без единой стены это не комната.
    pub fn find(
        design_at: impl Fn(TilePos) -> Option<Design>,
        is_rock: impl Fn(TilePos) -> bool,
        roof: impl Fn(TilePos) -> Option<Material>,
    ) -> Self {
        let at = |tile| design_at(tile).map(|design| design.structure);
        let is_built = |tile| at(tile).is_some_and(Structure::is_barrier);
        let count = MAP_SIZE * MAP_SIZE;
        // Клетки, куда заливка не пойдёт: сначала преграды, потом и всё залитое.
        let mut closed: Vec<bool> = (0..count)
            .map(|i| is_built(position(i)) || is_rock(position(i)))
            .collect();
        let mut found = Self {
            rooms: Vec::new(),
            by_tile: vec![None; count],
        };

        for start in 0..count {
            if closed[start] {
                continue;
            }
            closed[start] = true;
            let mut tiles = vec![position(start)];
            let mut doors = Vec::new();
            let mut is_outdoors = false;
            let mut walls = Walls::default();
            let mut next = 0;
            // Список растёт, пока мы по нему идём.
            while next < tiles.len() {
                let tile = tiles[next];
                next += 1;
                for side in SIDES {
                    let neighbour = offset(tile, side);
                    match design_at(neighbour) {
                        Some(design) if design.structure.is_barrier() => match design.material {
                            Material::Wood => walls.wood += 1,
                            Material::Stone => walls.stone += 1,
                        },
                        _ if is_rock(neighbour) => walls.rock += 1,
                        _ => {}
                    }
                    let Some(index) = index(neighbour) else {
                        is_outdoors = true;
                        continue;
                    };
                    if !closed[index] {
                        closed[index] = true;
                        tiles.push(neighbour);
                    } else if at(neighbour) == Some(Structure::Door) && !doors.contains(&neighbour)
                    {
                        doors.push(neighbour);
                    }
                }
            }
            if walls.wood + walls.stone > 0 && !is_outdoors {
                for &tile in &tiles {
                    if let Some(index) = index(tile) {
                        found.by_tile[index] = Some(found.rooms.len());
                    }
                }
                let is_torch = |&&tile: &&TilePos| at(tile) == Some(Structure::Torch);
                // Крыша держит тепло наравне со стенами.
                let roofs: Vec<Material> = tiles.iter().filter_map(|&tile| roof(tile)).collect();
                for material in &roofs {
                    match material {
                        Material::Wood => walls.wood += 1,
                        Material::Stone => walls.stone += 1,
                    }
                }
                let torches = tiles.iter().filter(is_torch).count();
                let is_hearth = |tile: &TilePos| at(*tile) == Some(Structure::Hearth);
                let hearths = tiles.iter().copied().filter(is_hearth).collect();
                found.rooms.push(Room {
                    tiles,
                    doors: doors.len(),
                    torches,
                    hearths,
                    walls,
                    roofed: roofs.len(),
                });
            }
        }
        found
    }

    #[cfg(test)]
    pub fn iter(&self) -> impl Iterator<Item = &Room> {
        self.rooms.iter()
    }

    pub fn at(&self, tile: TilePos) -> Option<&Room> {
        let number = *self.by_tile.get(index(tile)?)?;
        self.rooms.get(number?)
    }
}

fn position(index: usize) -> TilePos {
    ((index % MAP_SIZE) as i32, (index / MAP_SIZE) as i32)
}

/// `None` за краем карты.
fn index((x, z): TilePos) -> Option<usize> {
    let size = MAP_SIZE as i32;
    ((0..size).contains(&x) && (0..size).contains(&z)).then(|| (z * size + x) as usize)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::area::Area;

    /// Дом 7×5 с перегородкой на x = 13, факелом в правой комнате и дверями
    /// в указанных клетках.
    fn house(doors: &[TilePos], holes: &[TilePos]) -> Rooms {
        let outer = Area::between((10, 10), (16, 14));
        let is_wall = |tile: TilePos| {
            let on_outline = outer.outline().any(|t| t == tile);
            let partition = tile.0 == 13 && outer.contains(tile);
            (on_outline || partition) && !holes.contains(&tile)
        };
        let at = |tile| {
            if doors.contains(&tile) {
                Some(Structure::Door)
            } else if tile == (15, 13) {
                Some(Structure::Torch)
            } else {
                is_wall(tile).then_some(Structure::Wall)
            }
        };
        Rooms::find(|tile| at(tile).map(Design::from), |_| false, |_| None)
    }

    #[test]
    fn partition_makes_two_rooms() {
        let rooms = house(&[(13, 12), (10, 12)], &[]);
        assert_eq!(rooms.rooms.len(), 2);
        let (left, right) = (rooms.at((11, 12)).unwrap(), rooms.at((15, 11)).unwrap());
        assert_eq!((left.tiles.len(), left.doors), (6, 2));
        assert_eq!((right.tiles.len(), right.doors), (6, 1));
        assert_eq!((left.torches, right.torches), (0, 1));
        assert!(rooms.at((5, 5)).is_none(), "улица");
        assert!(rooms.at((13, 11)).is_none(), "сама стена");
        assert!(rooms.at((-1, 500)).is_none(), "за краем карты");
    }

    #[test]
    fn hole_in_the_wall_opens_the_room() {
        assert_eq!(house(&[], &[(12, 10)]).rooms.len(), 1);
        assert_eq!(house(&[], &[(13, 12)]).rooms.len(), 1, "дыра в перегородке");
        // Угол можно убрать: по диагонали внутрь не попасть.
        assert_eq!(house(&[], &[(10, 10)]).rooms.len(), 2);
    }

    /// Пещера с одной дверью на входе и долина, где никто ничего не строил.
    #[test]
    fn rocks_close_the_room_but_only_with_walls() {
        let cave = Area::between((20, 20), (22, 22));
        let valley = Area::between((40, 40), (44, 44));
        let entrance = (21, 23);
        let is_rock = |tile: TilePos| {
            let is_mountain = Area::between((15, 15), (50, 50)).contains(tile);
            let is_path = tile.0 == 21 && tile.1 > 22;
            is_mountain && !cave.contains(tile) && !valley.contains(tile) && !is_path
        };
        let with_door = |tile| (tile == entrance).then_some(Design::from(Structure::Door));
        let rooms = Rooms::find(with_door, is_rock, |_| None);
        assert_eq!(rooms.rooms.len(), 1);
        let room = rooms.at((21, 21)).unwrap();
        assert_eq!((room.tiles.len(), room.doors), (9, 1));
        assert_eq!((room.walls.wood, room.walls.rock), (1, 11));
        assert!(Rooms::find(|_| None, is_rock, |_| None).rooms.is_empty());
    }
}
