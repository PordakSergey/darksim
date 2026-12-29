#version 450
#extension GL_GOOGLE_include_directive : require

// Дождь: каждая капля это тонкая чёрточка вдоль падения. Вершинных буферов
// нет, место капли получается из её номера и времени.

#include "globals.glsl"
layout(set = 0, binding = 3) uniform sampler2D cover_map;
#include "noise.glsl"
#include "snow.glsl"

layout(push_constant) uniform Push {
    vec4 center; // xyz: куда смотрит камера, w: во сколько раз область шире
} push;

layout(location = 0) out vec2 out_uv; // x: поперёк от -1 до 1, y: вдоль от 0 до 1
layout(location = 1) flat out float out_alpha;

// Метры в секунду. Не зависит от ветра: иначе при его порывах капли прыгали бы.
const vec3 FALL = vec3(1.1, -9.0, 0.5);
const float WIDE = 24.0;
const float TALL = 11.0;

const vec2 CORNERS[6] = vec2[](
    vec2(-1, 0), vec2(1, 0), vec2(1, 1), vec2(-1, 0), vec2(1, 1), vec2(-1, 1));

void main() {
    float number = float(gl_VertexIndex / 6);
    float zoom = push.center.w;
    vec3 size = vec3(WIDE, TALL, WIDE) * zoom;
    vec3 chance = vec3(hash(vec2(number, 1.0)), hash(vec2(number, 2.0)), hash(vec2(number, 3.0)));
    float speed = sqrt(zoom) * (0.85 + 0.3 * hash(vec2(number, 4.0)));
    // Область едет за камерой, а сами капли на месте: вылетевшие за край
    // появляются с другой стороны.
    vec3 corner = vec3(push.center.x - size.x * 0.5, 0.0, push.center.z - size.z * 0.5);
    vec3 head = corner + mod(chance * size + FALL * speed * globals.camera.w - corner, size);

    vec3 along = normalize(FALL);
    float length_here = 0.42 * sqrt(zoom) * (0.7 + 0.6 * chance.x);
    vec3 look = normalize(head - globals.camera.xyz);
    float distance_here = distance(head, globals.camera.xyz);
    vec3 side = normalize(cross(look, along));
    // Не тоньше пикселя: иначе чёрточки рассыпались бы на точки.
    float width = max(0.006, distance_here * 0.00075);

    out_uv = CORNERS[gl_VertexIndex % 6];
    out_alpha = smoothstep(3.0, 9.0, distance_here);
    // Под крышей сухо, даже если её спрятали.
    if (is_sheltered(head.xz) && head.y < 3.5) {
        out_alpha = 0.0;
    }
    vec3 position = head + side * out_uv.x * width - along * out_uv.y * length_here;
    gl_Position = globals.view_proj * vec4(position, 1.0);
}
