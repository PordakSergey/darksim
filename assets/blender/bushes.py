"""Ягодный куст. Ягоды отдельной моделью: игра прячет их, когда они съедены.

Запуск (путь к Blender записан в AGENTS.md):
    blender --background --factory-startup --python assets/blender/bushes.py
    ... --python assets/blender/bushes.py -- --preview <папка>   # ещё и картинка
"""

import math
import random
import sys
from pathlib import Path

import bmesh
import bpy
from mathutils import Matrix, Vector

# Blender не ищет модули рядом со скриптом, подсказываем ему папку.
sys.path.insert(0, str(Path(__file__).resolve().parent))
sys.dont_write_bytecode = True
from common import run  # noqa: E402
from foliage import FoliageBuilder  # noqa: E402

# Комки листвы: середина и радиус. По ним же расставлены ягоды.
CLUMPS = [
    (Vector((0.00, 0.02, 0.27)), 0.23),
    (Vector((-0.20, -0.05, 0.18)), 0.17),
    (Vector((0.19, -0.09, 0.17)), 0.17),
    (Vector((0.08, 0.20, 0.19)), 0.16),
    (Vector((-0.12, 0.17, 0.17)), 0.14),
]


class BushBuilder(FoliageBuilder):
    def blob(self, center, radius, subdivisions, wobble, choose):
        """Гранёный шар. `choose` выбирает материал по нормали грани."""
        made = bmesh.ops.create_icosphere(
            self.bm, subdivisions=subdivisions, radius=radius, matrix=Matrix.Translation(center))
        for vert in made["verts"]:
            vert.co += self.jitter(wobble)
        for face in {face for vert in made["verts"] for face in vert.link_faces}:
            face.normal_update()
            face.material_index = self.material(choose(face.normal))


def berry_bush():
    b = BushBuilder("berry_bush", 5)

    for center, radius in CLUMPS:
        b.clump(center, radius, 1.0, ("leaves_dark", "leaves", "leaves_top"), core=0.80,
                twigs="bark", root=Vector((center.x * 0.4, center.y * 0.4, 0.03)))
    # Голые прутья торчат из листвы: куст старый.
    for angle in (0.4, 2.3, 4.0, 5.3):
        out = Vector((math.cos(angle), math.sin(angle), 0))
        points = b.crooked_path(Vector((0, 0, -0.03)), out + Vector((0, 0, 1.3)), 0.52, 3, 0.25)
        b.tube(points, [0.018, 0.013, 0.009], 3, "bark")
    return b.finish()


def berries():
    b = BushBuilder("berries", 6)
    rng = random.Random(11)
    for center, radius in CLUMPS:
        for _ in range(6):
            angle, up = rng.uniform(0, math.tau), rng.uniform(0.05, 0.85)
            flat = math.sqrt(1 - up * up)
            out = Vector((math.cos(angle) * flat, math.sin(angle) * flat, up))
            place = center + out * radius * 1.02
            # Ягода внутри соседнего комка всё равно не видна.
            if any((place - other).length < r for other, r in CLUMPS if other != center):
                continue
            b.blob(place, rng.uniform(0.030, 0.041), 1, 0.0, lambda _: "berry")
    return b.finish()


def sample():
    """Для картинки: спелый куст и голый."""
    bush, fruit = bpy.data.objects["berry_bush"], bpy.data.objects["berries"]
    scene = bpy.context.scene.collection
    for x, parts in ((-0.7, (bush, fruit)), (0.7, (bush,))):
        for part in parts:
            copy = part.copy()
            copy.location = (x, -4.2, 2.1)
            scene.objects.link(copy)
    bush.hide_render = fruit.hide_render = True


run("bushes", [berry_bush, berries], sample)
