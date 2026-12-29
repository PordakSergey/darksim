"""Грядка и репа на разных стадиях роста.

Запуск (путь к Blender записан в AGENTS.md):
    blender --background --factory-startup --python assets/blender/crops.py
    ... --python assets/blender/crops.py -- --preview <папка>   # ещё и картинка

Ростки, листья и корнеплоды это отдельные модели: игра сама решает, что уже
выросло. Растения во всех трёх стоят на одних и тех же местах.
"""

import math
import random
import sys
from pathlib import Path

import bpy
from mathutils import Matrix, Vector

# Blender не ищет модули рядом со скриптом, подсказываем ему папку.
sys.path.insert(0, str(Path(__file__).resolve().parent))
sys.dont_write_bytecode = True
from common import Builder, run  # noqa: E402

RIDGES = (-0.33, 0.0, 0.33)     # гребни грядки по Y
TOP = 0.085                     # высота гребня


def plants():
    """Места растений: по три на каждом гребне, чуть вразнобой."""
    rng = random.Random(5)
    for y in RIDGES:
        for x in (-0.33, 0.0, 0.33):
            yield Vector((x + rng.uniform(-0.04, 0.04), y + rng.uniform(-0.02, 0.02), TOP - 0.01))


def crop_plot():
    """Вскопанная земля: три гребня с бороздами."""
    b = Builder("crop_plot", 91)
    b.box((0, 0, 0.005), (0.98, 0.98, 0.05), "soil", None, 0.004)
    steps = 6
    for y in RIDGES:
        rows = []
        for i in range(steps + 1):
            x = -0.48 + 0.96 * i / steps
            wave = b.rng.uniform(-0.012, 0.012)
            rows.append([b.bm.verts.new((x, y + dy + wave, z + (b.rng.uniform(-0.008, 0.008) if z > 0.03 else 0)))
                         for dy, z in ((-0.15, 0.02), (-0.05, TOP), (0.05, TOP), (0.15, 0.02))])
        for near, far in zip(rows, rows[1:]):
            for k in range(3):
                b.face((near[k], far[k], far[k + 1], near[k + 1]), "soil_top" if k == 1 else "soil")
        b.face(list(reversed(rows[0])), "soil")
        b.face(rows[-1], "soil")
    return b.finish()


def leaf(b, root, angle, length, lift, width, material):
    """Лист из двух граней, видимых с обеих сторон."""
    out = Vector((math.cos(angle), math.sin(angle), 0))
    side = Vector((-out.y, out.x, 0)) * width
    middle = root + out * length * 0.55 + Vector((0, 0, lift))
    tip = root + out * length + Vector((0, 0, lift * 0.75))
    for flip in (False, True):
        v = [b.bm.verts.new(p) for p in (root, middle - side, tip, middle + side)]
        b.face(tuple(reversed(v)) if flip else tuple(v), material)


def crop_sprouts():
    b = Builder("crop_sprouts", 92)
    for place in plants():
        turn = b.rng.uniform(0, math.pi)
        for k in range(2):
            leaf(b, place, turn + k * math.pi, 0.090, 0.075, 0.028, "sprout")
    return b.finish()


def crop_leaves():
    b = Builder("crop_leaves", 93)
    for place in plants():
        turn = b.rng.uniform(0, math.tau)
        for k in range(5):
            leaf(b, place, turn + math.tau * k / 5, b.rng.uniform(0.13, 0.17), b.rng.uniform(0.13, 0.20),
                 0.040, "turnip_leaf_top" if k % 2 else "turnip_leaf")
    return b.finish()


def turnip(b, center, size, turn=None):
    """Корнеплод: белёсый низ, лиловая макушка."""
    turn = turn or Matrix.Identity(3)
    sides = 6
    loops = []
    for z, radius in ((-0.55, 0.45), (0.0, 1.0), (0.45, 0.72)):
        loops.append([b.bm.verts.new(center + turn @ Vector((
            radius * size * math.cos(math.tau * k / sides),
            radius * size * math.sin(math.tau * k / sides), z * size))) for k in range(sides)])
    for row, (low, high) in enumerate(zip(loops, loops[1:])):
        for k in range(sides):
            n = (k + 1) % sides
            b.face((low[k], low[n], high[n], high[k]), "turnip_top" if row else "turnip")
    b.face(list(reversed(loops[0])), "turnip")
    b.face(loops[-1], "turnip_top")


def crop_roots():
    """Спелая репа выглядывает из земли."""
    b = Builder("crop_roots", 94)
    for place in plants():
        turnip(b, place + Vector((0, 0, 0.025)), b.rng.uniform(0.058, 0.072))
    return b.finish()


def turnip_crate():
    """Ящик с репой: лежит на складе."""
    b = Builder("turnip_crate", 95)
    b.box((0, 0, 0.02), (0.44, 0.32, 0.03), "timber")
    for side in (-1, 1):
        for z in (0.075, 0.165):
            b.box((0, side * 0.165, z), (0.48, 0.022, 0.075), "planks", None, 0.003)
            b.box((side * 0.225, 0, z), (0.022, 0.33, 0.075), "planks_dark", None, 0.003)
        for end in (-1, 1):
            b.box((side * 0.215, end * 0.155, 0.11), (0.035, 0.035, 0.22), "timber")
    for x in (-0.14, -0.005, 0.13):
        for y in (-0.085, 0.08):
            tilt = Matrix.Rotation(b.rng.uniform(-0.9, 0.9), 3, "X")
            turnip(b, Vector((x, y, 0.185)) + b.jitter(0.015), b.rng.uniform(0.066, 0.078), tilt)
    turnip(b, Vector((0.02, 0.0, 0.265)), 0.074, Matrix.Rotation(0.5, 3, "Y"))
    return b.finish()


def sample():
    """Для картинки: пустая грядка, ростки, листья и спелая репа."""
    scene = bpy.context.scene.collection
    parts = {name: bpy.data.objects[name] for name in
             ("crop_plot", "crop_sprouts", "crop_leaves", "crop_roots", "turnip_crate")}
    rows = (("crop_plot",), ("crop_plot", "crop_sprouts"), ("crop_plot", "crop_leaves"),
            ("crop_plot", "crop_leaves", "crop_roots"), ("turnip_crate",))
    for i, names in enumerate(rows):
        for name in names:
            copy = parts[name].copy()
            copy.location = ((i - 2) * 1.1, -3.2, 1.2)
            scene.objects.link(copy)
    for part in parts.values():
        part.hide_render = True


run("crops", [crop_plot, crop_sprouts, crop_leaves, crop_roots, turnip_crate], sample)
