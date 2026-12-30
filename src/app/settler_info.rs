//! Панель выбранного поселенца: чем занят, насколько сыт, бодр и согрет,
//! что умеет и какой у него характер.

use super::activity_name;
use crate::{
    ui::{Anchor, Line, Panel, Tone},
    world::{MASTER, Scene, Settler, Skill, Trait},
};

/// Сколько делений в шкале.
const SCALE: usize = 10;

pub fn panel(settler: &Settler, scene: &Scene) -> Panel {
    let config = &scene.config;
    let needs = &settler.needs;
    let food = if needs.is_starving() {
        " голодает"
    } else if needs.is_hungry(config) {
        " хочет есть"
    } else {
        ""
    };
    let rest = if needs.is_exhausted(config) {
        " валится с ног"
    } else {
        ""
    };
    let warmth = if needs.is_freezing() {
        " замерзает"
    } else if needs.is_cold(config) {
        " мёрзнет"
    } else {
        ""
    };
    let normal = |text| Line {
        text,
        tone: Tone::Normal,
    };
    let mut lines = vec![
        Line {
            text: settler.name.clone(),
            tone: Tone::Title,
        },
        normal(activity_name(settler.activity()).to_owned()),
        normal(format!("Сытость  {}{food}", scale(needs.food))),
        normal(format!("Бодрость {}{rest}", scale(needs.rest))),
        normal(format!("Тепло    {}{warmth}", scale(needs.warmth))),
    ];
    let hardship = if scene.is_sweltering(settler.tile()) {
        Some("Жарко: медленнее работает и быстрее устаёт")
    } else if scene.is_soaked(settler.tile()) {
        Some("Мокнет под дождём: быстрее мёрзнет")
    } else {
        None
    };
    lines.extend(hardship.map(|text| normal(text.to_owned())));
    let character = settler.character();
    // По два умения в строке.
    for pair in Skill::ALL.chunks(2) {
        let skill = |&skill: &Skill| {
            let level = character.level(skill);
            let mark = if level == MASTER { " мастер" } else { "" };
            format!("{:<8} {:<9}", skill_name(skill), format!("{level}{mark}"))
        };
        lines.push(normal(pair.iter().map(skill).collect()));
    }
    lines.extend(character.traits.iter().map(|&name| Line {
        text: trait_text(name).to_owned(),
        tone: Tone::Hint,
    }));
    Panel {
        anchor: Anchor::BottomLeft(0),
        lines,
        dims_screen: false,
    }
}

pub fn skill_name(skill: Skill) -> &'static str {
    match skill {
        Skill::Chopping => "Рубка",
        Skill::Mining => "Копание",
        Skill::Building => "Стройка",
        Skill::Farming => "Огород",
    }
}

fn trait_text(name: Trait) -> &'static str {
    match name {
        Trait::HardWorker => "Трудяга: работает быстрее",
        Trait::Lazy => "Лентяй: работает медленнее",
        Trait::Swift => "Быстроногий: быстро ходит",
        Trait::Slow => "Медлительный: ходит не спеша",
        Trait::Glutton => "Обжора: быстро голодает",
        Trait::LightEater => "Малоежка: ест мало",
        Trait::Sleepyhead => "Соня: быстро устаёт",
        Trait::Tireless => "Двужильный: устаёт медленно",
        Trait::Chilly => "Мерзляк: быстро мёрзнет",
        Trait::Hardy => "Закалённый: почти не мёрзнет",
        Trait::Strong => "Силач: носит больше других",
    }
}

/// Шкала и проценты.
fn scale(value: f32) -> String {
    let percent = (value * 100.0).round();
    let full = (value * SCALE as f32).round() as usize;
    let full = full.min(SCALE);
    format!(
        "{}{} {percent:.0}%",
        "■".repeat(full),
        "□".repeat(SCALE - full)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scale_shows_the_share() {
        assert_eq!(scale(0.0), "□□□□□□□□□□ 0%");
        assert_eq!(scale(0.52), "■■■■■□□□□□ 52%");
        assert_eq!(scale(1.0), "■■■■■■■■■■ 100%");
    }

    #[test]
    fn panel_warns_about_hunger() {
        let scene = Scene::generate(1, Default::default(), Default::default());
        let mut settler = Settler::new("Проба", (0, 0), 0.0);
        let text = |settler: &Settler| {
            let lines = panel(settler, &scene).lines;
            lines.into_iter().map(|line| line.text).collect::<String>()
        };
        assert!(!text(&settler).contains("есть"));
        settler.needs.food = 0.2;
        assert!(text(&settler).contains("хочет есть"));
        settler.needs.food = 0.0;
        assert!(text(&settler).contains("голодает"));
    }
}
