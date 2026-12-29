#version 450
#extension GL_GOOGLE_include_directive : require

// Огонь: ящик, внутри которого fire.frag считает пламя, и искры над ним.
// Вершинных буферов нет, всё получается из номера вершины.

#include "globals.glsl"
#include "noise.glsl"

layout(push_constant) uniform Push {
    vec4 place; // xyz: основание пламени, w: радиус
    vec4 shape; // x: высота, y: случайное число, z: сила 0..1, w: открыт ли ветру
} push;

layout(location = 0) out vec3 out_position;
layout(location = 1) out vec2 out_spark;   // место внутри искры, от -1 до 1
layout(location = 2) flat out float out_heat; // яркость искры, а у пламени -1

const int BOX_VERTICES = 36;
// Ящик шире самого пламени: языки гуляют.
const vec2 BOX = vec2(1.5, 1.12);

const int FACES[36] = int[](
    0, 2, 3, 0, 3, 1,  4, 5, 7, 4, 7, 6,  0, 1, 5, 0, 5, 4,
    2, 6, 7, 2, 7, 3,  0, 4, 6, 0, 6, 2,  1, 3, 7, 1, 7, 5);
const vec2 CORNERS[6] = vec2[](
    vec2(-1, -1), vec2(1, -1), vec2(1, 1), vec2(-1, -1), vec2(1, 1), vec2(-1, 1));

void main() {
    float radius = push.place.w;
    float height = push.shape.x;
    out_spark = vec2(0.0);
    if (gl_VertexIndex < BOX_VERTICES) {
        int corner = FACES[gl_VertexIndex];
        vec3 unit = vec3(corner & 1, (corner >> 1) & 1, (corner >> 2) & 1);
        vec3 size = vec3(2.0 * radius * BOX.x, height * BOX.y, 2.0 * radius * BOX.x);
        out_position = push.place.xyz + (unit - vec3(0.5, 0.0, 0.5)) * size;
        out_heat = -1.0;
        gl_Position = globals.view_proj * vec4(out_position, 1.0);
        return;
    }

    // Искра: вылетает из огня, поднимается, вихляя, и гаснет. Потом на её
    // месте рождается следующая, уже в другой точке.
    int number = (gl_VertexIndex - BOX_VERTICES) / 6;
    float time = globals.camera.w;
    float seed = push.shape.y * 71.0 + float(number) * 13.7;
    float life = 0.9 + 1.1 * hash(vec2(seed, 1.0));
    float turn = time / life + hash(vec2(seed, 2.0));
    float age = fract(turn);
    vec2 chance = vec2(seed + floor(turn) * 3.1, 5.0);
    float angle = 6.283 * hash(chance);
    float away = radius * 0.6 * hash(chance + 7.0);
    vec3 position = push.place.xyz + vec3(cos(angle) * away, height * 0.15, sin(angle) * away);
    position.y += height * (1.9 * age - 0.5 * age * age) * (0.7 + 0.6 * hash(chance + 3.0));
    float sway = age * radius * 1.3;
    position.x += sin(age * 9.0 + angle * 3.0) * sway * 0.5;
    position.z += cos(age * 7.0 + angle * 5.0) * sway * 0.5;
    position.xz += globals.wind.xy * globals.wind.z * push.shape.w * age * age * 0.8;

    // Не все места заняты: искры летят вразнобой, а у слабого огня реже.
    bool is_alive = hash(chance + 11.0) < 0.55 * push.shape.z;
    out_heat = is_alive ? (1.0 - age) * smoothstep(0.0, 0.08, age) : 0.0;
    float size = is_alive ? (0.006 + 0.010 * hash(chance + 9.0)) * (0.6 + radius) : 0.0;
    // Квадратик лицом к камере.
    vec3 look = normalize(position - globals.camera.xyz);
    vec3 right = normalize(cross(look, vec3(0.0, 1.0, 0.0)));
    vec3 up = cross(right, look);
    out_spark = CORNERS[(gl_VertexIndex - BOX_VERTICES) % 6];
    out_position = position + (right * out_spark.x + up * out_spark.y) * size;
    gl_Position = globals.view_proj * vec4(out_position, 1.0);
}
