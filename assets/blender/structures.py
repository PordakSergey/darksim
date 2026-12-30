"""Детали для строительства по клеткам: стены, окно, дверь, пол, факел, кровать. Каждая деталь из дерева и из камня (stone_).

Запуск (путь к Blender записан в AGENTS.md):
    blender --background --factory-startup --python assets/blender/structures.py
    ... --python assets/blender/structures.py -- --preview <папка>   # ещё и картинка

Стена собирается в игре из частей: столб в середине клетки (wall_post) и по
одному плечу (wall_arm) в сторону каждой соседней стены. Поэтому на границе
клетки у всех плеч должно быть одинаковое ровное сечение.
"""

import math
import sys
from pathlib import Path

import bpy
from mathutils import Matrix, Vector

# Blender не ищет модули рядом со скриптом, подсказываем ему папку.
sys.path.insert(0, str(Path(__file__).resolve().parent))
sys.dont_write_bytecode = True
from common import Builder, run  # noqa: E402

THICKNESS = 0.36   # толщина стены
BASE = 0.17        # верх каменного основания
HEIGHT = 1.15      # стены невысокие, чтобы сверху было видно комнату
HALF = THICKNESS / 2


def wall_post():
    b = Builder("wall_post", 3)
    b.box((0, 0, BASE / 2 - 0.03), (THICKNESS + 0.08, THICKNESS + 0.08, BASE + 0.06), "stone",
          None, 0.012)
    b.box((0, 0, (BASE + HEIGHT) / 2 - 0.03), (THICKNESS, THICKNESS, HEIGHT - BASE - 0.06), "plaster")
    # Стойки на всех четырёх сторонах. Там, где есть плечо, оно их закроет.
    for k in range(4):
        out = Vector((math.cos(k * math.pi / 2), math.sin(k * math.pi / 2), 0))
        b.beam(out * HALF + Vector((0, 0, BASE - 0.02)), out * HALF + Vector((0, 0, HEIGHT - 0.05)),
               0.10, "timber")
    b.box((0, 0, HEIGHT - 0.045), (THICKNESS + 0.07, THICKNESS + 0.07, 0.09), "timber", None, 0.004)
    return b.finish()


def wall_arm():
    """Плечо от столба до границы клетки, в сторону -Y (в игре +Z)."""
    b = Builder("wall_arm", 8)
    near, far = -HALF, -0.5
    middle, length = (near + far) / 2, near - far
    b.box((0, middle, (BASE + HEIGHT) / 2 - 0.03), (THICKNESS, length, HEIGHT - BASE - 0.06), "plaster")
    b.box((0, middle, HEIGHT - 0.04), (THICKNESS + 0.04, length, 0.08), "timber")
    b.box((0, middle, 0.05), (THICKNESS - 0.02, length, 0.22), "stone_dark")
    for side in (-1, 1):
        x = side * (HALF + 0.01)
        # Камни основания: два неровных на каждой стороне.
        for k in range(2):
            b.box((x, near - length * (k + 0.5) / 2, 0.06),
                  (0.07, length / 2 - 0.008, b.rng.uniform(0.19, 0.24)), "stone", None, 0.010)
        b.beam((x, near - 0.02, BASE + 0.05), (x, far + 0.03, HEIGHT - 0.11), 0.045, "timber")
    return b.finish()


def door():
    """Рама двери поперёк клетки: стены примыкают слева и справа (по X)."""
    b = Builder("door", 12)
    # Порог шире стены: по нему дверь видно сверху.
    b.box((0, 0, 0.02), (0.80, 0.78, 0.07), "stone", None, 0.014)
    for side in (-1, 1):
        x = side * 0.43
        b.box((x, 0, 0.07), (0.14, THICKNESS + 0.06, 0.24), "stone_dark")
        b.box((x, 0, 0.66), (0.14, THICKNESS + 0.02, 1.16), "timber")
        b.box((x, 0, 1.26), (0.14, THICKNESS + 0.10, 0.06), "timber", None, 0.006)
    b.box((0, 0, 1.12), (0.80, 0.13, 0.10), "timber", None, 0.004)
    return b.finish()


