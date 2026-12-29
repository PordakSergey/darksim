"""Модели деревьев: мрачное средневековье с магией.

Запуск (путь к Blender записан в AGENTS.md):
    blender --background --factory-startup --python assets/blender/trees.py
    ... --python assets/blender/trees.py -- --preview <папка>   # ещё и картинка
"""

import math
import sys
from pathlib import Path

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


run("trees", [spruce, dead_tree, cursed_tree])
