//! Чертежи: постройки, которые задуманы, но ещё не готовы.
//!
//! Игрок ставит чертёж, поселенцы приносят материал и строят. Сквозь чертёж
//! можно ходить, свет он не задерживает и комнат не образует.

use std::collections::BTreeMap;

use glam::Vec3;

use serde::{Deserialize, Serialize};

use super::{
    area::TilePos,
    items::{Item, Pile},
    map::tile_center,
    scene::{Mark, Object, Scene},
    sounds::Sound,
    structures::{Design, Material, Structure},
};
use crate::config::ConstructionConfig;

/// Место стройки. В одной клетке их может быть три: пол, то, что на нём, и крыша.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize)]
pub struct Site {
    pub tile: TilePos,
    pub is_floor: bool,
    #[serde(default)]
    pub is_roof: bool,
}

impl Site {
    fn new(tile: TilePos, structure: Structure) -> Self {
        Self {
            tile,
            is_floor: structure == Structure::Floor,
            is_roof: structure == Structure::Roof,
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Blueprint {
    pub design: Design,
    /// Сколько материала уже принесли.
    pub delivered: u32,
    /// Сколько секунд уже строили.
    pub progress: f32,
}

impl Blueprint {
    /// Из чего строится и сколько ещё нужно. Цену могли изменить на ходу, и
    /// тогда принесённого бывает больше, чем нужно.
    pub fn missing(&self, config: &ConstructionConfig) -> Pile {
        let Pile { item, count } = config.cost(self.design);
        let count = count.saturating_sub(self.delivered);
        Pile { item, count }
    }

    /// Какая часть готова, от 0 до 1.
    fn done(&self, config: &ConstructionConfig) -> f32 {
        (self.progress / config.price(self.design).seconds).min(1.0)
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Blueprints {
    #[serde(with = "crate::save::pairs")]
    sites: BTreeMap<Site, Blueprint>,
}

impl Blueprints {
    pub fn get(&self, site: Site) -> Option<&Blueprint> {
        self.sites.get(&site)
    }

    pub fn get_mut(&mut self, site: Site) -> Option<&mut Blueprint> {
        self.sites.get_mut(&site)
    }

    pub fn iter(&self) -> impl Iterator<Item = (Site, &Blueprint)> {
        self.sites
            .iter()
            .map(|(&site, blueprint)| (site, blueprint))
    }

    /// Что задумано поставить в клетку. Пол сюда не относится.
    pub fn standing(&self, tile: TilePos) -> Option<Structure> {
        self.standing_design(tile).map(|design| design.structure)
    }

    /// То же вместе с материалом.
    pub fn standing_design(&self, tile: TilePos) -> Option<Design> {
        let site = Site {
            tile,
            is_floor: false,
            is_roof: false,
        };
        self.get(site).map(|blueprint| blueprint.design)
    }

    /// Из чего здесь задумана крыша.
    pub fn roof(&self, tile: TilePos) -> Option<Material> {
        let blueprint = self.get(Site::new(tile, Structure::Roof))?;
        Some(blueprint.design.material)
    }

    /// Из чего здесь задуман пол.
    pub fn floor(&self, tile: TilePos) -> Option<Material> {
        let site = Site {
            tile,
            is_floor: true,
            is_roof: false,
        };
        self.get(site).map(|blueprint| blueprint.design.material)
    }
}

impl Scene {
    /// Сколько такого материала не хватает всем чертежам вместе.
    pub fn missing(&self, item: Item) -> u32 {
        let config = &self.config.construction;
        let sites = self.blueprints.sites.values();
        let missing = sites.map(|blueprint| blueprint.missing(config));
        missing
            .filter(|pile| pile.item == item)
            .map(|pile| pile.count)
            .sum()
    }

    pub fn blueprints(&self) -> &Blueprints {
        &self.blueprints
    }

    /// Ставит чертёж. То, что он заменяет, отменяется.
    pub(super) fn add_blueprint(&mut self, tile: TilePos, design: Design) {
        let site = Site::new(tile, design.structure);
        self.cancel_blueprint(site);
        if design.structure.is_barrier() {
            // Под стеной пола не бывает.
            self.cancel_blueprint(Site {
                tile,
                is_floor: true,
                is_roof: false,
            });
        }
        let blueprint = Blueprint {
            design,
            delivered: 0,
            progress: 0.0,
        };
        self.blueprints.sites.insert(site, blueprint);
    }

    /// Убирает чертёж. Принесённое остаётся лежать рядом.
    fn cancel_blueprint(&mut self, site: Site) -> bool {
        let Some(blueprint) = self.blueprints.sites.remove(&site) else {
            return false;
        };
        if blueprint.delivered > 0 {
            let material = blueprint.design.material.item();
            self.drop_items(site.tile, material, blueprint.delivered);
        }
        true
    }

    /// Убирает все чертежи в клетке.
    pub(super) fn cancel_blueprints_at(&mut self, tile: TilePos) -> bool {
        let roof = self.cancel_blueprint(Site::new(tile, Structure::Roof));
        let standing = self.cancel_blueprint(Site {
            tile,
            is_floor: false,
            is_roof: false,
        });
        let floor = self.cancel_blueprint(Site {
            tile,
            is_floor: true,
            is_roof: false,
        });
        roof || standing || floor
    }

    /// Чертёж готов: превращается в настоящую постройку.
    pub(super) fn complete_blueprint(&mut self, site: Site) {
        let Some(blueprint) = self.blueprints.sites.remove(&site) else {
            return;
        };
        if site.is_roof {
            self.complete_roof(site.tile, blueprint.design);
            return;
        }
        // Старое разобрали: часть материала возвращается, как при сносе.
        let replaced = if site.is_floor {
            let material = self.structures.floor(site.tile);
            material.map(|material| Design {
                structure: Structure::Floor,
                material,
            })
        } else {
            self.structures.standing_design(site.tile)
        };
        let place = tile_center(site.tile.0, site.tile.1);
        self.sound(Sound::Built(blueprint.design.material), place);
        self.structures.set(site.tile, blueprint.design);
        self.bushes.remove(site.tile);
        self.fields.remove(site.tile);
        if blueprint.design.structure == Structure::Hearth {
            self.hearths.add(site.tile);
        }
        if !site.is_floor {
            self.stockpile.remove(site.tile);
            self.push_items_out(site.tile);
        }
        if let Some(old) = replaced {
            self.drop_refund(site.tile, old);
        }
        self.structures_changed();
    }

    /// Крыша ложится поверх всего и ничего под собой не трогает.
    fn complete_roof(&mut self, tile: TilePos, design: Design) {
        let place = tile_center(tile.0, tile.1);
        self.sound(Sound::Built(design.material), place);
        let old = self.structures.roof(tile);
        self.structures.set(tile, design);
        if let Some(material) = old {
            let structure = Structure::Roof;
            self.drop_refund(
                tile,
                Design {
                    structure,
                    material,
                },
            );
        }
        self.structures_changed();
    }

    /// Призраки чертежей, а у начатых ещё и готовая часть: она растёт из земли.
    pub(super) fn blueprint_objects(&self) -> Vec<(Object, Mark)> {
        let is_barrier = |tile| {
            self.blueprints
                .standing(tile)
                .is_some_and(Structure::is_barrier)
        };
        let mut objects = Vec::new();
        for (site, blueprint) in self.blueprints.iter() {
            // Заглядываем в дом: недостроенная крыша тоже не мешает.
            if site.is_roof && self.roof_view.is_open_at(site.tile) {
                continue;
            }
            let ground = self.tile_height(site.tile);
            let parts =
                self.structures
                    .planned_objects(site.tile, blueprint.design, ground, is_barrier);
            let done = blueprint.done(&self.config.construction);
            for part in parts {
                objects.push((part, Mark::Blueprint));
                if done > 0.0 {
                    // Чуть шире призрака, чтобы он не просвечивал поверх.
                    let scale = Vec3::new(1.012, done.max(0.06), 1.012);
                    let built = Object {
                        transform: part.transform * glam::Mat4::from_scale(scale),
                        ..part
                    };
                    objects.push((built, Mark::None));
                }
            }
        }
        objects
    }

    /// Мгновенно достраивает всё задуманное. В игре так нельзя, а тестам,
    /// которые проверяют не стройку, ждать поселенцев незачем.
    #[cfg(test)]
    pub fn build_now(&mut self, plan: super::Plan) -> usize {
        let placed = self.execute(plan);
        let sites: Vec<Site> = self.blueprints.sites.keys().copied().collect();
        for site in sites {
            self.complete_blueprint(site);
        }
        placed
    }
}