def door_leaf():
    """Полотно двери. Начало координат на петлях: игра поворачивает его вокруг них."""
    b = Builder("door_leaf", 12)
    left = 0.36     # столько от петель до середины двери
    # Доски с железными полосами и кольцом.
    for k in range(4):
        x = 0.72 * (k + 0.5) / 4
        b.box((x, 0, 0.56), (0.174, 0.06, 1.00), "door" if k % 2 else "planks_dark", None, 0.003)
    for z in (0.28, 0.84):
        b.box((left - 0.05, 0, z), (0.60, 0.085, 0.05), "iron")
    for side in (-1, 1):
        b.box((left + 0.25, side * 0.045, 0.56), (0.05, 0.03, 0.09), "iron")
    return b.finish()


def window():
    """Стена с окном на всю клетку, вдоль X. Светится в обе стороны."""
    b = Builder("window", 17)
    low, high = 0.46, 0.96     # низ и верх проёма
    half = 0.31                # половина ширины проёма
    b.box((0, 0, 0.05), (1.0, THICKNESS - 0.02, 0.22), "stone_dark")
    b.box((0, 0, (BASE + low) / 2 - 0.02), (1.0, THICKNESS, low - BASE + 0.04), "plaster")
    b.box((0, 0, (high + HEIGHT) / 2 - 0.03), (1.0, THICKNESS, HEIGHT - high - 0.04), "plaster")
    for side in (-1, 1):
        x = side * (half + 0.5) / 2
        b.box((x, 0, (low + high) / 2), (0.5 - half, THICKNESS, high - low + 0.04), "plaster")
        b.box((side * 0.45, 0, (BASE + HEIGHT) / 2), (0.08, THICKNESS + 0.05, HEIGHT - BASE), "timber")
    b.box((0, 0, HEIGHT - 0.04), (1.0, THICKNESS + 0.04, 0.08), "timber")
    b.box((0, 0, (low + high) / 2), (2 * half, 0.16, high - low), "lamp_window")
    for face in (-1, 1):
        for k in range(5):
            b.box((-0.5 + (k + 0.5) / 5, face * (HALF + 0.01), 0.06),
                  (0.19, 0.07, b.rng.uniform(0.19, 0.24)), "stone", None, 0.010)
        y = face * (HALF + 0.015)
        for side in (-1, 1):
            b.box((side * half, y, (low + high) / 2), (0.06, 0.07, high - low + 0.08), "timber", None, 0.003)
        # Подоконник выступает, по нему окно заметно сверху.
        b.box((0, face * (HALF + 0.05), low - 0.01), (2 * half + 0.16, 0.14, 0.05), "timber", None, 0.004)
        b.box((0, y, high + 0.01), (2 * half + 0.12, 0.07, 0.06), "timber", None, 0.003)
        # Переплёт.
        for x in (-0.10, 0.10):
            b.box((x, face * 0.095, (low + high) / 2), (0.022, 0.03, high - low), "timber")
        b.box((0, face * 0.095, (low + high) / 2), (2 * half, 0.03, 0.022), "timber")
    return b.finish()


def torch():
    """Факел на стойке: железная корзина. Огонь рисует игра."""
    b = Builder("torch", 31)
    for k in range(3):
        angle = math.tau * k / 3 + 0.4
        out = Vector((math.cos(angle), math.sin(angle), 0))
        b.beam(out * 0.17 + Vector((0, 0, 0.0)), Vector((0, 0, 0.26)), 0.035, "iron")
    b.beam((0, 0, 0.18), (0.012, 0, 0.74), 0.05, "timber")
    b.box((0.012, 0, 0.74), (0.17, 0.17, 0.03), "iron")
    for k in range(6):
        angle = math.tau * k / 6
        out = Vector((math.cos(angle), math.sin(angle), 0))
        b.beam(out * 0.075 + Vector((0, 0, 0.74)), out * 0.125 + Vector((0, 0, 0.90)), 0.02, "iron")
    return b.finish()


