#version 450

// Ореол, шаг 1: уменьшить картинку вдвое, слегка размыв.
// Повторив это несколько раз, получаем всё более широкое размытие.

layout(set = 0, binding = 0) uniform sampler2D source;

layout(push_constant) uniform Push {
    vec2 texel;     // размер пикселя source
    float only_glow; // 1 в самом первом проходе: взять только светящееся
} push;

layout(location = 0) in vec2 in_uv;
layout(location = 0) out vec4 out_color;

vec3 read(vec2 offset) {
    vec4 color = texture(source, in_uv + offset * push.texel);
    return color.rgb * mix(1.0, color.a, push.only_glow);
}

void main() {
    vec3 sum = read(vec2(0.0)) * 4.0;
    sum += read(vec2(-1.0, -1.0)) + read(vec2(1.0, -1.0));
    sum += read(vec2(-1.0, 1.0)) + read(vec2(1.0, 1.0));
    out_color = vec4(sum / 8.0, 1.0);
}
