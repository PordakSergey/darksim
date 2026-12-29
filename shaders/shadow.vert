#version 450
#extension GL_GOOGLE_include_directive : require

// Карта теней: сцена глазами солнца. Цвет не нужен, видеокарта сама запишет
// глубину, то есть расстояние от солнца до ближайшей поверхности.

#include "wind.glsl"
#include "noise.glsl"
#include "foliage.glsl"

layout(location = 0) in vec3 in_position;
layout(location = 3) in mat4 in_model;
layout(location = 9) in float in_flexibility;
layout(location = 11) in vec3 in_leaf;

// Нужно только листве, см. shadow_foliage.frag.
layout(location = 0) out vec3 out_leaf;
layout(location = 1) out vec3 out_season;

layout(push_constant) uniform Push {
    mat4 sun_view_proj;
    vec4 wind;
    vec4 weather;
} push;

void main() {
    out_leaf = in_leaf;
    out_season = leaf_season(push.weather, in_model[3].xyz);
    vec3 position = (in_model * vec4(in_position, 1.0)).xyz;
    position = apply_wind(position, in_model[3].xyz, in_flexibility, push.wind);
    gl_Position = push.sun_view_proj * vec4(position, 1.0);
    // Призрак тени не отбрасывает: уводим его за дальнюю границу.
    if (in_flexibility < 0.0) {
        gl_Position = vec4(0.0, 0.0, 2.0, 1.0);
    }
}