def wall_torch():
    """Факел на стене. Ноль в середине клетки, стена сзади (+Y), как у кровати.
    Под ним пусто: клетку он не занимает."""
    b = Builder("wall_torch", 32)
    b.box((0, 0.755, 0.52), (0.13, 0.05, 0.34), "timber", None, 0.006)
    b.beam((0, 0.755, 0.42), (0, 0.60, 0.74), 0.05, "timber")
    b.beam((0, 0.755, 0.60), (0, 0.64, 0.64), 0.03, "iron")
    bowl(b, 0.60, 0.74)
    return b.finish()


def bowl(b, y, z):
    """Железная корзина для огня."""
    b.box((0, y, z), (0.16, 0.16, 0.03), "iron")
    for k in range(6):
        angle = math.tau * k / 6
        out = Vector((math.cos(angle), math.sin(angle), 0))
        place = Vector((0, y, z))
        b.beam(place + out * 0.07, place + out * 0.115 + Vector((0, 0, 0.14)), 0.02, "iron")


def floor():
    b = Builder("floor", 21)
    b.box((0, 0, 0.005), (1.0, 1.0, 0.03), "timber")
    for k in range(4):
        y = -0.5 + (k + 0.5) / 4
        # Доска состоит из двух, и стык у каждой на своём месте.
        joint = b.rng.uniform(-0.28, 0.28)
        for left, right in ((-0.5, joint), (joint, 0.5)):
            b.box(((left + right) / 2, y, 0.02), (right - left - 0.008, 0.238, 0.036),
                  "planks" if b.rng.random() < 0.6 else "planks_dark")
    return b.finish()


def floor_quarter():
    """Четверть клетки пола: подкладывается под стену со стороны комнаты."""
    b = Builder("floor_quarter", 4)
    b.box((0, 0, 0.005), (0.5, 0.5, 0.03), "timber")
    for y, material in ((-0.125, "planks"), (0.125, "planks_dark")):
        b.box((0, y, 0.02), (0.492, 0.238, 0.036), material)
    return b.finish()


def bed():
    """Кровать на одну клетку. Изголовье сзади (+Y), верх тюфяка на высоте 0.24."""
    b = Builder("bed", 14)
    for x in (-0.31, 0.31):
        b.box((x, 0.445, 0.27), (0.08, 0.08, 0.56), "timber", None, 0.006)
        b.box((x, -0.445, 0.17), (0.08, 0.08, 0.36), "timber", None, 0.006)
        b.box((x, 0, 0.14), (0.05, 0.86, 0.10), "timber", None, 0.004)
    b.box((0, 0.450, 0.36), (0.58, 0.04, 0.24), "planks_dark", None, 0.006)
    b.box((0, -0.450, 0.20), (0.58, 0.04, 0.18), "planks_dark", None, 0.006)
    b.box((0, 0, 0.165), (0.57, 0.86, 0.13), "straw", None, 0.006)
    b.box((0, 0, 0.225), (0.55, 0.85, 0.03), "linen", None, 0.004)
    b.box((0, 0.325, 0.255), (0.40, 0.17, 0.05), "linen", Matrix.Rotation(0.06, 3, "Z"), 0.010)
    # Сложенное одеяло в ногах.
    b.box((0, -0.300, 0.255), (0.54, 0.22, 0.05), "wool", None, 0.008)
    b.box((0.02, -0.300, 0.290), (0.50, 0.18, 0.03), "wool_dark", None, 0.008)
    return b.finish()


