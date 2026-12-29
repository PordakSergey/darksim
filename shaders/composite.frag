#version 450

// Последний шаг: сцена плюс ореол, результат идёт в окно.

layout(set = 0, binding = 0) uniform sampler2D scene;
layout(set = 1, binding = 0) uniform sampler2D bloom;

layout(location = 0) in vec2 in_uv;
layout(location = 0) out vec4 out_color;

const float BLOOM_STRENGTH = 0.55;

void main() {
    vec3 color = texture(scene, in_uv).rgb + texture(bloom, in_uv).rgb * BLOOM_STRENGTH;
    // Монитор не покажет ярче 1. Уменьшаем все каналы вместе, иначе
    // фиолетовый превратился бы в розовый.
    color /= max(max(color.r, max(color.g, color.b)), 1.0);
    out_color = vec4(color, 1.0);
}
