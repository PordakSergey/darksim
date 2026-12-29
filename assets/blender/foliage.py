"""Листва и хвоя: тёмная сердцевина и карточки вокруг неё.

Карточка это плоский прямоугольник. Сами листья и хвоинки в ней вырезает
шейдер (shaders/foliage.glsl), здесь задаётся только место на карточке:
- u: поперёк, от 0 до 1, плюс удвоенный номер карточки (с единицы). По номеру
  шейдер делает карточки непохожими и отличает их от сердцевины;
- v: вдоль, 0 у ветки, 1 на конце лапы.
Что вырезать, хвою или листья, игра решает по имени материала
(см. leaf_shape в src/render/model.rs).

Нормали у листвы не от граней, а от всей кроны: тогда она освещена как мягкий
объём, и плоскостей не видно.
"""

import math

import bmesh
from mathutils import Matrix, Vector

from common import Builder


class FoliageBuilder(Builder):
    def __init__(self, name, seed):
        super().__init__(name, seed)
        self.uv = self.bm.loops.layers.uv.new("UVMap")
        # Нормаль угла. Нулевая: взять от грани.
        self.soft = self.bm.loops.layers.float_vector.new("soft")
        self.cards = 0

    def card(self, root, along, side, width, material, normal, sag=0.0):
        """Карточка от `root` вдоль `along`. `normal(точка)` задаёт свет,
        `sag`: насколько провисает конец."""
        self.cards += 1
        middle = root + along * 0.5 + Vector((0, 0, sag * 0.35))
        end = root + along - Vector((0, 0, sag))
        rows = [[self.bm.verts.new(at + side * width * k) for k in (-0.5, 0.5)]
                for at in (root, middle, end)]
        for i, (low, high) in enumerate(zip(rows, rows[1:])):
            face = self.bm.faces.new((low[0], low[1], high[1], high[0]))
            face.material_index = self.material(material)
            for loop, (u, v) in zip(face.loops, ((0, i), (1, i), (1, i + 1), (0, i + 1))):
                loop[self.uv].uv = (2 * self.cards + u, v / 2)
                loop[self.soft] = normal(loop.vert.co).normalized()

    def twigs(self, root, center, radius, flatness, material, count=4):
        """Веточки внутри кома: летом их не видно, зимой остаются только они."""
        turn = self.rng.uniform(0, math.tau)
        for k in range(count):
            angle = turn + math.tau * (k + self.rng.uniform(-0.25, 0.25)) / count
            up = self.rng.uniform(-0.1, 0.9)
            out = Vector((math.cos(angle), math.sin(angle), up * flatness)).normalized()
            tip = center + out * radius * self.rng.uniform(0.80, 1.05)
            bend = root.lerp(tip, 0.5) + self.jitter(radius * 0.14)
            self.tube([root, bend, tip], [0.013, 0.009], 3, material)
            side = bend + (out + self.jitter(0.8)).normalized() * radius * 0.55
            self.tube([bend, side], [0.008], 3, material)

    def clump(self, center, radius, flatness, names, cards=11, crown=None, core=0.74,
              twigs=None, root=None):
        """Ком листвы: снизу тёмный, сверху светлый. `crown`: середина всей
        кроны, от неё считается свет. `twigs`: из чего веточки внутри, `root`:
        откуда они растут."""
        if twigs:
            self.twigs(root or center, center, radius, flatness, twigs)
        dark, middle, top = names
        crown = crown or center
        squash = Matrix.Diagonal((1, 1, flatness, 1))
        turn = Matrix.Rotation(self.rng.uniform(0, math.tau), 4, "Z")

        def light(point):
            return (point - center).normalized() + (point - crown).normalized() * 0.6 \
                + Vector((0, 0, 0.35))

        def paint(up):
            return top if up > 0.55 else middle if up > -0.15 else dark

        made = bmesh.ops.create_icosphere(
            self.bm, subdivisions=1, radius=radius * core,
            matrix=Matrix.Translation(center) @ squash @ turn)
        for vert in made["verts"]:
            vert.co += self.jitter(radius * 0.10)
        for face in {face for vert in made["verts"] for face in vert.link_faces}:
            face.normal_update()
            # Сердцевину видно в просветах, поэтому она темнее.
            face.material_index = self.material(middle if face.normal.z > 0.6 else dark)
            for loop in face.loops:
                away = (loop.vert.co - center).normalized()
                loop[self.soft] = away
                # Не карточка (номера нет), а место на шаре: по нему шейдер
                # проедает дыры, когда листья опадают.
                loop[self.uv].uv = (math.atan2(away.y, away.x) / math.tau + 0.5,
                                    away.z * 0.5 + 0.5)
        # Карточки равномерно по шару: спираль из золотых углов.
        for k in range(cards):
            z = 1 - (2 * k + 1) / cards * 0.86
            angle = k * 2.39996 + self.rng.uniform(-0.3, 0.3)
            flat = math.sqrt(max(1 - z * z, 0))
            out = Vector((math.cos(angle) * flat, math.sin(angle) * flat, z))
            spot = center + Vector((out.x, out.y, out.z * flatness)) * radius * 0.70
            facing = (out + self.jitter(0.38)).normalized()
            along = facing.orthogonal().normalized()
            along.rotate(Matrix.Rotation(self.rng.uniform(0, math.tau), 3, facing))
            side = along.cross(facing).normalized()
            size = radius * self.rng.uniform(1.25, 1.50)
            self.card(spot - along * size / 2, along * size, side, size, paint(z), light)

    def skirt(self, center, radius, height, points, material, tilt, dark=None):
        """Ярус еловых лап: они расходятся от ствола и провисают."""
        dark = dark or material

        def light(point):
            out = Vector((point.x - center.x, point.y - center.y, 0))
            return out.normalized() * 0.65 + Vector((0, 0, 0.8))

        # Тёмная сердцевина: сквозь ярус не должно быть видно землю.
        top = self.bm.verts.new(center + Vector((0, 0, height * 0.80)))
        under = self.bm.verts.new(center + Vector((0, 0, height * 0.25)))
        rim = []
        for k in range(7):
            angle = math.tau * k / 7
            offset = Vector((math.cos(angle), math.sin(angle), 0)) * radius * 0.56
            offset.rotate(tilt)
            rim.append(self.bm.verts.new(center + offset))
        for k in range(len(rim)):
            n = (k + 1) % len(rim)
            self.face((rim[k], rim[n], top), dark)
            self.bm.faces.ensure_lookup_table()
            for loop in self.bm.faces[-1].loops:
                loop[self.soft] = light(loop.vert.co).normalized()
            self.face((rim[n], rim[k], under), dark)
        # Два слоя лап: нижние длиннее, верхние короче и прикрывают просветы.
        turn = self.rng.uniform(0, math.tau)
        for layer, (count, reach, lift) in enumerate(((points + 1, 1.12, 0.30),
                                                      (points, 0.80, 0.66))):
            for k in range(count):
                angle = turn + math.tau * (k + 0.5 * layer + self.rng.uniform(-0.18, 0.18)) / count
                out = Vector((math.cos(angle), math.sin(angle), 0))
                length = radius * reach * self.rng.uniform(0.84, 1.14)
                side = Vector((-out.y, out.x, self.rng.uniform(-0.35, 0.35))).normalized()
                along = out * length
                along.rotate(tilt)
                root = center + Vector((0, 0, height * lift)) + out * radius * 0.03
                sag = height * self.rng.uniform(0.50, 0.80)
                self.card(root, along, side, length * 0.80, material, light, sag)

    def finish(self):
        obj = super().finish()
        mesh = obj.data
        soft = mesh.attributes["soft"].data
        normals = []
        for polygon in mesh.polygons:
            for index in polygon.loop_indices:
                own = Vector(soft[index].vector)
                normals.append(own if own.length > 0.5 else polygon.normal.copy())
        mesh.normals_split_custom_set(normals)
        mesh.attributes.remove(mesh.attributes["soft"])
        return obj