def blanket():
    """Одеяло поверх спящего. Начало координат посередине кровати на тюфяке."""
    b = Builder("blanket", 15)
    # Поперечные сечения от груди к ногам: (y, высота середины).
    rows = []
    for y, top in ((0.10, 0.285), (-0.10, 0.275), (-0.30, 0.245), (-0.42, 0.285), (-0.475, 0.255)):
        rows.append([b.bm.verts.new(Vector((x, y, z)) + b.jitter(0.006)) for x, z in
                     ((-0.315, -0.05), (-0.29, 0.10), (-0.15, top - 0.03), (0.0, top),
                      (0.15, top - 0.03), (0.29, 0.10), (0.315, -0.05))])
    for k, (near, far) in enumerate(zip(rows, rows[1:])):
        for i in range(6):
            b.face((near[i], far[i], far[i + 1], near[i + 1]), "wool_dark" if k == 0 else "wool")
    b.face(rows[0], "wool_dark")
    b.face(list(reversed(rows[-1])), "wool")
    return b.finish()


def masonry(b, near, far, outward):
    """Ряды каменной кладки вдоль оси Y от `near` до `far`. `outward`: стороны стены."""
    rows = 5
    tall = (HEIGHT - 0.10) / rows
    length = near - far
    for side in outward:
        for row in range(rows):
            # Швы в соседних рядах не совпадают, как в настоящей кладке.
            seam = 0.5 + (0.16 if row % 2 else -0.16) + b.rng.uniform(-0.06, 0.06)
            for start, end in ((0.0, seam), (seam, 1.0)):
                y = near - length * (start + end) / 2
                deep = b.rng.uniform(0.07, 0.10)
                b.box((side * (HALF + 0.005), y, tall * (row + 0.5) - 0.01),
                      (deep, length * (end - start) - 0.012, tall - 0.014),
                      b.rng.choice(("stone", "stone", "stone_light", "stone_dark")), None, 0.006)


def stone_wall_post():
    b = Builder("stone_wall_post", 61)
    b.box((0, 0, HEIGHT / 2 - 0.05), (THICKNESS - 0.02, THICKNESS - 0.02, HEIGHT - 0.06), "stone_dark")
    # Угловые камни выступают то в одну сторону, то в другую.
    rows = 5
    tall = (HEIGHT - 0.10) / rows
    for row in range(rows):
        wide = 0.045 if row % 2 else 0.0
        b.box((0, 0, tall * (row + 0.5) - 0.01),
              (THICKNESS + 0.03 + wide, THICKNESS + 0.075 - wide, tall - 0.014),
              "stone_light" if row % 2 else "stone", None, 0.008)
    b.box((0, 0, HEIGHT - 0.045), (THICKNESS + 0.10, THICKNESS + 0.10, 0.10), "stone_light", None, 0.010)
    return b.finish()


def stone_wall_arm():
    """Как wall_arm, но из камня: сечение на границе клетки то же самое."""
    b = Builder("stone_wall_arm", 62)
    near, far = -HALF, -0.5
    middle, length = (near + far) / 2, near - far
    b.box((0, middle, HEIGHT / 2 - 0.05), (THICKNESS - 0.02, length, HEIGHT - 0.06), "stone_dark")
    masonry(b, near, far, (-1, 1))
    b.box((0, middle, HEIGHT - 0.045), (THICKNESS + 0.05, length - 0.010, 0.09), "stone", None, 0.004)
    return b.finish()


def slabs(b, half, count):
    """Ровные квадратные плиты тёмного сланца, между ними светлые швы.

    `count`: плит в стороне. Они чуть меняют тон, но лежат ровно: этим пол
    отличается от неровной кладки стен и от груды камня.
    """
    b.box((0, 0, 0.004), (2 * half, 2 * half, 0.032), "mortar")
    size = 2 * half / count
    for row in range(count):
        for column in range(count):
            place = (-half + size * (column + 0.5), -half + size * (row + 0.5), 0.020)
            b.box(place, (size - 0.026, size - 0.026, 0.036),
                  "slate_light" if (row + column) % 2 else "slate", None, 0.002)


def stone_floor():
    b = Builder("stone_floor", 63)
    slabs(b, 0.5, 2)
    return b.finish()


def stone_floor_quarter():
    b = Builder("stone_floor_quarter", 64)
    slabs(b, 0.25, 1)
    return b.finish()


