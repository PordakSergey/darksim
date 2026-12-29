#version 450

// Ореол, шаг 2: увеличить обратно и прибавить к картинке покрупнее.
// В сумме яркая середина остаётся чёткой, а вокруг неё широкое мягкое сияние.

layout(set = 0, binding = 0) uniform sampler2D source;

layout(push_constant) uniform Push {
    vec2 texel; // размер пикселя source
} push;

layout(location = 0) in vec2 in_uv;
layout(location = 0) out vec4 out_color;

vec3 read(float x, float y) {
    return texture(source, in_uv + vec2(x, y) * push.texel).rgb;
}

void main() {
    vec3 sum = read(-1.0, 0.0) + read(1.0, 0.0) + read(0.0, -1.0) + read(0.0, 1.0);
    sum += 2.0 * (read(-0.5, -0.5) + read(0.5, -0.5) + read(-0.5, 0.5) + read(0.5, 0.5));
    out_color = vec4(sum / 12.0, 1.0);
}
