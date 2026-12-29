//! Что рисовать: превращает `Scene` в списки для видеокарты.
//! Мир рисуется трижды: в карту теней, в отражение и на экран. Для каждого раза
//! свой список, в нём только то, что оттуда видно (см. `culling.rs`).

use std::{mem::offset_of, ops::Range};

use ash::vk;
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};

use super::{
    culling::{Sphere, View},
    grass::Grass,
    mesh::{GpuMesh, Vertex},
    roof::Roofs,
    stats::Counts,
    terrain::Terrain,
    text::Glyph,
};
use crate::world::{Camera, Mark, MeshKind, Object, Scene};

/// Данные одного объекта. Порядок полей совпадает с `scene.vert`.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Instance {
    pub model: [[f32; 4]; 4],
    /// RGB умножается на цвет модели. Четвёртое число: 1, если окно горит.
    pub tint: [f32; 4],
    /// Цвет выделения и его сила от 0 до 1.
    pub overlay: [f32; 4],
    /// Насколько гнётся на ветру.
    pub flexibility: f32,
    /// Что это за поверхность, см. `Surface`.
    pub surface: f32,
}

/// Особые поверхности, которые шейдер рисует по-своему.
#[derive(Clone, Copy)]
pub enum Surface {
    Object = 0,
    /// Земля и скалы: зернистые вблизи.
    Ground = 1,
    /// Трава: исчезает вдали.
    Grass = 2,
    /// Призрак: рисуется через пиксель и не отбрасывает тени.
    Ghost = 3,
    /// Стоит под открытым небом, и на него ложится снег.
    Outdoor = 4,
    /// Крыша: рисунок черепицы, может растворяться.
    Roof = 5,
}

impl Instance {
    /// Неподвижная поверхность одного цвета.
    pub fn solid(model: Mat4, tint: Vec3, surface: Surface) -> Self {
        Self {
            model: model.to_cols_array_2d(),
            tint: tint.extend(0.0).to_array(),
            overlay: overlay(Mark::None),
            flexibility: 0.0,
            surface: surface as u8 as f32,
        }
    }

    pub fn new(object: &Object, mark: Mark) -> Self {
        let is_ghost = matches!(
            mark,
            Mark::Blueprint | Mark::Stock | Mark::Field | Mark::Fish
        );
        let surface = if is_ghost {
            Surface::Ghost
        } else if object.mesh.gathers_snow() {
            Surface::Outdoor
        } else {
            Surface::Object
        };
        Self {
            tint: object.color.extend(f32::from(object.lit)).to_array(),
            overlay: overlay(mark),
            // По отрицательной гибкости карта теней узнаёт призрака.
            flexibility: if is_ghost {
                -1.0
            } else {
                object.mesh.flexibility()
            },
            ..Self::solid(object.transform, object.color, surface)
        }
    }
}

fn overlay(mark: Mark) -> [f32; 4] {
    match mark {
        Mark::None => [0.0; 4],
        Mark::Selected => [0.85, 0.50, 0.12, 0.45],
        Mark::Allowed => [0.16, 0.60, 0.22, 0.60],
        Mark::Forbidden => [0.75, 0.08, 0.05, 0.70],
        Mark::Work => [0.62, 0.26, 0.08, 0.36],
        Mark::Blueprint => [0.26, 0.34, 0.40, 0.62],
        Mark::Stock => [0.30, 0.25, 0.15, 0.80],
        Mark::Field => [0.17, 0.085, 0.045, 0.85],
        Mark::Fish => [0.10, 0.20, 0.22, 0.80],
    }
}

/// Какие данные вершин и объектов нужны шейдеру.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum VertexInput {
    /// Никаких: полноэкранный треугольник.
    None,
    /// Только то, от чего зависит положение: для карты теней.
    Position,
    Full,
    /// Буквы: только данные на каждую букву, без вершин.
    Glyphs,
}

impl VertexInput {
    pub fn bindings(self) -> Vec<vk::VertexInputBindingDescription> {
        match self {
            Self::None => return Vec::new(),
            Self::Glyphs => {
                return vec![
                    vk::VertexInputBindingDescription::default()
                        .binding(0)
                        .stride(size_of::<Glyph>() as u32)
                        .input_rate(vk::VertexInputRate::INSTANCE),
                ];
            }
            Self::Position | Self::Full => {}
        }
        // Два входных буфера: 0 листается по вершинам, 1 по объектам (инстансам).
        vec![
            vk::VertexInputBindingDescription::default()
                .binding(0)
                .stride(size_of::<Vertex>() as u32)
                .input_rate(vk::VertexInputRate::VERTEX),
            vk::VertexInputBindingDescription::default()
                .binding(1)
                .stride(size_of::<Instance>() as u32)
                .input_rate(vk::VertexInputRate::INSTANCE),
        ]
    }