def stone_door():
    """Проём двери в каменной кладке. Полотно то же, что и у деревянной."""
    b = Builder("stone_door", 71)
    b.box((0, 0, 0.02), (0.80, 0.78, 0.07), "stone_light", None, 0.014)
    for side in (-1, 1):
        for row in range(5):
            wide = 0.02 if row % 2 else 0.0
            b.box((side * (0.43 - wide / 2), 0, 0.235 * (row + 0.5)),
                  (0.14 + wide, THICKNESS + 0.04 + wide, 0.225),
                  "stone_light" if row % 2 else "stone", None, 0.006)
    # Перемычка из одного длинного камня.
    b.box((0, 0, 1.215), (1.0, THICKNESS + 0.09, 0.11), "stone_light", None, 0.010)
    return b.finish()


def stone_window():
    """Окно в каменной кладке: проём того же размера, что и в деревянной стене."""
    b = Builder("stone_window", 72)
    low, high, half = 0.46, 0.96, 0.31
    core = THICKNESS - 0.02
    b.box((0, 0, low / 2 - 0.02), (1.0, core, low), "stone_dark")
    b.box((0, 0, (high + HEIGHT) / 2 - 0.03), (1.0, core, HEIGHT - high - 0.04), "stone_dark")
    for side in (-1, 1):
        b.box((side * (half + 0.5) / 2, 0, (low + high) / 2), (0.5 - half, core, high - low + 0.04),
              "stone_dark")
    b.box((0, 0, HEIGHT - 0.045), (0.990, THICKNESS + 0.05, 0.09), "stone", None, 0.004)
    b.box((0, 0, (low + high) / 2), (2 * half, 0.16, high - low), "lamp_window")
    for face in (-1, 1):
        y = face * (HALF + 0.005)
        # Два ряда под окном и по три камня сбоку от него.
        for row, seams in enumerate(((-0.5, -0.12, 0.22, 0.5), (-0.5, -0.24, 0.10, 0.5))):
            for left, right in zip(seams, seams[1:]):
                b.box(((left + right) / 2, y, 0.215 * (row + 0.5) - 0.01),
                      (right - left - 0.012, b.rng.uniform(0.07, 0.10), 0.200),
                      b.rng.choice(("stone", "stone_light", "stone_dark")), None, 0.006)
        for side in (-1, 1):
            for row in range(3):
                b.box((side * 0.41, y, low + 0.205 * (row + 0.5) - 0.01),
                      (0.17, b.rng.uniform(0.07, 0.10), 0.192),
                      "stone_light" if row % 2 else "stone", None, 0.006)
        b.box((0, face * (HALF + 0.05), low - 0.01), (2 * half + 0.14, 0.14, 0.05), "stone_light", None, 0.004)
        b.box((0, y, high + 0.035), (2 * half + 0.10, 0.09, 0.09), "stone_light", None, 0.005)
        # Переплёт.
        for x in (-0.10, 0.10):
            b.box((x, face * 0.095, (low + high) / 2), (0.022, 0.03, high - low), "iron")
        b.box((0, face * 0.095, (low + high) / 2), (2 * half, 0.03, 0.022), "iron")
    return b.finish()


def stone_torch():
    """Факел на каменном столбике."""
    b = Builder("stone_torch", 73)
    b.box((0, 0, 0.05), (0.34, 0.34, 0.14), "stone_dark", None, 0.010)
    for row in range(3):
        turn = Matrix.Rotation(0.12 * (row - 1), 3, "Z")
        b.box((0, 0, 0.12 + 0.17 * (row + 0.5)), (0.21, 0.21, 0.165),
              "stone_light" if row % 2 else "stone", turn, 0.008)
    b.box((0, 0, 0.67), (0.31, 0.31, 0.09), "stone_light", None, 0.008)
    b.box((0, 0, 0.735), (0.20, 0.20, 0.05), "iron")
    return b.finish()


def stone_wall_torch():
    """Факел на каменном выступе. Место огня то же, что у деревянного."""
    b = Builder("stone_wall_torch", 75)
    b.box((0, 0.745, 0.53), (0.24, 0.09, 0.36), "stone_light", None, 0.010)
    b.box((0, 0.690, 0.59), (0.17, 0.16, 0.11), "stone", None, 0.008)
    b.box((0, 0.630, 0.685), (0.20, 0.24, 0.08), "stone_light", None, 0.008)
    bowl(b, 0.60, 0.74)
    return b.finish()


