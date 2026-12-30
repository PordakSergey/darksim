//! Режим строительства: выбранный инструмент и то, что им протягивают.

use super::{
    thing_info::{material_name, structure_name},
    toolbar::capitalized,
};
use crate::config::ConstructionConfig;
use crate::world::{Area, Design, Material, Plan, Structure, TilePos};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    /// Построить. Из чего, выбирают отдельно, на панели.
    Build(Structure),
    Demolish,
    Chop,
    Gather,
    Stock,
    Mine,
    Farm,
    Fish,
}

impl Tool {
    pub fn name(self) -> &'static str {
        match self {
            // Раздел и так называется «Освещение», а кнопка узкая.
            Self::Build(Structure::WallTorch) => "настенный",
            Self::Build(structure) => structure_name(structure),
            Self::Demolish => "снос",
            Self::Chop => "рубка",
            Self::Gather => "сбор ягод",
            Self::Stock => "склад",
            Self::Mine => "копать",
            Self::Farm => "грядки",
            Self::Fish => "рыбалка",
        }
    }

    /// Подсказка вместе с ценой.
    pub fn hint_with_cost(self, material: Material, config: &ConstructionConfig) -> String {
        let Self::Build(structure) = self else {
            return self.hint().to_owned();
        };
        let cost = config.cost(Design {
            structure,
            material,
        });
        let material = capitalized(material_name(cost.item));
        format!("{}. {material}: {}", self.hint(), cost.count)
    }

    /// Как пользоваться, одной строкой.
    fn hint(self) -> &'static str {
        match self {
            Self::Build(structure) => match structure {
                Structure::Wall => "Протяните линию или сразу стены целой комнаты",
                Structure::Door => "Щёлкните по стене: дверь врежется в неё",
                Structure::Window => "Щёлкните по стене: ночью светится, если в комнате факел",
                Structure::Floor => "Протяните через комнату, стены пол не заденет",
                Structure::Bridge => {
                    "Протяните над водой от берега: строят с суши, клетка за клеткой"
                }
                Structure::Torch => "Щёлкните, где поставить",
                Structure::WallTorch => {
                    "Щёлкните по стене с нужной стороны: место на полу останется свободным"
                }
                Structure::Bed => "Щёлкните, где поставить: изголовье встанет к стене",
                Structure::Hearth => "Щёлкните, где поставить: греет комнату, дрова принесут сами",
                Structure::Roof => {
                    "Протяните над домом вместе со стенами: укроет от снега и холода"
                }
            },
            Self::Demolish => "Протяните область: сначала снимут чертежи и крышу, потом остальное",
            Self::Chop => "Протяните область с деревьями, ещё раз: снять пометку",
            Self::Gather => "Протяните область с кустами: ягоды соберут всякий раз, как созреют",
            Self::Stock => "Протяните зону: сюда снесут всё, что лежит вокруг, ещё раз: убрать",
            Self::Mine => "Протяните область на скале: её выкопают с края вглубь, ещё раз: снять",
            Self::Farm => "Протяните по земле: вскопают, засеют репой и соберут, ещё раз: убрать",
            Self::Fish => "Протяните по воде у берега или моста: наловят рыбы, ещё раз: убрать",
        }
    }
}

pub struct BuildTool {
    pub tool: Tool,
    /// Клетка, где нажали кнопку мыши. `None`, пока она не нажата.
    drag_start: Option<TilePos>,
}

impl BuildTool {
    pub fn new(tool: Tool) -> Self {
        Self {
            tool,
            drag_start: None,
        }
    }

    pub fn start_drag(&mut self, tile: TilePos) {
        self.drag_start = Some(tile);
    }

    pub fn is_dragging(&self) -> bool {
        self.drag_start.is_some()
    }

    /// Заканчивает или отменяет протягивание. Возвращает, было ли оно начато.
    pub fn stop_drag(&mut self) -> bool {
        self.drag_start.take().is_some()
    }

    /// Что получится, если отпустить кнопку сейчас. `tile`: клетка под курсором.
    /// `material`: из чего строить.
    pub fn plan(&self, tile: TilePos, material: Material) -> Plan {
        let area = Area::between(self.drag_start.unwrap_or(tile), tile);
        match self.tool {
            Tool::Build(structure) => {
                let is_area = matches!(
                    structure,
                    Structure::Wall | Structure::Floor | Structure::Bridge | Structure::Roof
                );
                // Дверь и мебель ставят по одной, туда, где отпустили кнопку.
                let area = if is_area {
                    area
                } else {
                    Area::between(tile, tile)
                };
                Plan::Build(
                    Design {
                        structure,
                        material,
                    },
                    area,
                )
            }
            Tool::Demolish => Plan::Demolish(area),
            Tool::Chop => Plan::Chop(area),
            Tool::Gather => Plan::Gather(area),
            Tool::Stock => Plan::Stock(area),
            Tool::Mine => Plan::Mine(area),
            Tool::Farm => Plan::Farm(area),
            Tool::Fish => Plan::Fish(area),
        }
    }
}
