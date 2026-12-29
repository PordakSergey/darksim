"""Общее для всех моделей: материалы, сборка меша, экспорт.

Договорённости с игрой:
- 1 единица = 1 метр = 1 клетка карты, основание модели в точке (0, 0, 0);
- текстур нет, цвет берётся из материалов, листья вырезает шейдер (foliage.py);
- материал с Emission светится: его яркость не зависит от солнца;
- материал с именем на "lamp_" светится только в темноте, как окна;
- в Blender вверх направлена Z, экспорт сам переводит в Y вверх.
  Перед модели смотрит в -Y: в игре это +Z, то есть к камере.
"""

import math
import random
import sys
from pathlib import Path

import bmesh
import bpy
from mathutils import Matrix, Vector

MODELS = Path(__file__).resolve().parent.parent / "models"

# Цвета RGB в линейном пространстве.
COLORS = {
    # Деревья
    "bark": (0.050, 0.038, 0.032),
    "bark_dead": (0.105, 0.092, 0.082),
    "bark_cursed": (0.040, 0.028, 0.048),
    "needles_dark": (0.016, 0.040, 0.032),
    "needles": (0.026, 0.060, 0.043),
    "needles_top": (0.042, 0.082, 0.056),
    # Сосна: рыжеватая кора, хвоя светлее и суше еловой.
    "bark_pine": (0.098, 0.056, 0.036),
    "pine_dark": (0.026, 0.046, 0.028),
    "pine": (0.044, 0.070, 0.038),
    # Дуб
    "bark_oak": (0.062, 0.052, 0.043),
    "oak_dark": (0.026, 0.036, 0.018),
    "oak": (0.044, 0.056, 0.026),
    "oak_top": (0.066, 0.078, 0.034),
    # Берёза: грязно-белый ствол и жухлая листва.
    "bark_birch": (0.300, 0.290, 0.265),
    "bark_birch_dark": (0.045, 0.040, 0.038),
    "birch_dark": (0.044, 0.048, 0.024),
    "birch": (0.070, 0.072, 0.034),
    "birch_top": (0.100, 0.096, 0.046),
    "wood_raw": (0.180, 0.125, 0.078),
    "crystal": (0.25, 0.08, 0.85),
    "wisp": (0.12, 0.75, 0.85),
    # Трава. Это не цвет, а яркость: сам цвет травинка берёт у земли под собой.
    "blade_root": (0.50, 0.52, 0.46),
    "blade": (0.80, 0.83, 0.70),
    "blade_tip": (0.98, 1.00, 0.78),
    # Растения в воде
    "reed": (0.062, 0.074, 0.034),
    "reed_tip": (0.105, 0.102, 0.052),
    "cattail": (0.066, 0.036, 0.022),
    "lily": (0.028, 0.056, 0.030),
    "lily_light": (0.044, 0.074, 0.036),
    "lily_flower": (0.340, 0.300, 0.310),
    # Здания
    "plaster": (0.150, 0.130, 0.105),
    "timber": (0.042, 0.030, 0.023),
    "stone": (0.085, 0.085, 0.090),
    "stone_dark": (0.055, 0.055, 0.060),
    "stone_light": (0.125, 0.122, 0.125),
    # Каменный пол темнее стен, а колотый камень светлее: иначе куча на полу
    # и пол у стены сливаются.
    "slate": (0.034, 0.038, 0.047),
    "slate_light": (0.046, 0.050, 0.060),
    "mortar": (0.105, 0.098, 0.086),
    "rubble": (0.185, 0.178, 0.165),
    "rubble_light": (0.260, 0.250, 0.230),
    # Руда. Те же цвета, что у `Ore::color` в игре, и вторые тона к ним.
    "coal": (0.012, 0.012, 0.015),
    "coal_light": (0.040, 0.041, 0.048),
    "iron_ore": (0.135, 0.056, 0.038),
    "iron_ore_light": (0.195, 0.090, 0.060),
    "copper_ore": (0.052, 0.130, 0.100),
    "copper_ore_light": (0.080, 0.180, 0.140),
    "silver_ore": (0.310, 0.325, 0.350),
    "silver_ore_light": (0.430, 0.445, 0.475),
    "gold_ore": (0.370, 0.235, 0.062),
    "gold_ore_light": (0.500, 0.340, 0.105),
    "door": (0.075, 0.043, 0.026),
    "planks": (0.092, 0.064, 0.043),
    "planks_dark": (0.070, 0.048, 0.033),
    "iron": (0.030, 0.030, 0.034),
    "steel": (0.130, 0.135, 0.150),
    "log_cut": (0.190, 0.130, 0.080),
    "log_bark": (0.105, 0.076, 0.056),
    # Постель
    "linen": (0.185, 0.165, 0.135),
    "straw": (0.150, 0.115, 0.060),
    "wool": (0.085, 0.040, 0.045),
    "wool_dark": (0.052, 0.030, 0.036),
    # Кусты
    "leaves_dark": (0.022, 0.040, 0.022),
    "leaves": (0.034, 0.058, 0.028),
    "leaves_top": (0.054, 0.080, 0.036),
    "berry": (0.230, 0.022, 0.035),
    # Грядки
    "soil": (0.050, 0.034, 0.024),
    "soil_top": (0.074, 0.050, 0.034),
    "sprout": (0.075, 0.120, 0.045),
    "turnip_leaf": (0.045, 0.085, 0.034),
    "turnip_leaf_top": (0.070, 0.115, 0.045),
    "turnip": (0.330, 0.270, 0.215),
    "turnip_top": (0.200, 0.060, 0.120),
    # Рыба
    "fish": (0.110, 0.130, 0.140),
    "fish_belly": (0.300, 0.300, 0.280),
    "float_red": (0.420, 0.060, 0.035),
    # Люди
    "cloth": (0.115, 0.060, 0.048),
    "cloth_dark": (0.052, 0.058, 0.055),
    # Накидка серая: в свой цвет её красит игра, у каждого поселенца он разный.
    "cloak": (0.060, 0.060, 0.060),
    "leather": (0.062, 0.038, 0.025),
    "skin": (0.340, 0.205, 0.140),
    "shade": (0.012, 0.010, 0.012),
    "lamp_window": (1.00, 0.42, 0.10),
    "flame": (1.00, 0.30, 0.04),
    "flame_core": (1.00, 0.62, 0.18),
}
GLOWING = {"crystal", "wisp", "flame", "flame_core"}


