//! Данные, общие для всего кадра: камера, солнце или луна, туман, магические огни.

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};

use super::{
    culling::{Frustum, View},
    shadow::{ShadowPush, sun_matrix},
};
use crate::world::{Camera, Light, Scene, Sky};

/// Сколько огней помещается в буфер. Совпадает с `globals.glsl`.
pub const MAX_LIGHTS: usize = 128;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GpuLight {
    /// Место и радиус.
    position: [f32; 4],
    color: [f32; 4],
}

/// Совпадает с `Globals` в `shaders/globals.glsl`.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Globals {
    view_proj: [[f32; 4]; 4],
    sun_view_proj: [[f32; 4]; 4],
    fog_color: [f32; 4],
    /// Направление на солнце или луну и размер пикселя карты теней.
    to_sun: [f32; 4],
    sun_color: [f32; 4],
    /// Свет неба. Четвёртое число: насколько горят окна.
    ambient: [f32; 4],
    /// Направление, сила и фаза ветра (см. `shaders/wind.glsl`).
    wind: [f32; 4],
    /// Место камеры и время, по которому бегут волны.
    camera: [f32; 4],
    /// Сколько лежит снега, а потом листва: сколько её, насколько пожелтела и
    /// насколько молодая. Всё от 0 до 1.
    weather: [f32; 4],
    /// Насколько сильно идёт дождь, мокра земля и выгорела трава. От 0 до 1.
    /// Четвёртое число: как далеко отъезжает камера, по нему считается туман.
    climate: [f32; 4],
    /// Туман у земли, дымка вдали, сплошной ли туман, тени облаков
    /// (см. `shaders/air.glsl`).
    air: [f32; 4],
    /// Кольцо вокруг выбранного: середина и радиус, 0 если его нет.
    selection: [f32; 4],
    /// Используется только первое число: шейдер ждёт данные кусками по 16 байт.
    light_count: [u32; 4],
    lights: [GpuLight; MAX_LIGHTS],
}

impl Globals {
    /// `shadow_size`: сторона карты теней в пикселях.
    pub fn new(scene: &Scene, camera: &Camera, aspect: f32, shadow_size: u32) -> Self {
        let sky = Sky::at(scene.time).in_weather(scene.weather.clouds, scene.weather.heat);
        let wind = scene.wind;
        let leaves = scene.leaves();
        let air = scene.air();
        let direction = wind.direction();
        let (sun_view_proj, texel) = sun_matrix(
            sky.to_light,
            camera.target(),
            camera.distance(),
            shadow_size,
            scene.map.length(),
        );

        let mut lights = [GpuLight::zeroed(); MAX_LIGHTS];
        let nearest = nearest_lights(scene, camera);
        for (slot, light) in lights.iter_mut().zip(&nearest) {
            slot.position = light.position.extend(light.radius).to_array();
            slot.color = light.color.extend(0.0).to_array();
        }

        Self {
            view_proj: camera.view_projection(aspect).to_cols_array_2d(),
            sun_view_proj: sun_view_proj.to_cols_array_2d(),
            fog_color: sky.color.extend(1.0).to_array(),
            to_sun: sky.to_light.extend(texel).to_array(),
            sun_color: sky.light.extend(0.0).to_array(),
            ambient: sky.ambient.extend(sky.lamps).to_array(),
            wind: [direction.x, direction.y, wind.strength(), wind.phase()],
            camera: camera.position().extend(wind.seconds()).to_array(),
            weather: [scene.snow.cover, leaves.amount, leaves.autumn, leaves.young],
            climate: [
                scene.weather.rain,
                scene.weather.wet,
                scene.weather.dry,
                Camera::max_distance(scene.map.length()),
            ],
            air: [air.mist, air.haze, air.even, air.cloud_shadows],
            selection: scene
                .selection_ring()
                .map_or([0.0; 4], |ring| ring.center.extend(ring.radius).to_array()),
            light_count: [nearest.len() as u32, 0, 0, 0],
            lights,
        }
    }