def stone_bed():
    """Каменное ложе. Размеры и высота тюфяка те же, что у деревянной кровати."""
    b = Builder("stone_bed", 74)
    for y in (-0.32, 0.0, 0.32):
        for x in (-0.17, 0.17):
            b.box((x, y, 0.075), (0.335, 0.310, 0.17), b.rng.choice(("stone", "stone", "stone_dark")),
                  None, 0.007)
    b.box((0, 0.445, 0.24), (0.70, 0.09, 0.50), "stone_light", None, 0.012)
    b.box((0, 0, 0.190), (0.57, 0.80, 0.07), "straw", None, 0.006)
    b.box((0, 0, 0.225), (0.55, 0.80, 0.03), "linen", None, 0.004)
    b.box((0, 0.300, 0.255), (0.40, 0.17, 0.05), "linen", Matrix.Rotation(0.06, 3, "Z"), 0.010)
    b.box((0, -0.300, 0.255), (0.54, 0.22, 0.05), "wool", None, 0.008)
    b.box((0.02, -0.300, 0.290), (0.50, 0.18, 0.03), "wool_dark", None, 0.008)
    return b.finish()


def firewood(b, height, reach):
    """Поленья шалашиком: сходятся над серединой."""
    for k in range(5):
        angle = math.tau * k / 5 + 0.2
        out = Vector((math.cos(angle), math.sin(angle), 0))
        b.beam(out * reach + Vector((0, 0, height)), out * -0.03 + Vector((0, 0, height + 0.20)),
               0.065, "log_bark" if k % 2 else "bark", 0.008)


def hearth():
    """Костёр: поленья в кольце из валунов, вокруг два бревна."""
    b = Builder("hearth", 81)
    for k in range(9):
        angle = math.tau * k / 9
        size = b.rng.uniform(0.12, 0.16)
        b.box((0.29 * math.cos(angle), 0.29 * math.sin(angle), size * 0.35), (size, size * 1.1, size * 0.9),
              b.rng.choice(("stone", "stone_dark")), Matrix.Rotation(angle, 3, "Z"), size * 0.12)
    b.box((0, 0, 0.01), (0.42, 0.42, 0.03), "shade", None, 0.01)
    firewood(b, 0.03, 0.19)
    for side in (-1, 1):
        b.beam((side * 0.44, -0.26, 0.06), (side * 0.42, 0.28, 0.06), 0.11, "log_bark", 0.010)
    return b.finish()


def stone_hearth():
    """Очаг: круглая каменная чаша с решёткой."""
    b = Builder("stone_hearth", 82)
    for row, (radius, tall) in enumerate(((0.40, 0.12), (0.37, 0.12), (0.39, 0.09))):
        for k in range(10):
            angle = math.tau * (k + 0.5 * (row % 2)) / 10
            turn = Matrix.Rotation(angle, 3, "Z")
            b.box((radius * math.cos(angle), radius * math.sin(angle), 0.02 + row * 0.115 + tall / 2),
                  (0.13, 0.235, tall - 0.008), "stone_light" if row == 2 else b.rng.choice(("stone", "stone_dark")),
                  turn, 0.006)
    b.box((0, 0, 0.10), (0.60, 0.60, 0.16), "shade", None, 0.01)
    firewood(b, 0.16, 0.21)
    return b.finish()


def chimney():
    """Труба деревянного очага: сруб, обмазанный глиной. Ноль на скате крыши,
    низ уходит под неё: скат наклонный."""
    b = Builder("chimney", 91)
    b.box((0, 0, 0.02), (0.36, 0.36, 1.24), "plaster", None, 0.012)
    for x in (-1, 1):
        for y in (-1, 1):
            b.box((x * 0.175, y * 0.175, 0.02), (0.07, 0.07, 1.28), "timber", None, 0.005)
    for z in (0.18, 0.60):
        for side in (-1, 1):
            b.box((side * 0.19, 0, z), (0.045, 0.40, 0.06), "timber", None, 0.004)
            b.box((0, side * 0.19, z), (0.40, 0.045, 0.06), "timber", None, 0.004)
    b.box((0, 0, 0.645), (0.22, 0.22, 0.02), "shade")
    return b.finish()


