#version 450
#extension GL_GOOGLE_include_directive : require

// Пламя. Луч от камеры проходит сквозь ящик, и в каждой точке по пути мы
// спрашиваем: горит ли здесь и насколько жарко. Поэтому огонь объёмный и
// одинаково хорош сбоку и сверху.

#include "globals.glsl"
#include "noise.glsl"

layout(push_constant) uniform Push {
    vec4 place;
    vec4 shape;
} push;

layout(location = 0) in vec3 in_position;
layout(location = 1) in vec2 in_spark;
layout(location = 2) flat in float in_heat;

// rgb: цвет, уже умноженный на плотность, a: плотность. Она же сила свечения,
// по которой строится ореол.
layout(location = 0) out vec4 out_color;

const vec2 BOX = vec2(1.5, 1.12);
const int STEPS = 30;

// Шум в объёме: из плоского, сдвигая слои.
float noise3(vec3 p) {
    float layer = floor(p.y);
    float t = fract(p.y);
    t = t * t * (3.0 - 2.0 * t);
    vec2 shift = vec2(37.0, 17.0);
    return mix(noise(p.xz + shift * layer), noise(p.xz + shift * (layer + 1.0)), t);
}

// Насколько глубоко точка внутри пламени: больше нуля внутри. `p`: x и z в
// радиусах от середины, y от 0 внизу до 1 вверху.
float flame(vec3 p, float time) {
    float seed = push.shape.y * 50.0;
    // Языки извиваются, и чем выше, тем сильнее. На ветру огонь клонится.
    vec3 drift = vec3(p.x * 0.7, p.y * 1.6 - time * 1.5, p.z * 0.7) + seed;
    vec2 bend = vec2(noise3(drift), noise3(drift + 19.0)) - 0.5;
    p.xz -= bend * 1.5 * p.y;
    p.xz -= globals.wind.xy * globals.wind.z * push.shape.w * p.y * p.y * 0.55;

    // Отдельные языки: шум едет вверх и рвёт края.
    vec3 q = vec3(p.x * 2.0, p.y * 2.6 - time * 2.6, p.z * 2.0) + seed;
    float tongues = 0.65 * noise3(q) + 0.35 * noise3(q * 2.1 + 7.0);

    // Капля: у дров шире всего, кверху сходит на нет.
    float width = 0.78 * pow(max(1.0 - p.y, 0.0), 0.75) * smoothstep(-0.12, 0.16, p.y);
    return width - length(p.xz) + (tongues - 0.56) * (0.35 + 0.95 * p.y);
}

void main() {
    if (in_heat >= 0.0) {
        // Искра: яркая точка с мягким краем.
        float glow = max(1.0 - dot(in_spark, in_spark), 0.0) * in_heat;
        if (glow <= 0.0) {
            discard;
        }
        out_color = vec4(vec3(3.2, 1.25, 0.28) * glow, glow);
        return;
    }

    float radius = push.place.w;
    float height = push.shape.x;
    vec3 eye = globals.camera.xyz;
    vec3 ray = normalize(in_position - eye);
    vec3 low = push.place.xyz - vec3(radius * BOX.x, 0.0, radius * BOX.x);
    vec3 high = push.place.xyz + vec3(radius * BOX.x, height * BOX.y, radius * BOX.x);
    // Где луч входит в ящик и где выходит.
    vec3 a = (low - eye) / ray;
    vec3 b = (high - eye) / ray;
    vec3 near = min(a, b);
    vec3 far = max(a, b);
    float enter = max(near.x, max(near.y, near.z));
    float leave = min(far.x, min(far.y, far.z));
    // Рисуем только на передних гранях, иначе огонь наложился бы дважды.
    if (leave <= enter || distance(eye, in_position) > enter + 0.002 * enter) {
        discard;
    }

    float time = globals.camera.w;
    float power = push.shape.z;
    float stride = (leave - enter) / float(STEPS);
    // Сдвиг начала в каждом пикселе свой: без него видны были бы слои.
    float start = fract(52.98 * fract(dot(gl_FragCoord.xy, vec2(0.0671, 0.00584))));
    vec3 color = vec3(0.0);
    float through = 1.0; // какая доля света ещё проходит насквозь
    for (int i = 0; i < STEPS && through > 0.03; i++) {
        vec3 place = eye + ray * (enter + (float(i) + start) * stride);
        vec3 p = (place - push.place.xyz) / vec3(radius, height * (0.45 + 0.55 * power), radius);
        if (p.y >= 1.0) {
            continue;
        }
        float depth = flame(p, time);
        if (depth <= 0.0) {
            continue;
        }
        float dense = smoothstep(0.0, 0.30, depth) * (1.0 - smoothstep(0.60, 1.0, p.y));
        // Жарче всего в глубине и у дров, на краях и концах языков остывает.
        float heat = clamp(depth * 1.7 + 0.30 * (1.0 - p.y) - 0.05, 0.0, 1.0);
        vec3 glow = mix(vec3(1.00, 0.10, 0.015), vec3(2.50, 0.80, 0.10), smoothstep(0.0, 0.45, heat));
        glow = mix(glow, vec3(3.60, 2.75, 1.25), smoothstep(0.45, 0.95, heat));
        float blocked = 1.0 - exp(-dense * stride / radius * 3.4);
        color += through * blocked * glow;
        through *= 1.0 - blocked;
    }
    float filled = 1.0 - through;
    if (filled < 0.004) {
        discard;
    }
    out_color = vec4(color, filled);
}
