//! Панель выбранного дерева, куста, руды или кучи предметов.

use crate::{
    save::Moment,
    ui::{Anchor, Line, Panel, Tone},
    world::{
        Conditions, Crop, Date, Item, MeshKind, Ore, Room, Scene, Season, Selection, Structure,
        TilePos,
    },
};

pub fn item_name(item: Item) -> &'static str {
    match item {
        Item::Logs => "брёвна",
        Item::Berries => "ягоды",
        Item::Turnips => "репа",
        Item::Fish => "рыба",
        Item::Stone => "камень",
        Item::Ore(Ore::Coal) => "уголь",
        Item::Ore(Ore::Iron) => "железная руда",
        Item::Ore(Ore::Copper) => "медная руда",
        Item::Ore(Ore::Silver) => "серебряная руда",
        Item::Ore(Ore::Gold) => "золотая руда",
    }
}

/// Как материал называется в ценах и запасах, где места мало.
pub fn material_name(item: Item) -> &'static str {
    match item {
        Item::Logs => "древесина",
        Item::Ore(Ore::Iron) => "железо",
        Item::Ore(Ore::Copper) => "медь",
        Item::Ore(Ore::Silver) => "серебро",
        Item::Ore(Ore::Gold) => "золото",
        other => item_name(other),
    }
}

pub fn structure_name(structure: Structure) -> &'static str {
    match structure {
        Structure::Wall => "стена",
        Structure::Window => "окно",
        Structure::Door => "дверь",
        Structure::Torch => "факел",
        Structure::WallTorch => "настенный факел",
        Structure::Bed => "кровать",
        Structure::Hearth => "очаг",
        Structure::Roof => "крыша",
        Structure::Floor => "пол",
        Structure::Bridge => "мост",
    }
}

/// Название и подробности. `None`, если выбрано что-то другое.
pub fn describe(scene: &Scene) -> Option<(&'static str, Vec<String>)> {
    match scene.selection? {
        Selection::Pile(tile) => {
            let pile = scene.piles().get(tile)?;
            let place = if scene.stockpile().contains(tile) {
                "На складе"
            } else {
                "Не на складе"
            };
            let mut lines = vec![format!("Количество: {}", pile.count), place.to_owned()];
            if let Some(food) = pile.item.food_percent(&scene.config) {
                lines.push(format!("Сытость от одной штуки: {food}%"));
            }
            Some((item_name(pile.item), lines))
        }
        Selection::Bush(tile) => {
            let bush = scene.bushes().get(tile)?;
            let berries = if bush.is_ripe() {
                let count = scene.config.hunger.berries.bush_yield;
                format!("Спелых ягод: {count}")
            } else {
                format!("Ягоды созреют через {:.0} ч", bush.ripens_in().ceil())
            };
            let mut lines = vec![berries];
            if bush.is_marked() {
                lines.push("Собирать, как созреют".to_owned());
            }
            Some(("ягодный куст", lines))
        }
        Selection::Object(id) => {
            let tile = scene.tree_of(id)?;
            let mesh = scene.objects.get(&id)?.mesh;
            let name = match mesh {
                MeshKind::DeadTree | MeshKind::DeadTreeTall => "мёртвое дерево",
                MeshKind::BrokenTree => "сломанное дерево",
                MeshKind::SpruceYoung => "молодая ель",
                MeshKind::Pine => "сосна",
                MeshKind::Oak => "дуб",
                MeshKind::Birch => "берёза",
                MeshKind::CursedTree => "проклятое дерево",
                _ => "ель",
            };
            let logs = scene.config.work.tree(mesh).logs;
            let mut lines = vec![format!("Древесина: {logs}")];
            if scene.is_tree_marked(tile) {
                lines.push("Велено срубить".to_owned());
            }
            Some((name, lines))
        }
        Selection::Tile(tile) if let Some(ore) = scene.map.ore(tile) => {
            let pieces = scene.config.work.ore(ore).pieces;
            let mut lines = vec![format!("В этой клетке: {pieces}")];
            lines.push(if scene.is_rock_marked(tile) {
                "Велено копать".to_owned()
            } else {
                "Чтобы добыть: «Приказы», «копать»".to_owned()
            });
            Some((item_name(Item::Ore(ore)), lines))
        }
        Selection::Tile(tile) => {
            let is_hearth = scene.structures().standing(tile) == Some(Structure::Hearth);
            if is_hearth {
                return Some(("очаг", hearth_lines(scene, tile)));
            }
            if let Some(crop) = scene.fields().get(tile) {
                return Some(("грядка", field_lines(scene, tile, crop)));
            }
            if scene.fishery().contains(tile) {
                let state = if scene.fishery().has_fish(tile) {
                    "Рыба есть".to_owned()
                } else {
                    let hours = scene.fishery().returns_in(tile).ceil();
                    format!("Рыба вернётся через {hours:.0} ч, в мороз позже")
                };
                return Some(("место для рыбалки", vec![state]));
            }
            let room = scene.structures().room_at(tile)?;
            Some(("комната", room_lines(scene, room)))
        }
        Selection::Settler(_) => None,
    }
}

