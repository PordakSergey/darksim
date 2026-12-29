"""Модели деревьев: мрачное средневековье с магией.

Запуск (путь к Blender записан в AGENTS.md):
    blender --background --factory-startup --python assets/blender/trees.py
    ... --python assets/blender/trees.py -- --preview <папка>   # ещё и картинка
"""

import math
import sys
from pathlib import Path

import bmesh
from mathutils import Matrix, Vector

# Blender не ищет модули рядом со скриптом, подсказываем ему папку.
sys.path.insert(0, str(Path(__file__).resolve().parent))
sys.dont_write_bytecode = True
from common import Builder, run  # noqa: E402


class TreeBuilder(Builder):
    def branch(self, start, direction, length, radius, depth, material, tips):
        """Ветка, которая делится на ветки поменьше."""
        steps = 3 if depth else 2
        points = self.crooked_path(start, direction, length, steps, 0.38, 0.10)
        radii = [radius * (1 - 0.7 * i / steps) for i in range(steps)]
        self.tube(points, radii, 4 if depth else 3, material)
        tips.append(points[-1])
        if depth == 0:
            return
        for i in range(2):
            at = points[1 + i]
            along = (at - points[i]).normalized()
            side = along.orthogonal()
            side.rotate(Matrix.Rotation(self.rng.uniform(0, math.tau), 3, along))
            self.branch(at, along * 0.6 + side * 0.9, length * self.rng.uniform(0.5, 0.7),
                        radius * 0.5, depth - 1, material, tips)

    def roots(self, count, radius, reach, material):
        """Корни, вцепившиеся в землю."""
        for k in range(count):
            angle = math.tau * (k + self.rng.uniform(-0.25, 0.25)) / count
            out = Vector((math.cos(angle), math.sin(angle), 0))
            self.tube(
                [out * radius * 0.3 + Vector((0, 0, 0.20)),
                 out * (radius + reach * 0.35) + Vector((0, 0, 0.06)),
                 out * (radius + reach) + Vector((0, 0, -0.04))],
                [radius * 0.55, radius * 0.40], 4, material)

    def crystal(self, base, direction, length, radius, material):
        """Кристалл: шестигранник с острым концом."""
        direction = direction.normalized()
        self.tube([base, base + direction * length * 0.65, base + direction * length],
                  [radius * 0.8, radius], 5, material)

    def skirt(self, center, radius, height, points, material, tilt):
        """Ярус еловых лап: рваная звезда, провисшая к краям."""
        top = self.bm.verts.new(center + Vector((0, 0, height)))
        under = self.bm.verts.new(center + Vector((0, 0, height * 0.35)))
        rim = []
        turn = self.rng.uniform(0, math.tau)
        for k in range(points * 2):
            angle = turn + math.tau * k / (points * 2)
            is_tip = k % 2 == 0
            r = radius * (self.rng.uniform(0.78, 1.12) if is_tip else self.rng.uniform(0.42, 0.56))
            z = -height * self.rng.uniform(0.15, 0.40) if is_tip else height * 0.12
            offset = Vector((math.cos(angle) * r, math.sin(angle) * r, z))
            offset.rotate(tilt)
            rim.append(self.bm.verts.new(center + offset))
        for k in range(len(rim)):
            n = (k + 1) % len(rim)
            self.face((rim[k], rim[n], top), material)
            self.face((rim[n], rim[k], under), material)


    def clump(self, center, radius, flatness, names):
        """Гранёный ком листвы: снизу тёмный, сверху светлый."""
        dark, middle, top = names
        squash = Matrix.Diagonal((1, 1, flatness, 1))
        turn = Matrix.Rotation(self.rng.uniform(0, math.tau), 4, "Z")
        made = bmesh.ops.create_icosphere(
            self.bm, subdivisions=1, radius=radius,
            matrix=Matrix.Translation(center) @ squash @ turn)
        for vert in made["verts"]:
            vert.co += self.jitter(radius * 0.24)
        for face in {face for vert in made["verts"] for face in vert.link_faces}:
            face.normal_update()
            up = face.normal.z
            face.material_index = self.material(top if up > 0.6 else middle if up > -0.1 else dark)


