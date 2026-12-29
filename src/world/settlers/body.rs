//! Тело поселенца: где сейчас руки и ноги.

use std::f32::consts::{FRAC_PI_2, TAU};

use glam::{Mat4, Quat, Vec3};

use super::{BLOW_PERIOD, SleepingPlace};
use crate::world::{
    items::Item,
    scene::{MeshKind, Object},
};

/// Суставы, как у модели в `assets/blender/settlers.py`.
const HIP: Vec3 = Vec3::new(0.062, 0.36, 0.0);
const SHOULDER: Vec3 = Vec3::new(0.150, 0.625, -0.005);

/// Сколько метров проходит за полный цикл: шаг левой и шаг правой.
pub const STRIDE: f32 = 0.85;
/// Размах, радианы.
const LEG_SWING: f32 = 0.65;
const ARM_SWING: f32 = 0.50;
/// На сколько подпрыгивает тело на каждом шаге, метры.
const BOUNCE: f32 = 0.025;

pub struct Pose {
    pub position: Vec3,
    /// Куда смотрит: 0 это +Z.
    pub facing: f32,
    /// Сколько всего прошёл. От пройденного, а не от времени: ноги не скользят.
    pub walked: f32,
    /// 0 стоит, 1 идёт.
    pub pace: f32,
    /// Цвет накидки.
    pub cloak: Vec3,
    /// Что в правой руке: топор, молоток или ничего.
    pub tool: Option<MeshKind>,
    /// Что несёт перед собой.
    pub cargo: Option<Item>,
    /// Сколько секунд машет инструментом. `None`, если не машет.
    pub swing: Option<f32>,
    /// Куда заброшена удочка: точка на воде.
    pub water: Option<Vec3>,
    /// Сколько секунд рвёт и ест ягоды.
    pub eating: Option<f32>,
    /// Лежит, а не стоит.
    pub sleep: Option<SleepingPlace>,
}

/// Лежащего на спине поднимаем на половину толщины тела, а ступни сдвигаем
/// к краю клетки: тогда он весь помещается в неё и в кровать.
const LYING: Vec3 = Vec3::new(0.0, 0.125, 0.475);
/// Один раз сорвать ягоду и положить в рот, секунды.
const BITE_PERIOD: f32 = 0.9;

/// Угол рук, когда несёт брёвна, и где перед ним лежит охапка.
const HOLD_ANGLE: f32 = -1.15;
const ARMFUL: Vec3 = Vec3::new(0.0, 0.47, 0.27);
/// Где в руке рукоять инструмента.
const GRIP: Vec3 = Vec3::new(0.010, -0.265, 0.014);

/// Конец удочки, как у модели в `assets/blender/settlers.py`.
const ROD_TIP: Vec3 = Vec3::new(0.0, -0.609, 0.850);
/// Угол руки, когда несёт удочку.
const CARRIED_ROD: f32 = -1.90;
/// Сколько секунд забрасывает.
const CAST_TIME: f32 = 0.9;
/// Толщина лески, метры. Толще настоящей: иначе издали она рассыпалась бы
/// на точки.
const LINE: f32 = 0.014;

