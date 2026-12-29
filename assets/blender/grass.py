"""Пучки травы.

Запуск (путь к Blender записан в AGENTS.md):
    blender --background --factory-startup --python assets/blender/grass.py
    ... --python assets/blender/grass.py -- --preview <папка>   # ещё и картинка

Пучков на карте десятки тысяч, поэтому треугольников должно быть как можно
меньше. Каждая травинка плоская и односторонняя: игра рисует траву, не отсекая
изнанку.
"""

import math
import sys
from pathlib import Path

from mathutils import Vector

# Blender не ищет модули рядом со скриптом, подсказываем ему папку.
sys.path.insert(0, str(Path(__file__).resolve().parent))
sys.dont_write_bytecode = True
from common import Builder, run  # noqa: E402


class GrassBuilder(Builder):
    def blade(self, root, angle, height, width, bend):
        """Травинка из трёх звеньев: чем выше, тем сильнее клонится наружу."""
        out = Vector((math.cos(angle), math.sin(angle), 0))
        side = Vector((-out.y, out.x, 0))
        # Высота, вылет и ширина: у земли, на сгибе и под кончиком.
        levels = [(0.0, 0.0, 0.8), (0.50, 0.22, 1.0), (0.82, 0.62, 0.62)]
        points = []
        for up, reach, wide in levels:
            center = root + out * bend * reach + Vector((0, 0, height * up))
            half = side * width * wide / 2
            points.append((center - half, center + half))
        tip = root + out * bend + Vector((0, 0, height))
        rows = [[self.bm.verts.new(p) for p in pair] for pair in points]
        top = self.bm.verts.new(tip)
        self.face((rows[0][0], rows[0][1], rows[1][1], rows[1][0]), "blade_root")
        self.face((rows[1][0], rows[1][1], rows[2][1], rows[2][0]), "blade")
        self.face((rows[2][0], rows[2][1], top), "blade_tip")

    def tuft(self, count, spread, height, width, bend):
        for k in range(count):
            angle = math.tau * (k + self.rng.uniform(-0.35, 0.35)) / count
            distance = spread * self.rng.uniform(0.2, 1.0)
            root = Vector((math.cos(angle) * distance, math.sin(angle) * distance, -0.015))
            self.blade(root, angle + self.rng.uniform(-0.6, 0.6),
                       height * self.rng.uniform(0.65, 1.15), width * self.rng.uniform(0.8, 1.2),
                       bend * self.rng.uniform(0.6, 1.3))


def grass_short():
    """Низкий густой кустик: основа луга."""
    b = GrassBuilder("grass_short", 3)
    b.tuft(7, 0.10, 0.17, 0.052, 0.10)
    return b.finish()


def grass_tall():
    """Высокий редкий пучок: торчит над остальной травой."""
    b = GrassBuilder("grass_tall", 14)
    b.tuft(6, 0.055, 0.31, 0.038, 0.14)
    return b.finish()


run("grass", [grass_short, grass_tall])
