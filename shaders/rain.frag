#version 450
#extension GL_GOOGLE_include_directive : require

// Капля дождя: полупрозрачная чёрточка цвета неба.

#include "globals.glsl"

layout(location = 0) in vec2 in_uv;
layout(location = 1) flat in float in_alpha;

// rgb: цвет, умноженный на густоту, a: густота.
layout(location = 0) out vec4 out_color;

void main() {
    // Хвост капли тает, края мягкие.
    float alpha = in_alpha * 0.34 * (1.0 - in_uv.y) * (1.0 - in_uv.x * in_uv.x);
    if (alpha < 0.004) {
        discard;
    }
    vec3 color = globals.ambient.rgb * 1.5 + globals.sun_color.rgb * 0.25;
    out_color = vec4(color * alpha, alpha);
}