class Builder:
    """Собирает один меш из простых частей с разными материалами."""

    def __init__(self, name, seed):
        self.name = name
        self.rng = random.Random(seed)
        self.bm = bmesh.new()
        self.materials = []

    def material(self, name):
        if name not in self.materials:
            self.materials.append(name)
        return self.materials.index(name)

    def jitter(self, amount):
        return Vector([self.rng.uniform(-amount, amount) for _ in range(3)])

    def face(self, verts, material):
        face = self.bm.faces.new(verts)
        face.material_index = self.material(material)

    def tube(self, points, radii, sides, material):
        """Ветка: труба через точки, сужающаяся по radii. Конец острый."""
        rings = []
        previous, turn = None, None
        for i, (point, radius) in enumerate(zip(points[:-1], radii)):
            before = points[max(i - 1, 0)]
            direction = (points[i + 1] - before).normalized()
            # Каждое кольцо доворачиваем от предыдущего, иначе ветка перекрутится.
            if previous is None:
                turn = direction.to_track_quat("Z", "Y")
            else:
                turn = previous.rotation_difference(direction) @ turn
            previous = direction
            rings.append([
                self.bm.verts.new(point + turn @ Vector((
                    radius * math.cos(math.tau * k / sides),
                    radius * math.sin(math.tau * k / sides),
                    0,
                )))
                for k in range(sides)
            ])
        for low, high in zip(rings, rings[1:]):
            for k in range(sides):
                n = (k + 1) % sides
                self.face((low[k], low[n], high[n], high[k]), material)
        tip = self.bm.verts.new(points[-1])
        for k in range(sides):
            self.face((rings[-1][k], rings[-1][(k + 1) % sides], tip), material)
        self.face(list(reversed(rings[0])), material)

    def crooked_path(self, start, direction, length, steps, bend, lift=0.0):
        """Ломаная линия: каждый шаг немного меняет направление."""
        points, direction = [start.copy()], direction.normalized()
        for _ in range(steps):
            direction = (direction + self.jitter(bend) + Vector((0, 0, lift))).normalized()
            points.append(points[-1] + direction * (length / steps))
        return points

    def box(self, center, size, material, turn=None, wobble=0.0):
        """Брусок. `turn`: поворот, `wobble`: неровность углов."""
        turn = turn or Matrix.Identity(3)
        half = Vector(size) / 2
        v = [
            self.bm.verts.new(Vector(center) + turn @ Vector((x * half.x, y * half.y, z * half.z))
                              + self.jitter(wobble))
            for z in (-1, 1) for y in (-1, 1) for x in (-1, 1)
        ]
        for a, b, c, d in ((0, 2, 3, 1), (4, 5, 7, 6), (0, 1, 5, 4),
                           (2, 6, 7, 3), (0, 4, 6, 2), (1, 3, 7, 5)):
            self.face((v[a], v[b], v[c], v[d]), material)

    def beam(self, start, end, thickness, material, wobble=0.004):
        """Балка между двумя точками."""
        start, end = Vector(start), Vector(end)
        turn = (end - start).to_track_quat("Z", "Y").to_matrix()
        self.box((start + end) / 2, (thickness, thickness, (end - start).length), material,
                 turn, wobble)

    def finish(self):
        mesh = bpy.data.meshes.new(self.name)
        # Сразу делим на треугольники: у неплоских граней нормаль была бы неточной.
        bmesh.ops.triangulate(self.bm, faces=self.bm.faces[:])
        self.bm.normal_update()
        self.bm.to_mesh(mesh)
        self.bm.free()
        for name in self.materials:
            mesh.materials.append(make_material(name))
        obj = bpy.data.objects.new(self.name, mesh)
        bpy.context.scene.collection.objects.link(obj)
        return obj


