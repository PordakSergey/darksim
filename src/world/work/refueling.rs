//! Дрова для очагов. Без них зимой не прожить, поэтому это дело важнее
//! стройки.

use super::{Job, Others, SEARCH_LIMIT};
use crate::world::{area::TilePos, items::Item, scene::Scene, settlers::Settler};

impl Scene {
    /// Сколько брёвен нужно всем очагам вместе.
    pub(super) fn missing_firewood(&self) -> u32 {
        let hearths = self.hearths.tiles();
        hearths.map(|tile| self.hearth_needs(tile)).sum()
    }

    pub(super) fn find_refueling_job(
        &self,
        settler: &Settler,
        others: &Others,
    ) -> Option<(Job, Vec<TilePos>)> {
        let cold = self
            .hearths
            .tiles()
            .filter(|&tile| self.hearth_needs(tile) > 0 && !others.has_taken(Job::Refuel(tile)));
        let hearth = self.nearest(settler, cold.map(|tile| (tile, tile)), |tile| {
            self.path_beside(settler, tile, SEARCH_LIMIT)
        });
        let (tile, path) = hearth?;
        match settler.cargo() {
            Some(cargo) if cargo.item == Item::Logs => Some((Job::Refuel(tile), path)),
            Some(_) => None,
            None if self.missing_firewood() <= others.carried(Item::Logs) => None,
            None => {
                let piles = self.piles().of(Item::Logs).map(|tile| (tile, tile));
                let piles = piles.filter(|&(tile, _)| !others.has_taken(Job::Fetch(tile)));
                let (tile, path) = self.nearest(settler, piles, |tile| {
                    self.path_to(settler, tile, SEARCH_LIMIT)
                })?;
                Some((Job::Fetch(tile), path))
            }
        }
    }

    pub(super) fn refuel(&mut self, settler: &mut Settler, tile: TilePos) {
        if settler.is_walking() {
            return;
        }
        if settler.is_beside(tile) {
            let logs = self.hearth_needs(tile).min(settler.carried(Item::Logs));
            self.hearths.refuel(tile, logs);
            settler.put_down(logs);
        }
        settler.stop_job();
    }
}
