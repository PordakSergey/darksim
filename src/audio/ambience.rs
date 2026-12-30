//! Что слышно вокруг: насколько громок каждый фоновый звук в этом месте.

use glam::Vec3;

use super::{Loop, heard_at};
use crate::world::{Camera, MeshKind, Scene, Sky, Structure, map, map::TileKind};

/// Факел потрескивает тише очага.
const TORCH: f32 = 0.35;
/// Точек, в которых проверяем, нет ли рядом моря.
const PROBES: usize = 64;

/// Громкость каждого из `Loop::ALL`, от 0 до 1.
pub fn volumes(scene: &Scene, camera: &Camera) -> [f32; Loop::ALL.len()] {
    let ears = camera.position();
    // 0 у самой земли, 1 с высоты птичьего полёта: там слышен один ветер.
    let height = (camera.distance() / 90.0).min(1.0);
    let temperature = scene.outdoor_temperature();
    let night = Sky::at(scene.time).lamps;
    // Снег глушит всё живое.
    let quiet = (1.0 - 0.8 * scene.snow.cover) * (1.0 - scene.weather.rain);
    // В жару стрекочет и днём.
    let chirping = night.max(0.8 * scene.weather.heat);

    Loop::ALL.map(|sound| match sound {
        Loop::Wind => (0.25 + 0.75 * scene.wind.strength()) * (0.45 + 0.55 * height),
        Loop::Sea => (water_share(scene, camera) * 2.2).min(1.0) * (1.0 - 0.6 * height),
        Loop::River => river(scene, ears),
        Loop::Fire => fire(scene, ears),
        Loop::Magic => {
            let trees = scene.objects.values();
            let magic = trees.filter(|object| object.mesh == MeshKind::CursedTree);
            let places = magic.map(|object| object.transform.w_axis.truncate());
            loudest(places.map(|place| heard_at(ears, place)))
        }
        Loop::Crickets if temperature > 8.0 => chirping * (1.0 - height) * quiet,
        Loop::Birds if temperature > 4.0 => (1.0 - night) * (1.0 - height) * quiet,
        Loop::Crickets | Loop::Birds => 0.0,
        Loop::Rain => scene.weather.rain * (1.0 - 0.5 * height),
    })
}

fn loudest(volumes: impl Iterator<Item = f32>) -> f32 {
    volumes.fold(0.0, f32::max)
}

fn fire(scene: &Scene, ears: Vec3) -> f32 {
    let fires = scene.structures().iter().filter_map(|((x, z), design)| {
        let loud = match design.structure {
            Structure::Hearth if scene.is_burning((x, z)) => 1.0,
            Structure::Torch | Structure::WallTorch => TORCH,
            _ => return None,
        };
        Some(loud * heard_at(ears, map::tile_center(x, z)))
    });
    loudest(fires)
}

fn river(scene: &Scene, ears: Vec3) -> f32 {
    let tiles = scene.map.tiles();
    let river = tiles.filter(|(.., tile)| matches!(tile.kind, TileKind::River | TileKind::Ford));
    loudest(river.map(|(x, z, _)| heard_at(ears, map::tile_center(x as i32, z as i32))))
}

/// Какая часть земли вокруг того, на что смотрит камера, покрыта морем.
/// Озёра тихие.
fn water_share(scene: &Scene, camera: &Camera) -> f32 {
    let radius = (camera.distance() * 0.6).max(8.0);
    let is_water = |number: usize| {
        // Спираль: точки ложатся по кругу равномерно.
        let angle = number as f32 * 2.399_963;
        let away = radius * ((number as f32 + 0.5) / PROBES as f32).sqrt();
        let place = camera.target() + Vec3::new(angle.cos(), 0.0, angle.sin()) * away;
        let tile = map::to_tile_space(place).floor();
        scene.map.waters().is_sea(tile.x as i32, tile.y as i32)
    };
    (0..PROBES).filter(|&number| is_water(number)).count() as f32 / PROBES as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{Area, Plan};

    #[test]
    fn surroundings_are_heard_where_they_are() {
        let mut scene = Scene::generate(1, Default::default(), Default::default());
        let home = scene.settlers[0].place();
        let (x, z) = scene.settlers[0].tile();
        let mut camera = Camera::new();
        camera.look_at(home);
        camera.zoom(20.0, scene.map.length());
        let volume =
            |scene: &Scene, camera: &Camera, sound: Loop| volumes(scene, camera)[sound as usize];
        assert_eq!(volume(&scene, &camera, Loop::Fire), 0.0);
        scene.build_now(Plan::build(Structure::Torch, Area::between((x, z), (x, z))));
        assert!(volume(&scene, &camera, Loop::Fire) > 0.1);
        let birds = volume(&scene, &camera, Loop::Birds);
        assert!(
            birds > 0.3 && volume(&scene, &camera, Loop::Crickets) < 0.05,
            "днём"
        );
        let sea = volume(&scene, &camera, Loop::Sea);

        // Край карты: вокруг одна вода, а огня уже не слышно.
        camera.look_at(map::tile_center(2, 2));
        assert!(volume(&scene, &camera, Loop::Sea) > sea);
        assert_eq!(volume(&scene, &camera, Loop::Fire), 0.0);

        let river = scene.map.tiles().find(|(.., t)| t.kind == TileKind::River);
        let (x, z, _) = river.expect("на карте есть река");
        camera.look_at(map::tile_center(x as i32, z as i32));
        assert!(volume(&scene, &camera, Loop::River) > 0.2);

        scene.snow.cover = 1.0;
        assert!(volume(&scene, &camera, Loop::Birds) < birds);
    }
}