    pub fn attributes(self) -> Vec<vk::VertexInputAttributeDescription> {
        let attribute = |location, binding, format, offset: usize| {
            vk::VertexInputAttributeDescription::default()
                .location(location)
                .binding(binding)
                .format(format)
                .offset(offset as u32)
        };
        let vec3 = vk::Format::R32G32B32_SFLOAT;
        let vec4 = vk::Format::R32G32B32A32_SFLOAT;
        let model = offset_of!(Instance, model);
        let position = [
            attribute(0, 0, vec3, offset_of!(Vertex, position)),
            // Матрица передаётся четырьмя столбцами по 16 байт.
            attribute(3, 1, vec4, model),
            attribute(4, 1, vec4, model + 16),
            attribute(5, 1, vec4, model + 32),
            attribute(6, 1, vec4, model + 48),
            attribute(
                9,
                1,
                vk::Format::R32_SFLOAT,
                offset_of!(Instance, flexibility),
            ),
            // Нужно и теням: по нему вырезаются листья.
            attribute(11, 0, vec3, offset_of!(Vertex, leaf)),
        ];
        let rest = [
            attribute(1, 0, vec3, offset_of!(Vertex, normal)),
            attribute(2, 0, vec4, offset_of!(Vertex, color)),
            attribute(7, 1, vec4, offset_of!(Instance, tint)),
            attribute(8, 1, vec4, offset_of!(Instance, overlay)),
            attribute(10, 1, vk::Format::R32_SFLOAT, offset_of!(Instance, surface)),
        ];
        match self {
            Self::None => Vec::new(),
            Self::Position => position.to_vec(),
            Self::Full => [&position[..], &rest[..]].concat(),
            Self::Glyphs => vec![
                attribute(0, 0, vec4, offset_of!(Glyph, rect)),
                attribute(1, 0, vec4, offset_of!(Glyph, uv)),
                attribute(2, 0, vec4, offset_of!(Glyph, color)),
            ],
        }
    }
}

/// «Нарисовать `count` копий меша, начиная с объекта `first`».
pub struct DrawCall {
    mesh: MeshKind,
    first: u32,
    count: u32,
}

/// Что рисовать с одного взгляда на мир.
pub struct DrawList {
    pub view: View,
    calls: Vec<DrawCall>,
}

/// Группирует объекты по мешам: все ели рисуются одной командой,
/// сколько бы их ни было. Это и есть инстансинг.
///
/// Для каждого из `views` получается свой список, а данные объектов лежат в
/// общем буфере друг за другом.
pub fn collect_instances<const N: usize>(
    scene: &Scene,
    camera: &Camera,
    meshes: &[GpuMesh],
    views: [View; N],
) -> (Vec<Instance>, [DrawList; N]) {
    let mut visible = scene.visible();
    let flakes = scene.snowflakes(camera.target(), camera.position());
    visible.extend(flakes.into_iter().map(|flake| (flake, Mark::None)));
    let mut by_mesh: Vec<Vec<_>> = MeshKind::ALL.iter().map(|_| Vec::new()).collect();
    for (object, mark) in &visible {
        let number = object.mesh as usize;
        by_mesh[number].push((bounds(object, meshes[number].bounds), object, *mark));
    }
    let mut instances = Vec::new();
    let lists = views.map(|view| {
        let mut calls = Vec::new();
        for (mesh, objects) in MeshKind::ALL.into_iter().zip(&by_mesh) {
            let first = instances.len() as u32;
            let seen = objects.iter().filter(|(bounds, ..)| view.sees(*bounds));
            instances.extend(seen.map(|(_, object, mark)| Instance::new(object, *mark)));
            let count = instances.len() as u32 - first;
            if count > 0 {
                calls.push(DrawCall { mesh, first, count });
            }
        }
        DrawList { view, calls }
    });
    (instances, lists)
}

/// Шар вокруг объекта вместе с тем, куда его отклоняет ветер.
fn bounds(object: &Object, mesh: Sphere) -> Sphere {
    let sphere = mesh.moved(object.transform);
    let height = 2.0 * sphere.radius;
    // С запасом повторяет `shaders/wind.glsl`: чем выше, тем сильнее изгиб.
    let sway = object.mesh.flexibility() * (0.11 * height * height + 0.07 * height);
    Sphere {
        radius: sphere.radius + sway,
        ..sphere
    }
}

/// Всё, что нужно нарисовать за один проход.
pub struct Geometry<'a> {
    pub meshes: &'a [GpuMesh],
    pub terrain: Option<&'a Terrain>,
    pub grass: Option<&'a Grass>,
    pub roofs: &'a Roofs,
    /// С какого места в `instances` начинаются данные крыш.
    pub first_roof: u32,
    pub instances: vk::Buffer,
    pub list: &'a DrawList,
    /// Где камера: вдали от неё травы нет.
    pub eye: Vec3,
    /// Рисовать половину карточек с листьями.
    pub sparse_foliage: bool,
}