def spruce():
    """Старая ель: редкие рваные ярусы, внизу голые сухие сучья."""
    b = TreeBuilder("spruce", 11)
    trunk = b.crooked_path(Vector((0, 0, -0.05)), Vector((0.03, 0, 1)), 2.15, 6, 0.045)
    b.tube(trunk, [0.085, 0.072, 0.06, 0.048, 0.035, 0.022], 5, "bark")
    b.roots(4, 0.07, 0.10, "bark")

    for _ in range(5):
        angle, z = b.rng.uniform(0, math.tau), b.rng.uniform(0.28, 0.55)
        out = Vector((math.cos(angle), math.sin(angle), -0.15))
        start = Vector((0, 0, z))
        b.tube([start, start + out * 0.17, start + out * b.rng.uniform(0.27, 0.36)
                + Vector((0, 0, -0.03))], [0.018, 0.011], 3, "bark")

    layers = 7
    for i in range(layers):
        t = i / (layers - 1)
        z = 0.58 + 1.36 * t
        # Точка ствола на этой высоте.
        spot = min(trunk, key=lambda p: abs(p.z - z))
        center = Vector((spot.x, spot.y, z)) + b.jitter(0.025)
        radius = (0.50 * (1 - t) ** 0.85 + 0.10) * b.rng.uniform(0.85, 1.12)
        tilt = Matrix.Rotation(b.rng.uniform(-0.16, 0.16), 3, "X") @ Matrix.Rotation(
            b.rng.uniform(-0.16, 0.16), 3, "Y")
        material = "needles_dark" if i < 2 else "needles_top" if i >= 5 else "needles"
        b.skirt(center, radius, 0.36 - 0.10 * t, 7 if i < 4 else 6, material, tilt)
    return b.finish()


def spruce_tall():
    """Высокая узкая ель: ствол торчит над редкими лапами."""
    b = TreeBuilder("spruce_tall", 31)
    trunk = b.crooked_path(Vector((0, 0, -0.05)), Vector((-0.02, 0.02, 1)), 2.75, 7, 0.04)
    b.tube(trunk, [0.085, 0.075, 0.065, 0.053, 0.042, 0.03, 0.018], 5, "bark")
    b.roots(4, 0.07, 0.12, "bark")
    for _ in range(7):
        angle, z = b.rng.uniform(0, math.tau), b.rng.uniform(0.35, 0.95)
        out = Vector((math.cos(angle), math.sin(angle), -0.25))
        start = Vector((0, 0, z))
        b.tube([start, start + out * 0.14, start + out * b.rng.uniform(0.22, 0.30)],
               [0.016, 0.010], 3, "bark")
    layers = 8
    for i in range(layers):
        t = i / (layers - 1)
        z = 0.95 + 1.56 * t
        spot = min(trunk, key=lambda p: abs(p.z - z))
        center = Vector((spot.x, spot.y, z)) + b.jitter(0.03)
        radius = (0.30 * (1 - t) ** 0.7 + 0.09) * b.rng.uniform(0.78, 1.20)
        tilt = Matrix.Rotation(b.rng.uniform(-0.22, 0.22), 3, "X") @ Matrix.Rotation(
            b.rng.uniform(-0.22, 0.22), 3, "Y")
        material = "needles_dark" if i < 3 else "needles_top" if i >= 6 else "needles"
        b.skirt(center, radius, 0.34 - 0.10 * t, 6 if i < 5 else 5, material, tilt)
    return b.finish()


def spruce_young():
    """Молодая ёлка: пушистая до самой земли."""
    b = TreeBuilder("spruce_young", 43)
    b.tube([Vector((0, 0, -0.05)), Vector((0.01, 0, 0.5)), Vector((0, 0.01, 1.22))],
           [0.045, 0.028], 4, "bark")
    layers = 5
    for i in range(layers):
        t = i / (layers - 1)
        center = Vector((0, 0, 0.20 + 0.76 * t)) + b.jitter(0.015)
        radius = (0.36 * (1 - t) + 0.09) * b.rng.uniform(0.92, 1.10)
        tilt = Matrix.Rotation(b.rng.uniform(-0.10, 0.10), 3, "X")
        material = "needles" if i < 2 else "needles_top"
        b.skirt(center, radius, 0.30 - 0.06 * t, 7 if i < 3 else 5, material, tilt)
    return b.finish()


