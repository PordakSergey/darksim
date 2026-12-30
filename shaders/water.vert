#version 450
#extension GL_GOOGLE_include_directive : require

// Море: один огромный прямоугольник на высоте 0. Волны не поднимают
// поверхность, их рисует фрагментный шейдер наклоном нормалей.

#include "globals.glsl"

layout(location = 0) out vec3 out_position;
layout(location = 1) out float out_distance;

// Море продолжается далеко за край карты, чтобы не было видно, где оно кончается.
const float HALF_LENGTH = 1200.0;

const vec2 CORNERS[6] = vec2[](
    vec2(-1, -1), vec2(1, -1), vec2(1, 1),
    vec2(-1, -1), vec2(1, 1), vec2(-1, 1)
);

void main() {
    vec2 corner = globals.camera.xz + CORNERS[gl_VertexIndex] * HALF_LENGTH;
    // Море медленно дышит. На пологом пляже даже пара сантиметров заметно
    // двигает кромку воды.
    // Издалека этот сдвиг меньше пикселя, и кромка мерцала бы: с высоты море
    // спокойно.
    float swell = 0.022 * sin(globals.camera.w * 0.75);
    swell *= 1.0 - smoothstep(45.0, 100.0, globals.camera.y);
    out_position = vec3(corner.x, swell, corner.y);
    gl_Position = globals.view_proj * vec4(out_position, 1.0);
    out_distance = gl_Position.w;
}