fn field_lines(scene: &Scene, tile: TilePos, crop: Crop) -> Vec<String> {
    let temperature = scene.temperature_at(tile);
    let farming = &scene.config.farming;
    let state = match crop {
        Crop::Untilled(_) if temperature <= 0.0 => "Земля промёрзла, не вскопать".to_owned(),
        Crop::Untilled(done) => format!("Вскопано: {:.0}%", done * 100.0),
        Crop::Empty if temperature > farming.sow_above => "Не засеяна".to_owned(),
        Crop::Empty => "Не засеяна: слишком холодно".to_owned(),
        Crop::Growing(grown) if temperature > scene.config.weather.heat.wither_above => {
            format!("Репа сохнет от жары и не растёт: {:.0}%", grown * 100.0)
        }
        Crop::Growing(grown) if temperature > farming.grow_above => {
            format!("Репа растёт: {:.0}%", grown * 100.0)
        }
        Crop::Growing(grown) => format!("Репе холодно: {:.0}%", grown * 100.0),
        Crop::Ripe => "Репа созрела".to_owned(),
    };
    vec![state, format!("Температура {}", degrees(temperature))]
}

fn hearth_lines(scene: &Scene, tile: TilePos) -> Vec<String> {
    let capacity = scene.config.warmth.hearth.capacity;
    let state = if scene.is_burning(tile) {
        "Горит"
    } else if scene.is_soaked(tile) {
        "Залит дождём: нужна крыша"
    } else if scene.is_cold_outside() {
        "Погас: нужны дрова"
    } else {
        "Не топят: на улице тепло"
    };
    vec![
        state.to_owned(),
        format!(
            "Дрова: {:.0} из {capacity}",
            scene.hearths().fuel(tile).ceil()
        ),
        format!("Рядом {}", degrees(scene.temperature_at(tile))),
    ]
}

fn room_lines(scene: &Scene, room: &Room) -> Vec<String> {
    let burning = room.hearths.iter().filter(|&&tile| scene.is_burning(tile));
    let (burning, hearths) = (burning.count(), room.hearths.len());
    vec![
        format!("Площадь: {} м²", room.tiles.len()),
        format!("Дверей: {}, факелов: {}", room.doors, room.torches),
        match room.roofed {
            0 => "Крыши нет: тепло не держится".to_owned(),
            roofed => format!("Крыша: {roofed} из {} м²", room.tiles.len()),
        },
        format!("Очагов: {hearths}, горит: {burning}"),
        format!("Внутри {}", degrees(scene.room_temperature(room))),
    ]
}

/// «Зима, день 2».
pub fn date_text(date: Date) -> String {
    let season = match date.season {
        Season::Spring => "Весна",
        Season::Summer => "Лето",
        Season::Autumn => "Осень",
        Season::Winter => "Зима",
    };
    format!("{season}, день {}", date.day)
}

/// «Зима, день 2, 14:30».
pub fn moment_text(moment: Moment) -> String {
    let minutes = (moment.hours * 60.0) as u32;
    let (hours, minutes) = (minutes / 60, minutes % 60);
    format!("{}, {hours:02}:{minutes:02}", date_text(moment.date))
}

pub fn weather_name(conditions: Conditions) -> &'static str {
    match conditions {
        Conditions::Clear => "ясно",
        Conditions::Overcast => "пасмурно",
        Conditions::Rain => "дождь",
        Conditions::Snow => "снег",
        Conditions::Heat => "жара",
        Conditions::Fog => "туман",
    }
}

/// «+5°» или «-12°».
pub fn degrees(value: f32) -> String {
    // Прибавляем ноль: иначе получилось бы «-0°».
    format!("{:+.0}°", value.round() + 0.0)
}

pub fn panel(scene: &Scene) -> Option<Panel> {
    let (name, details) = describe(scene)?;
    let line = |text: String, tone| Line { text, tone };
    let title = line(super::toolbar::capitalized(name), Tone::Title);
    let details = details.into_iter().map(|text| line(text, Tone::Normal));
    Some(Panel {
        anchor: Anchor::BottomLeft(0),
        lines: std::iter::once(title).chain(details).collect(),
        dims_screen: false,
    })
}