def pine():
    """Сосна: голый рыжий ствол, хвоя плоскими шапками наверху."""
    b = TreeBuilder("pine", 71)
    trunk = b.crooked_path(Vector((0, 0, -0.05)), Vector((0.10, 0.03, 1)), 2.15, 6, 0.10, 0.03)
    b.tube(trunk, [0.10, 0.085, 0.075, 0.062, 0.048, 0.034], 6, "bark_pine")
    b.roots(4, 0.08, 0.13, "bark_pine")
    # Обломанные сучья на голой части.
    for z_index, angle in ((2, 0.7), (2, 3.6), (3, 5.2)):
        out = Vector((math.cos(angle), math.sin(angle), 0.15))
        b.tube([trunk[z_index], trunk[z_index] + out * 0.12, trunk[z_index] + out * 0.22],
               [0.022, 0.014], 3, "bark_pine")

    def cap(center, radius):
        tilt = Matrix.Rotation(b.rng.uniform(-0.2, 0.2), 3, "X") @ Matrix.Rotation(
            b.rng.uniform(-0.2, 0.2), 3, "Y")
        b.skirt(center - Vector((0, 0, 0.05)), radius, 0.20, 7, "pine_dark", tilt)
        b.skirt(center + Vector((0, 0, 0.06)), radius * 0.72, 0.20, 6, "pine", tilt)

    for index, angle, reach, radius in ((3, 0.3, 0.42, 0.26), (4, 2.4, 0.46, 0.30),
                                        (4, 4.4, 0.40, 0.28), (5, 1.2, 0.30, 0.26),
                                        (5, 5.6, 0.32, 0.25)):
        out = Vector((math.cos(angle), math.sin(angle), 0.45))
        end = trunk[index] + out * reach
        b.tube([trunk[index], trunk[index] + out * reach * 0.5 + Vector((0, 0, -0.03)), end],
               [0.034, 0.022], 4, "bark_pine")
        cap(end, radius)
    cap(trunk[-1], 0.32)
    return b.finish()


def oak():
    """Старый дуб: толстый кривой ствол, тяжёлая раскидистая крона."""
    b = TreeBuilder("oak", 83)
    trunk = b.crooked_path(Vector((0, 0, -0.05)), Vector((-0.08, 0.05, 1)), 0.95, 4, 0.16, 0.10)
    b.tube(trunk + [trunk[-1] + Vector((0.05, 0, 0.35))],
           [0.19, 0.145, 0.130, 0.125, 0.09], 7, "bark_oak")
    b.roots(6, 0.15, 0.22, "bark_oak")
    leaves = ("oak_dark", "oak", "oak_top")
    for k in range(5):
        angle = math.tau * k / 5 + b.rng.uniform(-0.3, 0.3)
        out = Vector((math.cos(angle), math.sin(angle), 0))
        start = trunk[3 if k % 2 else 4]
        bend = start + out * 0.26 + Vector((0, 0, 0.12))
        end = start + out * b.rng.uniform(0.42, 0.52) + Vector((0, 0, b.rng.uniform(0.22, 0.42)))
        b.tube([start, bend, end], [0.065, 0.045], 4, "bark_oak")
        side = Vector((-out.y, out.x, 0))
        for shift in (-0.17, 0.17):
            b.clump(end + side * shift + Vector((0, 0, b.rng.uniform(0.0, 0.14))),
                    b.rng.uniform(0.19, 0.24), 0.75, leaves)
    for spot, radius in (((0.02, 0.02, 1.62), 0.25), ((-0.26, 0.10, 1.48), 0.23),
                         ((0.24, -0.14, 1.46), 0.24), ((0.18, 0.26, 1.44), 0.22),
                         ((-0.12, -0.24, 1.44), 0.23), ((0.0, 0.0, 1.38), 0.26)):
        b.clump(Vector(spot), radius, 0.75, leaves)
    # Одна ветка давно засохла.
    b.tube([trunk[2], trunk[2] + Vector((0.28, -0.20, 0.10)), trunk[2] + Vector((0.46, -0.30, 0.02)),
            trunk[2] + Vector((0.60, -0.34, 0.12))], [0.045, 0.030, 0.018], 4, "bark_dead")
    return b.finish()