impl Geometry<'_> {
    pub fn draw(&self, device: &ash::Device, cmd: vk::CommandBuffer) {
        self.draw_terrain(device, cmd);
        self.draw_roofs(device, cmd);
        self.draw_objects(device, cmd, |_, _| true);
    }

    /// Трава рисуется только в основном проходе. Её тени и отражения почти не
    /// видны, а стоили бы дорого: пучков десятки тысяч.
    pub fn draw_grass(&self, device: &ash::Device, cmd: vk::CommandBuffer) {
        for (kind, instances, numbers) in self.visible_grass() {
            let mesh = &self.meshes[kind as usize];
            self.draw_mesh(device, cmd, mesh, instances, numbers);
        }
    }

    fn visible_grass(&self) -> impl Iterator<Item = (MeshKind, vk::Buffer, Range<u32>)> {
        let grass = self.grass.into_iter();
        grass.flat_map(|grass| grass.visible(&self.list.view, self.eye))
    }

    fn visible_terrain(&self) -> impl Iterator<Item = &GpuMesh> {
        let terrain = self.terrain.into_iter().flat_map(Terrain::meshes);
        terrain.filter(|mesh| self.list.view.sees(mesh.bounds))
    }

    fn visible_roofs(&self) -> impl Iterator<Item = (&GpuMesh, u32)> {
        let roofs = self.roofs.visible();
        roofs.filter(|(mesh, _)| self.list.view.sees(mesh.bounds))
    }

    fn index_count(&self, mesh: &GpuMesh) -> u32 {
        if self.sparse_foliage {
            mesh.sparse_count
        } else {
            mesh.index_count
        }
    }

    /// Сколько всего рисуется за этот проход.
    pub fn counts(&self) -> Counts {
        let mesh = |kind: MeshKind| &self.meshes[kind as usize];
        let terrain = self.visible_terrain().map(|mesh| (mesh, 1));
        let grass = self.visible_grass();
        let grass = grass.map(|(kind, _, numbers)| (mesh(kind), numbers.len() as u32));
        let objects = self
            .list
            .calls
            .iter()
            .map(|call| (mesh(call.mesh), call.count));
        let roofs = self.visible_roofs().map(|(mesh, _)| (mesh, 1));
        let mut counts = Counts::default();
        for (mesh, count) in objects.chain(terrain).chain(grass).chain(roofs) {
            let triangles = self.index_count(mesh) / 3;
            counts.draw_calls += 1;
            counts.instances += count;
            counts.triangles += u64::from(triangles) * u64::from(count);
        }
        counts
    }

    /// То, что отбрасывает тень, кроме листвы. Плоская подсветка клеток не отбрасывает.
    pub fn draw_casters(&self, device: &ash::Device, cmd: vk::CommandBuffer) {
        self.draw_terrain(device, cmd);
        self.draw_roofs(device, cmd);
        self.draw_objects(device, cmd, |kind, mesh| {
            !mesh.is_leafy && !matches!(kind, MeshKind::Plane | MeshKind::Snowflake)
        });
    }

    /// Деревья и кусты с листвой: их тень рисует отдельный шейдер.
    pub fn draw_leafy_casters(&self, device: &ash::Device, cmd: vk::CommandBuffer) {
        self.draw_objects(device, cmd, |_, mesh| mesh.is_leafy);
    }

    fn draw_roofs(&self, device: &ash::Device, cmd: vk::CommandBuffer) {
        for (mesh, number) in self.visible_roofs() {
            let first = self.first_roof + number;
            self.draw_mesh(device, cmd, mesh, self.instances, first..first + 1);
        }
    }

    fn draw_terrain(&self, device: &ash::Device, cmd: vk::CommandBuffer) {
        if let Some(terrain) = self.terrain {
            for mesh in self.visible_terrain() {
                self.draw_mesh(device, cmd, mesh, terrain.instance.handle, 0..1);
            }
        }
    }

    fn draw_objects(
        &self,
        device: &ash::Device,
        cmd: vk::CommandBuffer,
        filter: impl Fn(MeshKind, &GpuMesh) -> bool,
    ) {
        for call in &self.list.calls {
            let mesh = &self.meshes[call.mesh as usize];
            if filter(call.mesh, mesh) {
                let numbers = call.first..call.first + call.count;
                self.draw_mesh(device, cmd, mesh, self.instances, numbers);
            }
        }
    }

    /// `numbers`: какие строки буфера `instances` рисовать.
    fn draw_mesh(
        &self,
        device: &ash::Device,
        cmd: vk::CommandBuffer,
        mesh: &GpuMesh,
        instances: vk::Buffer,
        numbers: Range<u32>,
    ) {
        let (count, first) = (numbers.len() as u32, numbers.start);
        unsafe {
            device.cmd_bind_vertex_buffers(cmd, 0, &[mesh.vertices.handle, instances], &[0, 0]);
            device.cmd_bind_index_buffer(cmd, mesh.indices.handle, 0, vk::IndexType::UINT32);
            device.cmd_draw_indexed(cmd, self.index_count(mesh), count, 0, 0, first);
        }
    }
}