def stone_chimney():
    """Труба каменного очага: кладка с широким верхним рядом."""
    b = Builder("stone_chimney", 92)
    rows = 8
    tall = 0.155
    for row in range(rows):
        z = -0.58 + tall * (row + 0.5)
        flip = row % 2 == 0
        for side in (-1, 1):
            size = (0.215, 0.42, tall - 0.012) if flip else (0.42, 0.215, tall - 0.012)
            place = (side * 0.105, 0, z) if flip else (0, side * 0.105, z)
            b.box(place, size, b.rng.choice(("stone", "stone", "stone_light", "stone_dark")), None, 0.008)
    for side in (-1, 1):
        b.box((side * 0.19, 0, 0.70), (0.12, 0.50, 0.09), "stone_light", None, 0.008)
        b.box((0, side * 0.19, 0.70), (0.26, 0.12, 0.09), "stone_light", None, 0.008)
    b.box((0, 0, 0.665), (0.27, 0.27, 0.02), "shade")
    return b.finish()


def sample():
    """Для картинки: собирает из деталей угол комнаты с дверью и полом."""
    scene = bpy.context.scene.collection
    parts = {name: bpy.data.objects[name] for name in ("wall_post", "wall_arm", "door", "door_leaf", "window", "floor", "floor_quarter", "torch", "wall_torch", "stone_wall_torch", "bed", "blanket", "stone_wall_post", "stone_wall_arm", "stone_floor", "stone_floor_quarter", "stone_door", "stone_window", "stone_torch", "stone_bed", "hearth", "stone_hearth", "chimney", "stone_chimney")}

    def put(name, x, y, angle=0.0):
        copy = parts[name].copy()
        copy.location = (x, y, 0)
        copy.rotation_euler.z = angle
        scene.objects.link(copy)

    # Правая половина для картинки каменная.
    walls = {(x, y) for x in range(-2, 3) for y in range(-1, 3) if x in (-2, 2) or y in (-1, 2)}
    walls -= {(0, -1), (2, -1), (1, -1), (-1, -1), (0, 2)}
    for x, y in walls:
        kind = "stone_" if x > 0 else ""
        put(kind + "wall_post", x, y)
        for k, (dx, dy) in enumerate(((0, -1), (1, 0), (0, 1), (-1, 0))):
            if (x + dx, y + dy) in walls | {(0, -1), (-1, -1), (0, 2)}:
                put(kind + "wall_arm", x, y, k * math.pi / 2)
    put("stone_door", 0, -1)
    put("door_leaf", -0.36, -1)
    put("window", -1, -1)
    put("stone_window", 0, 2)
    put("stone_torch", 1, 0.6)
    put("wall_torch", -1, 1)
    put("stone_wall_torch", 1, 1)
    put("bed", -1, 1)
    put("stone_bed", 0, 1)
    for x, name in ((-1.0, "hearth"), (1.0, "stone_hearth")):
        put(name, x, -2.3)
    for x in range(-1, 2):
        for y in range(2):
            put("stone_floor" if x > 0 else "floor", x, y)
    put("chimney", -1.4, -2.0)
    put("stone_chimney", 1.4, -2.0)
    for part in parts.values():
        part.hide_render = True


run("structures", [wall_post, wall_arm, door, door_leaf, window, floor, floor_quarter, torch, wall_torch, bed, blanket,
                   stone_wall_post, stone_wall_arm, stone_floor, stone_floor_quarter,
                   stone_door, stone_window, stone_torch, stone_wall_torch, stone_bed,
                   hearth, stone_hearth, chimney, stone_chimney], sample)
