#version 450
#extension GL_GOOGLE_include_directive : require

// Клуб дыма: мягкое пятно с рваными краями, освещённое небом и солнцем.

#include "globals.glsl"
#include "noise.glsl"

layout(location = 0) in vec2 in_uv;
layout(location = 1) flat in vec4 in_puff;

// rgb: цвет, умноженный на густоту, a: густота.
layout(location = 0) out vec4 out_color;

const vec3 SMOKE_COLOR = vec3(0.135, 0.135, 0.150);
// На морозе в дыму замерзает пар, он белый и плотный. Иначе на снегу его не
// было бы видно.
const vec3 FROSTY_COLOR = vec3(0.50, 0.51, 0.54);
// Даже свежий дым просвечивает: за ним должно быть видно игру.
const float THICKEST = 0.85;

void main() {
    float away = length(in_uv);
    if (away >= 1.0) {
        discard;
    }
    // Каждый клуб завивается по-своему и медленно поворачивается.
    float turn = in_puff.y * 2.4 + in_puff.x * 1.6;
    mat2 spin = mat2(cos(turn), sin(turn), -sin(turn), cos(turn));
    vec2 inside = spin * in_uv * 1.5 + in_puff.y * 7.3;
    float curls = patches(inside + in_puff.x * 0.8);
    float dense = smoothstep(1.0, 0.15, away + (curls - 0.5) * 0.75);
    dense *= 0.55 + 0.75 * curls;
    float alpha = clamp(dense * in_puff.z * THICKEST, 0.0, 1.0);
    if (alpha < 0.003) {
        discard;
    }

    // Сторона к солнцу светлее: клуб считаем шаром.
    float height = sqrt(max(1.0 - away * away, 0.0));
    vec3 light = globals.ambient.rgb + globals.sun_color.rgb * (0.30 + 0.25 * height);
    vec3 color = mix(SMOKE_COLOR, FROSTY_COLOR, globals.weather.x) * light;
    // Над костром дым снизу подсвечен огнём.
    color += vec3(1.10, 0.36, 0.07) * in_puff.w;
    out_color = vec4(color * alpha, alpha);
}
