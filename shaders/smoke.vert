#version 450
#extension GL_GOOGLE_include_directive : require

// Дым: клубы один за другим поднимаются из трубы, растут и уходят по ветру.
// Вершинных буферов нет, место клуба получается из его номера и времени.

#include "globals.glsl"
#include "noise.glsl"

layout(push_constant) uniform Push {
    vec4 place; // xyz: откуда идёт, w: густота 0..1
    vec4 shape; // x: случайное число, y: 1 над открытым огнём, 0 из трубы
} push;

layout(location = 0) out vec2 out_uv;       // место внутри клуба, от -1 до 1
layout(location = 1) flat out vec4 out_puff; // x: возраст, y: номер, z: густота, w: отсвет огня

// Совпадает с PUFFS в src/render/smoke.rs.
const int PUFFS = 30;
// Сколько секунд живёт клуб.
const float LIFE = 8.0;

const vec2 CORNERS[6] = vec2[](
    vec2(-1, -1), vec2(1, -1), vec2(1, 1), vec2(-1, -1), vec2(1, 1), vec2(-1, 1));

void main() {
    int index = gl_VertexIndex / 6;
    // Новый клуб рождается через равные промежутки. Молодые рисуются первыми:
    // камера смотрит сверху, и старые, высокие, ближе к ней.
    float births = globals.camera.w * float(PUFFS) / LIFE + push.shape.x * 97.0;
    float number = floor(births) - float(index);
    float age = (float(index) + fract(births)) / float(PUFFS);
    vec2 chance = vec2(mod(number, 512.0), push.shape.x * 61.0);

    // Горячий дым сперва быстро идёт вверх, потом остывает и медленнее.
    float seconds = age * LIFE;
    vec3 position = push.place.xyz;
    position.y += 4.6 * (1.0 - exp(-seconds * 0.24));
    // Чем выше, тем сильнее его несёт ветром.
    float carried = seconds * seconds / (seconds + 1.6);
    position.xz += globals.wind.xy * (0.10 + 0.36 * globals.wind.z) * carried;
    // И понемногу разбрасывает.
    vec2 stray = vec2(hash(chance), hash(chance + 3.0)) - 0.5;
    position.xz += stray * (0.08 + 0.95 * age);
    position.y += (hash(chance + 5.0) - 0.5) * 0.7 * age;

    float size = mix(0.13, 0.95, pow(age, 0.8)) * (0.8 + 0.4 * hash(chance + 7.0));
    float thick = smoothstep(0.0, 0.06, age) * pow(1.0 - age, 1.2) * push.place.w;
    // Клуб у самой камеры закрыл бы весь экран.
    thick *= smoothstep(2.5, 6.0, distance(position, globals.camera.xyz));

    vec3 look = normalize(position - globals.camera.xyz);
    vec3 right = normalize(cross(look, vec3(0.0, 1.0, 0.0)));
    vec3 up = cross(right, look);
    out_uv = CORNERS[gl_VertexIndex % 6];
    out_puff = vec4(age, mod(number, 512.0), thick, push.shape.y * exp(-age * 9.0));
    gl_Position = globals.view_proj * vec4(position + (right * out_uv.x + up * out_uv.y) * size, 1.0);
}
