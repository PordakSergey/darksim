//! Очаги: сколько в них дров, горят ли и насколько от них тепло.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{
    area::{Area, TilePos},
    scene::Scene,
    structures::{Room, Structure},
};

/// На сколько клеток вокруг тепло от огня под открытым небом.
pub const OPEN_FIRE_RADIUS: i32 = 2;

/// Дрова в очагах, в брёвнах. Сгорают понемногу, поэтому число дробное.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Hearths {
    #[serde(with = "crate::save::pairs")]
    fuel: BTreeMap<TilePos, f32>,
}

impl Hearths {
    pub fn fuel(&self, tile: TilePos) -> f32 {
        self.fuel.get(&tile).copied().unwrap_or(0.0)
    }

    pub fn tiles(&self) -> impl Iterator<Item = TilePos> {
        self.fuel.keys().copied()
    }

    /// Очаг построили. Если его только переложили, дрова остаются.
    pub fn add(&mut self, tile: TilePos) {
        self.fuel.entry(tile).or_insert(0.0);
    }

    /// Очаг снесли. Возвращает целые брёвна, которые в нём остались.
    pub fn remove(&mut self, tile: TilePos) -> u32 {
        self.fuel.remove(&tile).unwrap_or(0.0) as u32
    }

    pub fn refuel(&mut self, tile: TilePos, logs: u32) {
        if let Some(fuel) = self.fuel.get_mut(&tile) {
            *fuel += logs as f32;
        }
    }
}

impl Scene {
    pub fn hearths(&self) -> &Hearths {
        &self.hearths
    }

    /// Холодно ли на улице настолько, что пора топить.
    pub fn is_cold_outside(&self) -> bool {
        self.outdoor_temperature() < self.config.warmth.comfortable
    }

    pub fn is_burning(&self, tile: TilePos) -> bool {
        self.is_cold_outside() && self.hearths.fuel(tile) > 0.0 && !self.is_soaked(tile)
    }

    pub(super) fn burn_hearths(&mut self, hours: f32) {
        if self.is_cold_outside() {
            let burnt = hours / self.config.warmth.hearth.burn_hours;
            let burning = self.hearths.tiles().filter(|&tile| self.is_burning(tile));
            for tile in burning.collect::<Vec<_>>() {
                if let Some(fuel) = self.hearths.fuel.get_mut(&tile) {
                    *fuel = (*fuel - burnt).max(0.0);
                }
            }
        }
    }

    /// Сколько брёвен пора подбросить в этот очаг.
    pub(super) fn hearth_needs(&self, tile: TilePos) -> u32 {
        let config = &self.config.warmth.hearth;
        let fuel = self.hearths.fuel(tile);
        let is_low = fuel < config.refill_below as f32;
        // Залитый дождём не разжечь.
        if self.is_cold_outside() && is_low && !self.is_soaked(tile) {
            config.capacity.saturating_sub(fuel.ceil() as u32)
        } else {
            0
        }
    }

    /// Сколько градусов в клетке: в комнате, у костра или просто на улице.
    pub fn temperature_at(&self, tile: TilePos) -> f32 {
        let room = self.structures().room_at(tile);
        let outdoors = self.outdoor_temperature();
        let base = room.map_or(outdoors, |room| self.room_temperature(room));
        let (x, z) = tile;
        let radius = OPEN_FIRE_RADIUS;
        let near = Area::between((x - radius, z - radius), (x + radius, z + radius));
        // Огонь за стеной не греет. А под крышей его тепло уже учтено.
        let number = |room: Option<&Room>| room.map(|room| room.tiles[0]);
        let is_near = |&tile: &TilePos| {
            near.contains(tile)
                && self.is_burning(tile)
                && self.structures().roof(tile).is_none()
                && number(self.structures().room_at(tile)) == number(room)
        };
        if self.hearths.tiles().any(|tile| is_near(&tile)) {
            base.max(outdoors + self.config.warmth.hearth.open_fire)
        } else {
            base
        }
    }

