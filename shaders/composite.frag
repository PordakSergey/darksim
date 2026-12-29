#version 450
#extension GL_GOOGLE_include_directive : require

// Последний шаг: сцена плюс ореол, результат идёт в окно.

layout(set = 0, binding = 0) uniform sampler2D scene;
layout(set = 1, binding = 0) uniform sampler2D bloom;

layout(push_constant) uniform Push {
    float smoothing; // 1: сглаживать края
    float heat;      // сила жары, от 0 до 1
    float seconds;
} push;

#include "smoothing.glsl"

layout(location = 0) in vec2 in_uv;
layout(location = 0) out vec4 out_color;

const float BLOOM_STRENGTH = 0.55;

// Марево: в жару горячий воздух поднимается и чуть искажает картинку. Вверху
// экрана даль, там его больше.
vec2 heat_haze(vec2 uv) {
    float rise = uv.y * 150.0 + push.seconds * 4.5;
    float bend = sin(rise + 2.5 * sin(uv.x * 19.0 + push.seconds * 0.8));
    float gusts = 0.5 + 0.5 * sin(uv.x * 43.0 + uv.y * 29.0 - push.seconds * 1.3);
    return vec2(bend * gusts * push.heat * mix(0.0011, 0.0003, uv.y), 0.0);
}

void main() {
    vec2 uv = in_uv + heat_haze(in_uv);
    vec2 place = push.smoothing > 0.5 ? smoothed_place(uv) : uv;
    vec3 color = textureLod(scene, place, 0.0).rgb + texture(bloom, in_uv).rgb * BLOOM_STRENGTH;
    // Монитор не покажет ярче 1. Уменьшаем все каналы вместе, иначе
    // фиолетовый превратился бы в розовый.
    color /= max(max(color.r, max(color.g, color.b)), 1.0);
    out_color = vec4(color, 1.0);
}
