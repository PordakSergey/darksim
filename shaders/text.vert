#version 450

// Текст: каждая буква это прямоугольник из двух треугольников.
// Углы получаются из номера вершины, всё остальное одинаково для буквы.

layout(location = 0) in vec4 in_rect;  // xy: левый верхний угол, zw: размер, пиксели
layout(location = 1) in vec4 in_uv;    // то же самое, но место буквы в атласе (0..1)
layout(location = 2) in vec4 in_color; // rgb и непрозрачность

layout(push_constant) uniform Push {
    vec2 screen; // размер окна в пикселях
} push;

layout(location = 0) out vec2 out_uv;
layout(location = 1) out vec4 out_color;

const vec2 CORNERS[6] = vec2[](
    vec2(0, 0), vec2(1, 0), vec2(1, 1),
    vec2(0, 0), vec2(1, 1), vec2(0, 1)
);

void main() {
    vec2 corner = CORNERS[gl_VertexIndex];
    vec2 pixel = in_rect.xy + corner * in_rect.zw;
    gl_Position = vec4(pixel / push.screen * 2.0 - 1.0, 0.0, 1.0);
    out_uv = in_uv.xy + corner * in_uv.zw;
    out_color = in_color;
}
