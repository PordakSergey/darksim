"""Мост над водой: настил, перила и сходни. Из дерева и из камня (stone_).

Запуск (путь к Blender записан в AGENTS.md):
    blender --background --factory-startup --python assets/blender/bridges.py
    ... --python assets/blender/bridges.py -- --preview <папка>   # ещё и картинка

Мост собирается в игре по клеткам. Начало координат посередине клетки на высоте
берега, вода на 0.3 ниже, а сваи уходят в дно. По настилу идут вдоль Y, перила и
сходни стоят со стороны -Y (в игре +Z), остальные стороны игра получает поворотом.
Верх настила (0.05) записан в игре: `BRIDGE_TOP` в `src/world/construction.rs`.
"""

import sys
from pathlib import Path

import bpy
from mathutils import Matrix

# Blender не ищет модули рядом со скриптом, подсказываем ему папку.
sys.path.insert(0, str(Path(__file__).resolve().parent))
sys.dont_write_bytecode = True
from common import Builder, run  # noqa: E402

TOP = 0.05
BOTTOM = -1.5      # глубже любого дна: сваи не должны висеть в воде
SLOPE = 0.14       # наклон сходен, чтобы их край ушёл в землю


def bridge_deck():
    b = Builder("bridge_deck", 101)
    for side in (-1, 1):
        # Продольные брёвна и свая с раскосом под каждым.
        b.box((side * 0.34, 0, -0.045), (0.11, 1.0, 0.11), "timber")
        b.beam((side * 0.38, 0.03, BOTTOM), (side * 0.35, 0, -0.08), 0.12, "log_bark", 0.012)
    b.beam((-0.42, 0.0, -0.16), (0.42, 0.0, -0.13), 0.09, "timber", 0.008)
    # Доски разной длины: край у моста неровный.
    for k in range(6):
        y = -0.5 + (k + 0.5) / 6
        turn = Matrix.Rotation(b.rng.uniform(-0.03, 0.03), 3, "Z")
        b.box((b.rng.uniform(-0.012, 0.012), y, TOP - 0.022 - b.rng.uniform(0, 0.008)),
              (b.rng.uniform(0.95, 1.0), 0.150, 0.044),
              b.rng.choice(("planks", "planks", "planks_dark")), turn, 0.004)
    return b.finish()


def bridge_rail():
    b = Builder("bridge_rail", 102)
    y = -0.45
    for x, high in ((-0.27, 0.43), (0.24, 0.40)):
        b.beam((x, y, -0.20), (x + b.rng.uniform(-0.02, 0.02), y - 0.02, high), 0.075, "timber",
               0.006)
    # На границе клетки все перила на одной высоте, иначе была бы ступенька.
    b.beam((-0.5, y, 0.34), (0.03, y, 0.32), 0.055, "log_bark", 0.0)
    b.beam((0.0, y, 0.32), (0.5, y, 0.34), 0.055, "log_bark", 0.0)
    return b.finish()


def bridge_end():
    b = Builder("bridge_end", 103)
    turn = Matrix.Rotation(SLOPE, 3, "X")
    for k in range(3):
        y = -0.5 - (k + 0.5) * 0.135
        b.box((b.rng.uniform(-0.02, 0.02), y, TOP - 0.024 + (y + 0.5) * SLOPE),
              (b.rng.uniform(0.86, 0.96), 0.125, 0.044),
              b.rng.choice(("planks", "planks_dark")), turn, 0.004)
    return b.finish()


def stone_bridge_deck():
    b = Builder("stone_bridge_deck", 111)
    b.box((0, 0, -0.06), (1.0, 1.0, 0.16), "stone_dark")
    # Опора шире у дна.
    b.box((0, 0, -0.27), (0.86, 0.46, 0.30), "stone", None, 0.010)
    b.box((0, 0, -0.95), (0.94, 0.58, 1.10), "stone_dark", None, 0.020)
    # Мостовая: ряды тёсаного камня вразбежку.
    for row in range(4):
        y = -0.5 + (row + 0.5) / 4
        seams = (-0.5, -0.17, 0.16, 0.5) if row % 2 else (-0.5, 0.02, 0.5)
        for left, right in zip(seams, seams[1:]):
            b.box(((left + right) / 2, y, TOP - 0.022), (right - left - 0.022, 0.228, 0.044),
                  b.rng.choice(("slate_light", "stone_dark", "slate_light", "slate")), None, 0.003)
    return b.finish()


def stone_bridge_rail():
    b = Builder("stone_bridge_rail", 112)
    y = -0.42
    for row, seams in enumerate(((-0.5, -0.14, 0.20, 0.5), (-0.5, -0.28, 0.08, 0.5))):
        for left, right in zip(seams, seams[1:]):
            b.box(((left + right) / 2, y, 0.095 + 0.125 * row),
                  (right - left - 0.010, 0.15 + b.rng.uniform(0, 0.02), 0.120),
                  b.rng.choice(("stone", "stone", "stone_light", "stone_dark")), None, 0.006)
    b.box((0, y, 0.300), (0.990, 0.19, 0.055), "stone_light", None, 0.004)
    return b.finish()


def stone_bridge_end():
    b = Builder("stone_bridge_end", 113)
    turn = Matrix.Rotation(SLOPE, 3, "X")
    for left, right in ((-0.47, -0.15), (-0.15, 0.19), (0.19, 0.47)):
        long = b.rng.uniform(0.32, 0.42)
        y = -0.5 - long / 2
        b.box(((left + right) / 2, y, TOP - 0.026 + (y + 0.5) * SLOPE),
              (right - left - 0.022, long, 0.048),
              b.rng.choice(("slate_light", "stone_dark")), turn, 0.004)
    return b.finish()


def sample():
    """Для картинки: два моста из трёх клеток, деревянный и каменный."""
    scene = bpy.context.scene.collection
    parts = {obj.name: obj for obj in scene.objects}

    def put(name, x, y, angle=0.0):
        copy = parts[name].copy()
        # Приподнят, чтобы опоры не ушли в землю целиком.
        copy.location = (x, y, 0.6)
        copy.rotation_euler.z = angle
        scene.objects.link(copy)

    for x, kind in ((-1.3, ""), (1.3, "stone_")):
        for y in range(-1, 2):
            put(kind + "bridge_deck", x, y)
            for turns in (1, 3):
                put(kind + "bridge_rail", x, y, turns * 1.5708)
        put(kind + "bridge_end", x, -1)
        put(kind + "bridge_end", x, 1, 3.1416)
    for part in parts.values():
        part.hide_render = True


run("bridges", [bridge_deck, bridge_rail, bridge_end,
                stone_bridge_deck, stone_bridge_rail, stone_bridge_end], sample)
