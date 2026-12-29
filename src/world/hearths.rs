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
        self.is_cold_outside() && self.hearths.fuel(tile) > 0.0
    }

    pub(super) fn burn_hearths(&mut self, hours: f32) {
        if self.is_cold_outside() {
            let burnt = hours / self.config.warmth.hearth.burn_hours;
            for fuel in self.hearths.fuel.values_mut() {
                *fuel = (*fuel - burnt).max(0.0);
            }
        }
    }

    /// Сколько брёвен пора подбросить в этот очаг.
    pub(super) fn hearth_needs(&self, tile: TilePos) -> u32 {
        let config = &self.config.warmth.hearth;
        let fuel = self.hearths.fuel(tile);
        let is_low = fuel < config.refill_below as f32;
        if self.is_cold_outside() && is_low {
            config.capacity.saturating_sub(fuel.ceil() as u32)
        } else {
            0
        }
    }

    /// Сколько градусов в клетке: в комнате, у костра или просто на улице.
    pub fn temperature_at(&self, tile: TilePos) -> f32 {
        if let Some(room) = self.structures().room_at(tile) {
            return self.room_temperature(room);
        }
        let outdoors = self.outdoor_temperature();
        let (x, z) = tile;
        let radius = OPEN_FIRE_RADIUS;
        let near = Area::between((x - radius, z - radius), (x + radius, z + radius));
        // Огонь за стеной не греет: он в своей комнате.
        let is_open = |tile| self.structures().room_at(tile).is_none() && self.is_burning(tile);
        let mut fires = self.hearths.tiles().filter(|&tile| near.contains(tile));
        if fires.any(is_open) {
            outdoors + self.config.warmth.hearth.open_fire
        } else {
            outdoors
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
        let warmer = (config.room.shelter + heat / room.tiles.len() as f32) * kept;
        (outdoors + warmer).min(config.room.limit.max(outdoors))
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
