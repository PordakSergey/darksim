//! Панель выбранного поселенца: чем занят, насколько сыт, бодр и согрет.

use super::activity_name;
use crate::{
    config::Config,
    ui::{Anchor, Line, Panel, Tone},
    world::Settler,
};

/// Сколько делений в шкале.
const SCALE: usize = 10;

pub fn panel(settler: &Settler, config: &Config) -> Panel {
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
    Panel {
        anchor: Anchor::BottomLeft,
        lines: vec![
            Line {
                text: settler.name.clone(),
                tone: Tone::Title,
            },
            normal(activity_name(settler.activity()).to_owned()),
            normal(format!("Сытость  {}{food}", scale(needs.food))),
            normal(format!("Бодрость {}{rest}", scale(needs.rest))),
            normal(format!("Тепло    {}{warmth}", scale(needs.warmth))),
        ],
        dims_screen: false,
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
        let config = Config::default();
        let mut settler = Settler::new("Проба", (0, 0), 0.0);
        let text = |settler: &Settler| {
            let lines = panel(settler, &config).lines;
            lines.into_iter().map(|line| line.text).collect::<String>()
        };
        assert!(!text(&settler).contains("есть"));
        settler.needs.food = 0.2;
        assert!(text(&settler).contains("хочет есть"));
        settler.needs.food = 0.0;
        assert!(text(&settler).contains("голодает"));
    }
}