    pub fn room_temperature(&self, room: &Room) -> f32 {
        let config = &self.config.warmth;
        let outdoors = self.outdoor_temperature();
        let heat = room.hearths.iter().filter(|&&tile| self.is_burning(tile));
        let heat: f32 = heat
            .filter_map(|&tile| self.structures().standing_design(tile))
            .filter(|design| design.structure == Structure::Hearth)
            .map(|design| config.hearth.heat(design.material))
            .sum();
        // Среднее по всем стенам: чем лучше они держат тепло, тем теплее внутри.
        let walls = &room.walls;
        let total = (walls.wood + walls.stone + walls.rock).max(1) as f32;
        let kept = (walls.wood as f32 * config.room.wood
            + walls.stone as f32 * config.room.stone
            + walls.rock as f32 * config.room.rock)
            / total;
        // Через дыры в крыше тепло уходит: без неё внутри как на улице.
        let area = room.tiles.len() as f32;
        let closed = (room.roofed as f32 / area).powi(2);
        if outdoors > config.room.limit {
            // В жару, наоборот, внутри прохладнее.
            let cooler = config.room.shade * kept * closed;
            return outdoors - cooler.min(outdoors - config.room.limit);
        }
        let warmer = (config.room.shelter + heat / area) * kept * closed;
        (outdoors + warmer).min(config.room.limit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{Plan, construction::winter_meadow};

    fn room(is_stone: bool) -> Scene {
        let mut scene = winter_meadow();
        let area = Area::between((60, 60), (67, 66));
        for plan in [
            Plan::walls(area),
            Plan::single(Structure::Door, (60, 62)),
            Plan::single(Structure::Hearth, (62, 62)),
            Plan::roof(area),
        ] {
            scene.build_now(if is_stone { plan.in_stone() } else { plan });
        }
        scene
    }

    #[test]
    fn hearth_warms_the_room_and_stone_keeps_more() {
        let inside = (63, 63);
        let mut wooden = room(false);
        let outdoors = wooden.outdoor_temperature();
        assert!(outdoors < -5.0);
        assert_eq!(wooden.temperature_at((50, 50)), outdoors);
        let empty = wooden.temperature_at(inside);
        assert!(empty > outdoors && empty < 0.0, "без огня холодно: {empty}");

        wooden.hearths.refuel((62, 62), 5);
        let mut stone = room(true);
        stone.hearths.refuel((62, 62), 5);
        let (wooden, stone) = (wooden.temperature_at(inside), stone.temperature_at(inside));
        assert!(wooden > empty + 10.0, "{wooden}");
        assert!(stone > wooden, "{stone} {wooden}");
    }

    /// Без крыши очаг не греет комнату, но рядом с ним тепло, как у костра.
    #[test]
    fn room_without_a_roof_is_cold() {
        let mut scene = winter_meadow();
        let area = Area::between((60, 60), (69, 69));
        scene.build_now(Plan::walls(area));
        scene.build_now(Plan::single(Structure::Hearth, (62, 62)));
        scene.hearths.refuel((62, 62), 5);
        let far = (67, 67);
        assert_eq!(scene.temperature_at(far), scene.outdoor_temperature());
        assert!(scene.temperature_at((63, 63)) > 10.0);
        scene.build_now(Plan::roof(area));
        assert!(scene.temperature_at(far) > scene.outdoor_temperature() + 5.0);
    }

    #[test]
    fn open_fire_warms_only_nearby_and_burns_out() {
        let mut scene = winter_meadow();
        let fire = (50, 50);
        scene.build_now(Plan::single(Structure::Hearth, fire));
        assert_eq!(
            scene.hearth_needs(fire),
            scene.config.warmth.hearth.capacity
        );
        scene.hearths.refuel(fire, 4);
        assert_eq!(scene.hearth_needs(fire), 0);
        assert!(scene.temperature_at((52, 51)) > 10.0);
        assert!(scene.temperature_at((53, 50)) < 0.0);
        scene.burn_hearths(3.9 * scene.config.warmth.hearth.burn_hours);
        assert!(scene.is_burning(fire) && scene.hearth_needs(fire) > 0);
        scene.burn_hearths(scene.config.warmth.hearth.burn_hours);
        assert!(!scene.is_burning(fire));
    }
}