def make_material(name):
    if name in bpy.data.materials:
        return bpy.data.materials[name]
    material = bpy.data.materials.new(name)
    shader = next(n for n in material.node_tree.nodes if n.type == "BSDF_PRINCIPLED")
    color = (*COLORS[name], 1.0)
    shader.inputs["Base Color"].default_value = color
    shader.inputs["Roughness"].default_value = 1.0
    if name in GLOWING or name.startswith("lamp_"):
        shader.inputs["Emission Color"].default_value = color
        shader.inputs["Emission Strength"].default_value = 1.0
    material.diffuse_color = color
    return material


def export(obj):
    bpy.ops.object.select_all(action="DESELECT")
    obj.select_set(True)
    MODELS.mkdir(parents=True, exist_ok=True)
    bpy.ops.export_scene.gltf(
        filepath=str(MODELS / f"{obj.name}.glb"),
        export_format="GLB",
        use_selection=True,
        export_yup=True,
        # Есть только у листвы: место на карточке.
        export_texcoords=bool(obj.data.uv_layers),
        export_animations=False,
    )
    mesh = obj.data
    mesh.calc_loop_triangles()
    low = [min(v.co[i] for v in mesh.vertices) for i in range(3)]
    high = [max(v.co[i] for v in mesh.vertices) for i in range(3)]
    print(f"MODEL {obj.name}: {len(mesh.loop_triangles)} треугольников, "
          f"от {[round(v, 2) for v in low]} до {[round(v, 2) for v in high]}")


def preview(objects, folder, name):
    """Картинка со всеми моделями, чтобы посмотреть их без запуска игры."""
    scene = bpy.context.scene
    if len(objects) == 1:
        # Одну модель показываем с трёх сторон.
        for angle in (0.6, 3.7):
            copy = objects[0].copy()
            copy.rotation_euler.z = angle
            scene.collection.objects.link(copy)
            objects = [*objects, copy]
    for i, obj in enumerate(objects):
        obj.location.x = (i - (len(objects) - 1) / 2) * 2.3
    bpy.ops.mesh.primitive_plane_add(size=30)
    ground = bpy.data.materials.new("ground")
    ground.diffuse_color = (0.07, 0.08, 0.055, 1)
    bpy.context.object.data.materials.append(ground)
    camera = bpy.data.objects.new("camera", bpy.data.cameras.new("camera"))
    scene.collection.objects.link(camera)
    # Чем больше моделей, тем дальше отходим.
    away = max(1.0, len(objects) / 4)
    camera.location = (0, -7.0 * away, 4.2 * away)
    camera.rotation_euler = (Vector((0, 0, 0.85)) - camera.location).to_track_quat("-Z", "Y").to_euler()
    camera.data.lens = 38
    scene.camera = camera
    scene.render.engine = "BLENDER_WORKBENCH"
    scene.display.shading.light = "STUDIO"
    scene.display.shading.color_type = "MATERIAL"
    scene.display.shading.show_shadows = True
    scene.display.shading.show_cavity = True
    scene.view_settings.exposure = 1.0
    scene.render.resolution_x, scene.render.resolution_y = 1400, 700
    scene.render.filepath = str(Path(folder) / f"{name}.png")
    bpy.ops.render.render(write_still=True)


def run(name, makers, arrange=None):
    """Создаёт и экспортирует модели. С `-- --preview <папка>` рисует картинку.

    `arrange` расставляет модели для картинки по-своему.
    """
    bpy.ops.wm.read_factory_settings(use_empty=True)
    objects = [make() for make in makers]
    for obj in objects:
        export(obj)
    args = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
    if "--preview" in args:
        if arrange:
            arrange()
        preview(objects, args[args.index("--preview") + 1], name)
