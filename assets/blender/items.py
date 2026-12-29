"""Предметы, которые лежат на земле.

Запуск (путь к Blender записан в AGENTS.md):
    blender --background --factory-startup --python assets/blender/items.py
    ... --python assets/blender/items.py -- --preview <папка>   # ещё и картинка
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


class ItemBuilder(Builder):
    def log(self, center, length, radius, turn):
        """Бревно вдоль X: семь граней, светлые спилы, пара обрубленных сучков."""
        spin = Matrix.Rotation(turn, 3, "Z")
        start = self.rng.uniform(0, 1)
        ends = []
        for side in (-1, 1):
            r = radius * (1.0 if side < 0 else 0.86)
            ends.append([
                self.bm.verts.new(center + spin @ Vector((
                    side * length / 2 + self.rng.uniform(-0.012, 0.012),
                    r * math.cos(start + math.tau * k / 7),
                    r * math.sin(start + math.tau * k / 7))))
                for k in range(7)
            ])
        for k in range(7):
            n = (k + 1) % 7
            self.face((ends[0][k], ends[1][k], ends[1][n], ends[0][n]), "log_bark")
        self.face(list(reversed(ends[0])), "log_cut")
        self.face(ends[1], "log_cut")
        for _ in range(2):
            angle = self.rng.uniform(0.4, 2.7)
            out = spin @ Vector((0.15, math.cos(angle), math.sin(angle)))
            root = center + spin @ Vector((self.rng.uniform(-0.3, 0.3) * length, 0, 0))
            self.tube([root + out * radius * 0.7, root + out * radius * 1.35,
                       root + out * radius * 1.4], [0.018, 0.015], 4, "log_bark")


def log_pile():
    """Брёвна с одного дерева: два внизу, одно сверху."""
    b = ItemBuilder("log_pile", 8)
    b.log(Vector((0.02, -0.105, 0.085)), 0.78, 0.095, 0.05)
    b.log(Vector((-0.02, 0.100, 0.082)), 0.72, 0.092, -0.07)
    b.log(Vector((0.03, 0.005, 0.240)), 0.68, 0.085, 0.16)
    return b.finish()


def berry_basket():
    """Корзина с ягодами."""
    b = ItemBuilder("berry_basket", 9)
    sides = 9
    loops = []
    for z, radius in ((0.0, 0.135), (0.09, 0.185), (0.19, 0.205), (0.19, 0.175), (0.13, 0.165)):
        loops.append([b.bm.verts.new((radius * math.cos(math.tau * k / sides),
                                      radius * math.sin(math.tau * k / sides), z))
                      for k in range(sides)])
    b.face(list(reversed(loops[0])), "bark")
    for row, (low, high) in enumerate(zip(loops, loops[1:])):
        for k in range(sides):
            n = (k + 1) % sides
            b.face((low[k], low[n], high[n], high[k]), "straw" if (row + k) % 2 else "log_bark")
    b.face(loops[-1], "shade")
    # Ручка дугой.
    arc = [Vector((0.19 * math.cos(a), 0, 0.17 + 0.20 * math.sin(a)))
           for a in (math.pi * k / 6 for k in range(7))]
    for start, end in zip(arc, arc[1:]):
        b.beam(start, end, 0.026, "bark", 0.0)
    # Горка ягод: гранёные шарики.
    for ring, count, height in ((0.115, 9, 0.165), (0.060, 6, 0.200), (0.0, 1, 0.230)):
        for k in range(count):
            angle = math.tau * (k + 0.5 * ring) / count
            place = Vector((ring * math.cos(angle), ring * math.sin(angle), height)) + b.jitter(0.008)
            size = b.rng.uniform(0.036, 0.046)
            points = [b.bm.verts.new(place + Vector(p) * size) for p in
                      ((1, 0, 0), (0, 1, 0), (-1, 0, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1))]
            for i in range(4):
                j = (i + 1) % 4
                b.face((points[i], points[j], points[4]), "berry")
                b.face((points[j], points[i], points[5]), "berry")
    return b.finish()


def stone_pile():
    """Груда колотого камня."""
    b = ItemBuilder("stone_pile", 12)
    stones = [(-0.17, -0.10, 0.085, 0.20), (0.15, -0.13, 0.080, 0.19), (0.02, 0.15, 0.085, 0.20),
              (-0.20, 0.14, 0.060, 0.14), (0.22, 0.11, 0.065, 0.15), (0.00, 0.00, 0.225, 0.18)]
    for number, (x, y, z, size) in enumerate(stones):
        turn = Matrix.Rotation(b.rng.uniform(0, 3), 3, "Z") @ Matrix.Rotation(b.rng.uniform(-0.3, 0.3), 3, "X")
        shape = (size * b.rng.uniform(1.0, 1.35), size, size * b.rng.uniform(0.75, 0.95))
        b.box((x, y, z), shape, "rubble" if number % 2 else "rubble_light", turn, size * 0.13)
    return b.finish()


def fish(b, center, turn):
    """Рыба вдоль X: тёмная спина, светлое брюхо, хвост лопаткой."""
    spin = Matrix.Rotation(turn, 3, "Z")
    # Сечения от носа к хвосту: место, полувысота, полуширина.
    rings = []
    for x, high, wide in ((0.150, 0.014, 0.010), (0.085, 0.040, 0.026), (0.000, 0.046, 0.030),
                          (-0.090, 0.024, 0.016), (-0.130, 0.012, 0.007)):
        rings.append([b.bm.verts.new(center + spin @ Vector((x, y * high, z * wide)))
                      for y, z in ((1, 0.2), (0.3, 1), (-0.6, 0.8), (-1, 0), (0, -1))])
    for near, far in zip(rings, rings[1:]):
        for k in range(5):
            n = (k + 1) % 5
            b.face((near[k], near[n], far[n], far[k]), "fish_belly" if k in (1, 2) else "fish")
    b.face(list(reversed(rings[0])), "fish")
    b.face(rings[-1], "fish")
    b.box(center + spin @ Vector((-0.160, 0, 0)), (0.060, 0.085, 0.010), "fish", spin, 0.006)


def fish_tray():
    """Низкий лоток с уловом: рыбы лежат на боку, чтобы их было видно сверху."""
    b = ItemBuilder("fish_tray", 14)
    b.box((0, 0, 0.02), (0.50, 0.38, 0.03), "timber")
    for side in (-1, 1):
        b.box((0, side * 0.195, 0.065), (0.54, 0.024, 0.090), "planks", None, 0.003)
        b.box((side * 0.255, 0, 0.065), (0.024, 0.38, 0.090), "planks_dark", None, 0.003)
    for x, y, z, turn in ((0.02, -0.120, 0.075, 0.10), (-0.01, -0.010, 0.080, 3.25),
                          (0.01, 0.110, 0.075, -0.12), (0.00, 0.045, 0.125, 0.45)):
        fish(b, Vector((x, y, z)), turn)
    bmesh.ops.recalc_face_normals(b.bm, faces=b.bm.faces[:])
    return b.finish()


run("items", [log_pile, berry_basket, stone_pile, fish_tray])