def birch():
    """Берёза: тонкий светлый ствол с чёрными пятнами, поникшая листва."""
    b = TreeBuilder("birch", 97)
    trunk = b.crooked_path(Vector((0, 0, -0.05)), Vector((0.07, -0.03, 1)), 2.0, 7, 0.07, 0.02)
    radii = [0.070, 0.060, 0.054, 0.048, 0.040, 0.030, 0.020]
    b.tube(trunk, radii, 5, "bark_birch")
    # Чёрные пятна: короткие кольца чуть шире ствола, но не по всей окружности.
    for i in range(5):
        low, high = trunk[i], trunk[i + 1]
        at = low.lerp(high, b.rng.uniform(0.25, 0.75))
        angle = b.rng.uniform(0, math.tau)
        side = Vector((math.cos(angle), math.sin(angle), 0)) * radii[i] * 0.45
        b.box(at + side, (radii[i] * 1.35, radii[i] * 1.35, b.rng.uniform(0.03, 0.06)),
              "bark_birch_dark", Matrix.Rotation(angle, 3, "Z"), 0.006)
    b.roots(3, 0.055, 0.08, "bark_birch_dark")
    leaves = ("birch_dark", "birch", "birch_top")
    for index, angle, reach in ((3, 0.5, 0.30), (4, 2.6, 0.34), (4, 4.5, 0.30),
                                (5, 1.4, 0.26), (5, 3.6, 0.24), (6, 5.6, 0.18)):
        out = Vector((math.cos(angle), math.sin(angle), 0.55))
        end = trunk[index] + out * reach
        b.tube([trunk[index], trunk[index] + out * reach * 0.6, end], [0.020, 0.013], 3,
               "bark_birch_dark")
        # Листва свисает с ветки двумя прядями.
        b.clump(end + Vector((0, 0, -0.10)), b.rng.uniform(0.12, 0.15), 1.5, leaves)
        b.clump(trunk[index] + out * reach * 0.5 + Vector((0, 0, 0.05)) + b.jitter(0.04),
                b.rng.uniform(0.11, 0.14), 1.2, leaves)
    b.clump(trunk[-1] + Vector((0, 0, -0.04)), 0.13, 1.6, leaves)
    return b.finish()


def broken_tree():
    """Сломанное бурей дерево: расщеплённый ствол, верхушка висит рядом."""
    b = TreeBuilder("broken_tree", 101)
    trunk = b.crooked_path(Vector((0, 0, -0.05)), Vector((0.05, 0.02, 1)), 0.98, 3, 0.08, 0.05)
    b.tube(trunk, [0.15, 0.12, 0.115], 7, "bark_dead")
    b.roots(5, 0.12, 0.22, "bark_dead")
    # Щепки на изломе светлые: там живая древесина.
    top = trunk[2]
    for k in range(6):
        angle = math.tau * k / 6
        out = Vector((math.cos(angle), math.sin(angle), 0)) * 0.085
        height = b.rng.uniform(0.14, 0.42)
        b.tube([top + out - Vector((0, 0, 0.05)), top + out * 1.02 + Vector((0, 0, height * 0.5)),
                top + out * 0.9 + Vector((0, 0, height))], [0.038, 0.026], 4, "wood_raw")
    # Упавшая верхушка держится на щепке и упирается в землю.
    start = top + Vector((0.05, 0, 0.16))
    fallen = [start, start + Vector((0.20, 0.03, -0.17)), start + Vector((0.42, 0.05, -0.50)),
              Vector((0.66, 0.08, -0.02))]
    b.tube(fallen, [0.085, 0.080, 0.055], 6, "bark_dead")
    tips = []
    for at, direction in ((fallen[1], (0.5, 0.7, 0.35)), (fallen[2], (0.3, -0.9, 0.35)),
                          (fallen[1], (0.3, -0.6, 0.7))):
        b.branch(at, Vector(direction), 0.38, 0.032, 1, "bark_dead", tips)
    b.branch(trunk[1], Vector((-0.8, 0.3, 0.6)), 0.42, 0.040, 1, "bark_dead", tips)
    return b.finish()


