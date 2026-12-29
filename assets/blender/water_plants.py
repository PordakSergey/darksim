"""Растения в озёрах и у рек: камыш и кувшинки.

Запуск (путь к Blender записан в AGENTS.md):
    blender --background --factory-startup --python assets/blender/water_plants.py
    ... --python assets/blender/water_plants.py -- --preview <папка>   # ещё и картинка

Рисует их игра вместе с травой, не отсекая изнанку, поэтому листья плоские.
Высота 0 это поверхность воды. Камыш уходит под неё: стебли видны до самого дна.
"""

import math
import sys
from pathlib import Path

from mathutils import Vector

# Blender не ищет модули рядом со скриптом, подсказываем ему папку.
sys.path.insert(0, str(Path(__file__).resolve().parent))
sys.dont_write_bytecode = True
from common import Builder, run  # noqa: E402

UNDER_WATER = -0.30


class PlantBuilder(Builder):
    def leaf(self, root, angle, height, width, bend):
        """Длинный узкий лист, чуть клонится наружу."""
        out = Vector((math.cos(angle), math.sin(angle), 0))
        half = Vector((-out.y, out.x, 0)) * width / 2
        low = root + Vector((0, 0, UNDER_WATER))
        middle = root + out * bend * 0.3 + Vector((0, 0, height * 0.6))
        tip = self.bm.verts.new(root + out * bend + Vector((0, 0, height)))
        a, b, c, d = (self.bm.verts.new(p)
                      for p in (low - half, low + half, middle + half, middle - half))
        self.face((a, b, c, d), "reed")
        self.face((d, c, tip), "reed_tip")

    def cattail(self, root, angle, height, lean):
        """Стебель с бурым початком."""
        out = Vector((math.cos(angle), math.sin(angle), 0)) * lean
        at = lambda up: root + out * (up / height) ** 2 + Vector((0, 0, up))
        self.tube([root + Vector((0, 0, UNDER_WATER)), at(height * 0.5), at(height)],
                  [0.008, 0.007], 3, "reed")
        self.tube([at(height * 0.80), at(height * 0.82), at(height * 0.95), at(height * 0.97)],
                  [0.012, 0.024, 0.022], 4, "cattail")

    def pad(self, center, radius, turn, material):
        """Лист кувшинки: круг с вырезом."""
        middle = self.bm.verts.new(center)
        sides = 8
        ring = [
            self.bm.verts.new(center + Vector((
                math.cos(turn + math.tau * (k + 0.35) / (sides + 0.7)) * radius,
                math.sin(turn + math.tau * (k + 0.35) / (sides + 0.7)) * radius,
                self.rng.uniform(0.0, 0.006),
            )))
            for k in range(sides + 1)
        ]
        for a, b in zip(ring, ring[1:]):
            self.face((middle, a, b), material)

    def flower(self, center):
        for k in range(5):
            angle = math.tau * k / 5
            out = Vector((math.cos(angle), math.sin(angle), 0))
            side = Vector((-out.y, out.x, 0)) * 0.018
            low = self.bm.verts.new(center)
            a = self.bm.verts.new(center + out * 0.035 + side + Vector((0, 0, 0.022)))
            b = self.bm.verts.new(center + out * 0.035 - side + Vector((0, 0, 0.022)))
            tip = self.bm.verts.new(center + out * 0.058 + Vector((0, 0, 0.045)))
            self.face((low, b, a), "lily_flower")
            self.face((b, tip, a), "lily_flower")


def reed():
    """Пучок камыша."""
    b = PlantBuilder("reed", 8)
    for k in range(7):
        angle = math.tau * (k + b.rng.uniform(-0.3, 0.3)) / 7
        away = b.rng.uniform(0.03, 0.15)
        root = Vector((math.cos(angle) * away, math.sin(angle) * away, 0))
        b.leaf(root, angle + b.rng.uniform(-0.5, 0.5), b.rng.uniform(0.45, 0.80), 0.036,
               b.rng.uniform(0.08, 0.24))
    for angle, height in ((0.6, 0.86), (2.9, 0.72)):
        root = Vector((math.cos(angle), math.sin(angle), 0)) * 0.05
        b.cattail(root, angle, height, 0.06)
    return b.finish()


def lily():
    """Несколько листьев кувшинки, на одном цветок."""
    b = PlantBuilder("lily", 5)
    # Поверхность воды дышит на пару сантиметров, листья лежат выше.
    for x, y, radius, material in ((0.0, 0.0, 0.17, "lily"), (0.31, 0.10, 0.13, "lily_light"),
                                   (-0.15, 0.29, 0.14, "lily"), (0.10, -0.32, 0.11, "lily_light")):
        b.pad(Vector((x, y, 0.028)), radius, b.rng.uniform(0, math.tau), material)
    b.flower(Vector((0.05, 0.03, 0.034)))
    return b.finish()


run("water_plants", [reed, lily])
