"""Поселенец. Состоит из жёстких частей, которые двигает игра.

Запуск (путь к Blender записан в AGENTS.md):
    blender --background --factory-startup --python assets/blender/settlers.py
    ... --python assets/blender/settlers.py -- --preview <папка>   # ещё и картинка

- settler_body: туловище с головой, начало координат на земле между ступнями;
- settler_cloak: накидка с капюшоном поверх туловища, цвет задаёт игра;
- settler_arm: рука, начало координат в плече, висит вниз;
- settler_leg: нога, начало координат в бедре, висит вниз;
- settler_hammer: молоток, устроен так же, как топор;
- settler_pickaxe: кирка, тоже как топор;
- settler_hoe: мотыга, тоже как топор;
- settler_axe: топор, начало координат там, где его держит рука. Рукоять
  продолжает руку вниз, лезвие смотрит назад (+Y): туда идёт удар, когда рука
  опускается сверху вперёд.

Где плечо и бедро у туловища, записано и в src/world/settlers/body.rs.
Лицо смотрит в -Y (в игре +Z).
"""

import math
import sys
from pathlib import Path

import bmesh
import bpy
from mathutils import Matrix, Vector

# Blender не ищет модули рядом со скриптом, подсказываем ему папку.
sys.path.insert(0, str(Path(__file__).resolve().parent))
sys.dont_write_bytecode = True
from common import Builder, run  # noqa: E402

HIP = Vector((0.062, 0.0, 0.36))
SHOULDER = Vector((0.150, 0.005, 0.625))


class BodyBuilder(Builder):
    def rings(self, levels, sides, material, squash=0.78):
        """Тело вращения из колец (высота, радиус, сдвиг вперёд), сплюснутое спереди."""
        loops = []
        for z, radius, forward in levels:
            loops.append([
                self.bm.verts.new((radius * math.cos(math.tau * (k + 0.5) / sides),
                                   radius * squash * math.sin(math.tau * (k + 0.5) / sides) - forward,
                                   z))
                for k in range(sides)
            ])
        for low, high in zip(loops, loops[1:]):
            for k in range(sides):
                n = (k + 1) % sides
                self.face((low[k], low[n], high[n], high[k]), material)
        self.face(list(reversed(loops[0])), material)
        self.face(loops[-1], material)


def settler_body():
    b = BodyBuilder("settler_body", 41)
    # Рубаха с подолом до колен.
    b.rings([(0.25, 0.150, 0), (0.40, 0.118, 0), (0.46, 0.112, 0)], 8, "cloth")
    b.rings([(0.46, 0.112, 0), (0.60, 0.142, 0), (0.67, 0.112, 0)], 8, "cloth")
    # Ремень с пряжкой и сумкой.
    b.rings([(0.435, 0.124, 0), (0.475, 0.122, 0)], 8, "leather")
    b.box((0, -0.098, 0.455), (0.045, 0.02, 0.045), "iron")
    b.box((0.115, 0.02, 0.40), (0.05, 0.09, 0.09), "leather", Matrix.Rotation(0.15, 3, "Y"), 0.004)
    # Лицо в тёмном провале капюшона.
    b.box((0, -0.086, 0.785), (0.118, 0.06, 0.138), "shade", None, 0.004)
    b.box((0, -0.098, 0.774), (0.094, 0.05, 0.108), "skin", None, 0.005)
    b.box((0, -0.126, 0.772), (0.024, 0.026, 0.038), "skin", None, 0.003)
    for side in (-1, 1):
        b.box((side * 0.026, -0.123, 0.797), (0.016, 0.008, 0.016), "shade")
    # Борода.
    b.box((0, -0.112, 0.722), (0.088, 0.045, 0.066), "bark", None, 0.008)
    return b.finish()


def settler_cloak():
    b = BodyBuilder("settler_cloak", 41)
    b.rings([(0.565, 0.185, 0), (0.635, 0.160, 0), (0.70, 0.075, 0)], 8, "cloak", 0.80)
    b.rings([(0.68, 0.060, 0.005), (0.73, 0.112, 0.010), (0.82, 0.122, 0.010),
             (0.90, 0.090, -0.005), (0.965, 0.022, -0.045)], 8, "cloak", 0.95)
    return b.finish()


def settler_arm():
    b = BodyBuilder("settler_arm", 6)
    b.tube([Vector((0, 0, 0.02)), Vector((0.012, 0, -0.13)), Vector((0.010, -0.012, -0.235)),
            Vector((0.010, -0.014, -0.25))], [0.044, 0.040, 0.034], 6, "cloth")
    b.box((0.010, -0.014, -0.265), (0.045, 0.050, 0.062), "skin", None, 0.004)
    return b.finish()


def settler_leg():
    b = BodyBuilder("settler_leg", 9)
    b.tube([Vector((0, 0, 0.02)), Vector((0, 0, -0.17)), Vector((0, 0, -0.26)), Vector((0, 0, -0.27))],
           [0.054, 0.048, 0.044], 6, "cloth_dark")
    # Сапог: голенище и ступня.
    b.box((0, 0, -0.245), (0.098, 0.100, 0.14), "leather", None, 0.004)
    b.box((0, -0.028, -0.332), (0.092, 0.160, 0.056), "leather", None, 0.004)
    return b.finish()