pub fn parts(pose: &Pose) -> Vec<Object> {
    let phase = pose.walked / STRIDE * TAU;
    let swing = phase.sin() * pose.pace;
    let bounce = (phase.cos().abs() - 1.0) * BOUNCE * pose.pace;
    let base = Mat4::from_translation(pose.position + Vec3::Y * bounce)
        * Mat4::from_rotation_y(pose.facing);
    let ground = base;
    let base = if pose.sleep.is_some() {
        base * Mat4::from_translation(LYING) * Mat4::from_rotation_x(-FRAC_PI_2)
    } else {
        base
    };

    let limb = |mesh, joint: Vec3, side: f32, angle: f32| {
        let joint = joint * Vec3::new(side, 1.0, 1.0);
        let local = Mat4::from_translation(joint) * Mat4::from_rotation_x(angle);
        part(mesh, base * local)
    };
    // Удар двумя руками сверху или обычная ходьба.
    let (right_arm, left_arm) = match pose.swing {
        Some(time) if pose.water.is_some() => (rod_angle(time), rod_angle(time)),
        // Удочку несёт торчком, иначе она цепляла бы землю.
        None if pose.water.is_some() => (CARRIED_ROD, swing * ARM_SWING),
        Some(time) => (blow_angle(time), blow_angle(time)),
        // Одной рукой тянется к кусту, другой несёт ягоду ко рту, и наоборот.
        None if let Some(time) = pose.eating => {
            let phase = (time / BITE_PERIOD * TAU).sin();
            (-1.55 - 0.65 * phase, -1.55 + 0.65 * phase)
        }
        // Держит охапку перед собой.
        None if pose.cargo.is_some() => (HOLD_ANGLE, HOLD_ANGLE),
        // Руки машут навстречу ногам.
        None => (-swing * ARM_SWING, swing * ARM_SWING),
    };
    let mut parts = vec![
        part(MeshKind::SettlerBody, base),
        limb(MeshKind::SettlerLeg, HIP, 1.0, swing * LEG_SWING),
        limb(MeshKind::SettlerLeg, HIP, -1.0, -swing * LEG_SWING),
        limb(MeshKind::SettlerArm, SHOULDER, 1.0, right_arm),
        limb(MeshKind::SettlerArm, SHOULDER, -1.0, left_arm),
    ];
    parts.push(Object {
        color: pose.cloak,
        ..part(MeshKind::SettlerCloak, base)
    });
    if let Some(item) = pose.cargo {
        // Полная куча в руки не поместится, рисуем уменьшенную.
        let size = match item {
            Item::Logs => 0.55,
            Item::Berries => 0.80,
            Item::Stone | Item::Ore(_) => 0.60,
            Item::Turnips => 0.75,
            Item::Fish => 0.75,
        };
        let local = Mat4::from_translation(ARMFUL) * Mat4::from_scale(Vec3::splat(size));
        parts.push(part(item.mesh(), base * local));
    }
    if pose.sleep.is_some_and(|place| place.is_bed) {
        parts.push(part(MeshKind::Blanket, ground));
    }
    if let Some(tool) = pose.tool {
        let hand = limb(tool, SHOULDER, 1.0, right_arm);
        let hand = Object {
            transform: hand.transform * Mat4::from_translation(GRIP),
            ..hand
        };
        parts.push(hand);
        if let (Some(water), Some(time)) = (pose.water, pose.swing)
            && time > CAST_TIME
        {
            let tip = hand.transform.transform_point3(ROD_TIP);
            parts.extend(line_and_float(tip, water, time - CAST_TIME));
        }
    }
    parts
}

/// Леска от конца удочки и поплавок, который покачивается и порой ныряет.
fn line_and_float(tip: Vec3, water: Vec3, time: f32) -> [Object; 2] {
    let nibble = (time * 0.9).sin().max(0.0).powi(12) * (time * 14.0).sin().abs();
    let float = water + Vec3::Y * (0.008 * (time * 2.1).sin() - 0.045 * nibble);
    let way = tip - float;
    let turn = Quat::from_rotation_arc(Vec3::Y, way.normalize_or(Vec3::Y));
    let size = Vec3::new(LINE, way.length(), LINE);
    let line = Mat4::from_scale_rotation_translation(size, turn, float + way / 2.0);
    [
        Object {
            color: Vec3::splat(0.30),
            ..part(MeshKind::Cube, line)
        },
        part(MeshKind::FishingFloat, Mat4::from_translation(float)),
    ]
}

/// Угол рук с удочкой: замах, заброс, а потом ждёт.
fn rod_angle(time: f32) -> f32 {
    const RAISED: f32 = -2.30;
    let raised = if time < 0.55 * CAST_TIME {
        let lift = time / (0.55 * CAST_TIME);
        lift * lift * (3.0 - 2.0 * lift)
    } else {
        let throw = (time / CAST_TIME - 0.55) / 0.45;
        1.0 - throw.min(1.0).powi(2)
    };
    HOLD_ANGLE + (RAISED - HOLD_ANGLE) * raised + 0.02 * (time * 1.3).sin()
}