def dead_tree_tall():
    """Высокий сухостой: раздвоенный ствол, как рогатина."""
    b = TreeBuilder("dead_tree_tall", 113)
    trunk = b.crooked_path(Vector((0, 0, -0.05)), Vector((-0.06, 0, 1)), 0.95, 3, 0.10, 0.08)
    b.tube(trunk + [trunk[-1] + Vector((0, 0, 0.10))], [0.115, 0.095, 0.085, 0.07], 6, "bark_dead")
    b.roots(4, 0.09, 0.18, "bark_dead")
    tips = []
    for direction, length in (((0.42, 0.10, 1.0), 1.20), ((-0.45, -0.12, 1.0), 1.0)):
        path = b.crooked_path(trunk[-1], Vector(direction), length, 4, 0.16, 0.10)
        b.tube(path, [0.066, 0.052, 0.038, 0.022], 5, "bark_dead")
        for at in path[1:4]:
            side = Vector((b.rng.uniform(-1, 1), b.rng.uniform(-1, 1), 0.5))
            b.branch(at, side, b.rng.uniform(0.28, 0.42), 0.026, 1, "bark_dead", tips)
    b.branch(trunk[1], Vector((0.5, -0.8, 0.3)), 0.32, 0.034, 0, "bark_dead", tips)
    return b.finish()


def dead_tree():
    """Мёртвое дерево: кривой ствол и голые ветки, похожие на пальцы."""
    b = TreeBuilder("dead_tree", 23)
    trunk = b.crooked_path(Vector((0, 0, -0.05)), Vector((0.16, 0.05, 1)), 1.05, 4, 0.20, 0.12)
    b.tube(trunk + [trunk[-1] + Vector((-0.08, 0.05, 0.22))],
           [0.125, 0.095, 0.085, 0.07, 0.045], 6, "bark_dead")
    b.roots(5, 0.10, 0.20, "bark_dead")
    tips = []
    for i, (angle, length) in enumerate([(0.4, 0.62), (2.5, 0.72), (4.4, 0.60), (1.5, 0.55), (5.6, 0.50)]):
        start = trunk[2 + i % 3]
        out = Vector((math.cos(angle), math.sin(angle), 0.75))
        b.branch(start, out, length, 0.052, 1 if i > 2 else 2, "bark_dead", tips)
    return b.finish()


def cursed_tree():
    """Проклятое дерево: из корней растут кристаллы, на ветках висят огоньки."""
    b = TreeBuilder("cursed_tree", 57)
    # Ствол закручен спиралью.
    trunk = [Vector((0.13 * math.sin(t * 4.2) * (1 - 0.3 * t), 0.13 * math.cos(t * 4.2) - 0.13,
                     -0.05 + 1.35 * t)) for t in [i / 6 for i in range(7)]]
    b.tube(trunk + [trunk[-1] + Vector((0.05, 0.05, 0.28))],
           [0.19, 0.145, 0.12, 0.105, 0.09, 0.075, 0.05], 6, "bark_cursed")
    b.roots(6, 0.15, 0.28, "bark_cursed")
    tips = []
    for i, angle in enumerate([0.2, 1.5, 2.7, 3.9, 5.2]):
        out = Vector((math.cos(angle), math.sin(angle), 0.55))
        b.branch(trunk[3 + i % 4], out, b.rng.uniform(0.62, 0.80), 0.06, 1 if i % 2 else 2,
                 "bark_cursed", tips)

    for k in range(7):
        angle = math.tau * k / 7 + b.rng.uniform(-0.3, 0.3)
        out = Vector((math.cos(angle), math.sin(angle), 0))
        b.crystal(out * b.rng.uniform(0.24, 0.36) + Vector((0, 0, -0.04)),
                  out * 0.45 + Vector((0, 0, 1)) + b.jitter(0.15),
                  b.rng.uniform(0.22, 0.48), b.rng.uniform(0.040, 0.062), "crystal")
    # Огоньки: восьмигранники под концами веток.
    for tip in tips[::2]:
        size = b.rng.uniform(0.035, 0.055)
        center = tip - Vector((0, 0, 0.10))
        b.tube([center - Vector((0, 0, size * 1.6)), center, center + Vector((0, 0, size * 1.6))],
               [size * 0.05, size], 4, "wisp")
    return b.finish()


run("trees", [spruce, spruce_tall, spruce_young, pine, oak, birch,
              dead_tree, dead_tree_tall, broken_tree, cursed_tree])