def settler_axe():
    b = BodyBuilder("settler_axe", 2)
    b.beam((0, 0, 0.08), (0, 0.012, -0.30), 0.026, "timber")
    # Обух и клин лезвия.
    b.box((0, 0.005, -0.265), (0.036, 0.060, 0.060), "iron", None, 0.002)
    edge = [Vector((0, 0.125, -0.335)), Vector((0, 0.135, -0.200))]
    back = [Vector((side * 0.014, 0.030, z)) for z in (-0.295, -0.235) for side in (-1, 1)]
    v = [b.bm.verts.new(p) for p in (*back, *edge)]
    for face in ((0, 4, 5, 2), (1, 3, 5, 4), (0, 1, 4), (2, 5, 3), (0, 2, 3, 1)):
        b.face(tuple(v[i] for i in face), "steel")
    b.bm.faces.ensure_lookup_table()
    bmesh.ops.recalc_face_normals(b.bm, faces=b.bm.faces[-5:])
    return b.finish()


def settler_hammer():
    """Молоток: держится так же, как топор."""
    b = BodyBuilder("settler_hammer", 3)
    b.beam((0, 0, 0.06), (0, 0.004, -0.215), 0.024, "timber")
    b.box((0, 0.012, -0.215), (0.050, 0.125, 0.052), "iron", None, 0.002)
    return b.finish()


def settler_pickaxe():
    """Кирка: два острых клюва вдоль направления удара."""
    b = BodyBuilder("settler_pickaxe", 4)
    b.beam((0, 0, 0.08), (0, 0.010, -0.30), 0.026, "timber")
    b.box((0, 0.010, -0.275), (0.040, 0.060, 0.048), "iron", None, 0.002)
    for side in (-1, 1):
        b.tube([Vector((0, 0.010 + side * 0.02, -0.277)), Vector((0, 0.010 + side * 0.10, -0.268)),
                Vector((0, 0.010 + side * 0.185, -0.232))], [0.022, 0.017], 4, "steel")
    return b.finish()


def settler_hoe():
    """Мотыга: длинная рукоять и широкое лезвие вдоль удара."""
    b = BodyBuilder("settler_hoe", 5)
    b.beam((0, 0, 0.12), (0, 0.010, -0.34), 0.024, "timber")
    b.box((0, 0.012, -0.325), (0.036, 0.050, 0.040), "iron", None, 0.002)
    b.box((0, 0.085, -0.345), (0.105, 0.115, 0.016), "steel", Matrix.Rotation(-0.35, 3, "X"), 0.002)
    return b.finish()


def settler_rod():
    """Удочка: в опущенной руке смотрит вперёд, а в вытянутой вверх.

    Где её конец, записано в игре: `ROD_TIP` в `src/world/settlers/body.rs`.
    """
    b = BodyBuilder("settler_rod", 6)
    way = Vector((0, -0.8095, -0.58))
    b.beam(way * -0.10, way * 0.20, 0.026, "timber")
    b.tube([way * 0.15, way * 0.60, way * 1.02, way * 1.05], [0.018, 0.015, 0.011], 4, "log_bark")
    return b.finish()


def fishing_float():
    """Поплавок: красный верх, светлый низ, середина на уровне воды."""
    b = BodyBuilder("fishing_float", 7)
    b.rings([(-0.045, 0.012, 0), (-0.015, 0.036, 0), (0.010, 0.038, 0)], 6, "fish_belly", 1.0)
    b.rings([(0.010, 0.038, 0), (0.035, 0.028, 0), (0.050, 0.008, 0), (0.090, 0.006, 0)], 6,
            "float_red", 1.0)
    return b.finish()


def sample():
    """Для картинки: собирает фигуру стоя, на ходу и со спины."""
    scene = bpy.context.scene.collection
    parts = {name: bpy.data.objects[name] for name in ("settler_body", "settler_cloak", "settler_arm", "settler_leg", "settler_axe", "settler_hammer", "settler_pickaxe", "settler_hoe", "settler_rod", "fishing_float")}
    for x, turn, swing in ((-0.75, 0.0, 0.0), (0.0, 0.6, 0.55), (0.75, 3.6, -0.4)):
        base = Matrix.Translation((x, -4.0, 2.32)) @ Matrix.Rotation(turn, 4, "Z")
        pieces = [("settler_body", Matrix.Identity(4)), ("settler_cloak", Matrix.Identity(4))]
        if swing:
            hand = Matrix.Translation(SHOULDER) @ Matrix.Rotation(-swing, 4, "X")
            pieces.append(("settler_axe", hand @ Matrix.Translation((0.01, -0.014, -0.265))))
        for side in (-1, 1):
            mirror = Matrix.Scale(side, 4, (1, 0, 0))
            for name, joint, angle in (("settler_arm", SHOULDER, -side * swing),
                                       ("settler_leg", HIP, side * swing)):
                place = Matrix.Translation((joint.x * side, joint.y, joint.z))
                pieces.append((name, place @ Matrix.Rotation(angle, 4, "X") @ mirror))
        for name, local in pieces:
            copy = parts[name].copy()
            copy.matrix_world = base @ local
            scene.objects.link(copy)
    for part in parts.values():
        part.hide_render = True


run("settlers", [settler_body, settler_cloak, settler_arm, settler_leg, settler_axe, settler_hammer, settler_pickaxe, settler_hoe, settler_rod, fishing_float], sample)