/// Угол рук во время удара. 0: опущены, -π: подняты над головой.
fn blow_angle(time: f32) -> f32 {
    const RAISED: f32 = -2.75;
    const STRUCK: f32 = -1.05;
    // Удар приходится ровно на начало периода: тогда же вздрагивает дерево.
    let t = (time % BLOW_PERIOD) / BLOW_PERIOD;
    let raised = if t < 0.15 {
        0.0 // топор застрял в стволе
    } else if t < 0.80 {
        let lift = (t - 0.15) / 0.65;
        lift * lift * (3.0 - 2.0 * lift)
    } else {
        1.0 - ((t - 0.80) / 0.20).powi(2)
    };
    STRUCK + (RAISED - STRUCK) * raised
}

fn part(mesh: MeshKind, transform: Mat4) -> Object {
    Object {
        mesh,
        transform,
        color: Vec3::ONE,
        selectable: false,
        lit: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feet(walked: f32, pace: f32) -> [f32; 2] {
        let parts = parts(&Pose {
            position: Vec3::ZERO,
            facing: 0.0,
            walked,
            pace,
            cloak: Vec3::ONE,
            tool: None,
            cargo: None,
            swing: None,
            water: None,
            eating: None,
            sleep: None,
        });
        [1, 2].map(|i| parts[i].transform.transform_point3(Vec3::NEG_Y * 0.36).z)
    }

    #[test]
    fn legs_alternate_while_walking_and_rest_while_standing() {
        let [left, right] = feet(STRIDE / 4.0, 1.0);
        assert!((left + right).abs() < 1e-5 && left.abs() > 0.1);
        let [later, _] = feet(STRIDE * 0.75, 1.0);
        assert!((left + later).abs() < 1e-5, "через полцикла нога впереди");
        assert!(feet(STRIDE / 4.0, 0.0).iter().all(|z| z.abs() < 1e-5));
    }

    /// Леска тянется ровно от конца удочки до поплавка на воде.
    #[test]
    fn line_joins_the_rod_and_the_float() {
        let water = Vec3::new(0.0, -0.3, 1.1);
        let parts = parts(&Pose {
            position: Vec3::ZERO,
            facing: 0.0,
            walked: 0.0,
            pace: 0.0,
            cloak: Vec3::ONE,
            tool: Some(MeshKind::SettlerRod),
            cargo: None,
            swing: Some(5.0),
            water: Some(water),
            eating: None,
            sleep: None,
        });
        assert_eq!(parts.len(), 9);
        let end = |y| parts[7].transform.transform_point3(Vec3::Y * y);
        let tip = parts[6].transform.transform_point3(ROD_TIP);
        assert!(end(0.5).distance(tip) < 1e-3 && tip.y > 0.7);
        assert!(end(-0.5).distance(water) < 0.06);
        assert!((tip.z - water.z).abs() < 0.3, "леска почти отвесная: {tip}");
    }

    #[test]
    fn axe_comes_down_in_front() {
        // Конец руки: на ударе впереди, на замахе над головой.
        let hand = |time| {
            let parts = parts(&Pose {
                position: Vec3::ZERO,
                facing: 0.0,
                walked: 0.0,
                pace: 0.0,
                cloak: Vec3::ONE,
                tool: Some(MeshKind::SettlerAxe),
                cargo: None,
                swing: Some(time),
                water: None,
                eating: None,
                sleep: None,
            });
            assert_eq!(parts.len(), 7);
            parts[3].transform.transform_point3(Vec3::NEG_Y * 0.3)
        };
        assert!(hand(BLOW_PERIOD).z > 0.2 && hand(BLOW_PERIOD).y < 0.6);
        assert!(hand(BLOW_PERIOD * 0.8).y > 0.85);
    }
}