    /// Без тумана у земли: игрок может выключить его в настройках.
    pub fn without_mist(mut self) -> Self {
        self.air[0] = 0.0;
        self
    }

    /// Те же данные для зеркальной камеры: мир перевёрнут относительно воды.
    pub fn mirrored(&self) -> Self {
        let mirror = Mat4::from_scale(Vec3::new(1.0, -1.0, 1.0));
        Self {
            view_proj: (Mat4::from_cols_array_2d(&self.view_proj) * mirror).to_cols_array_2d(),
            ..*self
        }
    }

    /// Три взгляда на мир: карта теней, отражение и экран.
    pub fn views(&self) -> [View; 3] {
        let frustum = |matrix: &[[f32; 4]; 4]| Frustum::new(Mat4::from_cols_array_2d(matrix));
        let mirror = self.mirrored().view_proj;
        let [x, y, z, _] = self.to_sun;
        let shadows = View::Sun {
            map: frustum(&self.sun_view_proj),
            eyes: [frustum(&self.view_proj), frustum(&mirror)],
            to_sun: Vec3::new(x, y, z),
        };
        [
            shadows,
            View::Camera(frustum(&mirror)),
            View::Camera(frustum(&self.view_proj)),
        ]
    }

    /// Небо в отражении. Над головой оно светлее, чем у горизонта, а вода
    /// отражает как раз верх.
    pub fn reflected_sky_color(&self) -> [f32; 4] {
        self.fog_color.map(|channel| channel * 1.7)
    }

    /// Цвет неба, он же цвет тумана.
    pub fn sky_color(&self) -> [f32; 4] {
        self.fog_color
    }

    pub fn light_count(&self) -> u32 {
        self.light_count[0]
    }

    /// То, что нужно карте теней.
    pub fn shadow_push(&self) -> ShadowPush {
        ShadowPush {
            sun_view_proj: self.sun_view_proj,
            wind: self.wind,
            weather: self.weather,
        }
    }
}

/// Если огней больше, чем помещается, берём ближайшие к центру экрана.
fn nearest_lights(scene: &Scene, camera: &Camera) -> Vec<Light> {
    let mut lights: Vec<Light> = scene.lights().collect();
    if lights.len() > MAX_LIGHTS {
        let distance = |light: &Light| light.position.distance_squared(camera.target());
        lights.sort_by(|a, b| distance(a).total_cmp(&distance(b)));
        lights.truncate(MAX_LIGHTS);
    }
    lights
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Точка на воде видна в одном и том же месте и напрямую, и в зеркале,
    /// а точка над водой в зеркале там, где была бы её копия под водой.
    #[test]
    fn mirror_keeps_the_water_level_in_place() {
        let globals = Globals::new(
            &Scene::generate(1, Default::default(), Default::default()),
            &Camera::new(),
            1.5,
            4096,
        );
        let [direct, mirror] =
            [globals, globals.mirrored()].map(|g| Mat4::from_cols_array_2d(&g.view_proj));
        let on_water = Vec3::new(3.0, 0.0, -4.0);
        let difference = direct.project_point3(on_water) - mirror.project_point3(on_water);
        assert!(difference.length() < 1e-5);
        let (above, below) = (Vec3::new(3.0, 2.0, -4.0), Vec3::new(3.0, -2.0, -4.0));
        let difference = direct.project_point3(below) - mirror.project_point3(above);
        assert!(difference.length() < 1e-5);
    }

    #[test]
    fn cursed_trees_become_lights() {
        let globals = Globals::new(
            &Scene::generate(1, Default::default(), Default::default()),
            &Camera::new(),
            1.0,
            4096,
        );
        let count = globals.light_count[0] as usize;
        assert!((1..=MAX_LIGHTS).contains(&count));
        assert!(globals.lights[..count].iter().all(|l| l.position[3] > 0.0));
        assert!(globals.lights[count..].iter().all(|l| l.position[3] == 0.0));
    }
}
