#version 450
#extension GL_GOOGLE_include_directive : require

// Карта теней для листвы: отбрасывает просветы между листьями. Остальным
// моделям этот шейдер не нужен, у них тень рисуется быстрее, без него.

#include "noise.glsl"
#include "foliage.glsl"

layout(location = 0) in vec3 in_leaf;
layout(location = 1) in vec3 in_season;

void main() {
    float pixel = max(length(dFdx(in_leaf.xy)), length(dFdy(in_leaf.xy)));
    if (in_leaf.z > 0.5 && foliage(in_leaf, pixel, in_season.x).x <= 0.0) {
        discard;
    }
}
