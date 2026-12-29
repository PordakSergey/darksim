#version 450
#extension GL_GOOGLE_include_directive : require

// Вершинный шейдер: выполняется для каждой вершины каждого объекта.
// Задача: перевести вершину из координат модели в координаты экрана.

#include "globals.glsl"
#include "wind.glsl"
#include "noise.glsl"
#include "foliage.glsl"

// Данные вершины (одинаковы для всех копий меша).
layout(location = 0) in vec3 in_position;
layout(location = 1) in vec3 in_normal;
layout(location = 2) in vec4 in_color; // rgb: цвет, a: свечение (1 всегда, -1 в темноте)

// Данные объекта (инстанса). mat4 занимает четыре location подряд: 3, 4, 5, 6.
layout(location = 3) in mat4 in_model;
layout(location = 7) in vec4 in_tint; // rgb: оттенок, a: 1, если окно горит
layout(location = 8) in vec4 in_overlay; // rgb: цвет выделения, a: сила
layout(location = 9) in float in_flexibility; // насколько гнётся на ветру
layout(location = 10) in float in_surface; // 0 обычный объект, 1 земля, 2 трава, 3 призрак, 4 на улице, 5 крыша
layout(location = 11) in vec3 in_leaf; // листва, см. foliage.glsl

// Вид сверху: какие клетки закрыты полом или стеной.
layout(set = 0, binding = 3) uniform sampler2D cover_map;

layout(location = 0) out vec3 out_normal;
layout(location = 1) out vec3 out_color;
layout(location = 2) out float out_glow;
layout(location = 3) out vec4 out_overlay;
layout(location = 4) out float out_distance;
layout(location = 5) out vec3 out_position;
layout(location = 6) out float out_surface;
layout(location = 7) out vec3 out_leaf;
layout(location = 8) out vec3 out_season;

// Издалека травинка тоньше пикселя и только рябит. Поэтому с расстоянием трава
// опускается в землю и к концу исчезает совсем.
// Конец совпадает с FADE_END в src/render/grass.rs: дальше траву не рисуем.
const float GRASS_FADE_START = 38.0;
const float GRASS_FADE_END = 80.0;

void main() {
    vec4 position = in_model * vec4(in_position, 1.0);
    out_surface = in_surface;
    out_leaf = in_leaf;
    out_season = leaf_season(globals.weather, in_model[3].xyz);
    if (in_surface > 1.5 && in_surface < 2.5) {
        vec3 root = in_model[3].xyz;
        float fade = smoothstep(GRASS_FADE_END, GRASS_FADE_START,
            distance(globals.camera.xyz, root));
        // Под постройкой пучок сжимается в точку.
        ivec2 tile = ivec2(floor(root.xz));
        float cover = texelFetch(cover_map, tile, 0).r * 255.0;
        float open = cover > 175.0 ? 0.0 : 1.0;
        // Под снегом видны только верхушки. В комнате (150) снега нет.
        if (cover < 125.0) {
            fade *= 1.0 - 0.60 * globals.weather.x;
        }
        position.xyz = root + (position.xyz - root) * vec3(open, fade * open, open);
    }
    position.xyz = apply_wind(position.xyz, in_model[3].xyz, in_flexibility, globals.wind);
    gl_Position = globals.view_proj * position;
    out_position = position.xyz;

    // Если объект растянут неравномерно, нормаль нельзя просто умножить на матрицу:
    // она перестанет быть перпендикулярна поверхности. Делим на квадрат масштаба
    // по каждой оси. Это верно для «перенос * поворот * масштаб».
    mat3 m = mat3(in_model);
    vec3 scale_squared = vec3(dot(m[0], m[0]), dot(m[1], m[1]), dot(m[2], m[2]));
    out_normal = m * (in_normal / scale_squared);

    out_color = in_color.rgb * in_tint.rgb;
    // Погасшее окно остаётся чуть отрицательным: шейдеру важно, что это окно.
    out_glow = in_color.a < 0.0 ? min(in_color.a * in_tint.a, -1e-3) : in_color.a;
    out_overlay = in_overlay;
    // После перспективы в w лежит расстояние от камеры вдоль взгляда.
    out_distance = gl_Position.w;
}
