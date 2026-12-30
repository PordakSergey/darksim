// Свет и тени, общие для мира и воды. Подключать после globals.glsl.

// Карта теней. sampler2DShadow сам сравнивает глубину и возвращает долю света.
layout(set = 0, binding = 1) uniform sampler2DShadow shadow_map;
// Вид сверху, где отмечены стены (см. src/world/structures/light_mask.rs).
layout(set = 0, binding = 2) uniform sampler2D light_mask;

// С какого расстояния начинается туман и где он скрывает всё.
// В долях самого большого расстояния до камеры: на большой карте туман дальше.
// Ночная дымка и туман приближают его.
float fog_amount(float distance) {
    return smoothstep(0.80, 2.64, distance / globals.climate.w * (1.0 + 0.5 * globals.air.y));
}

// Доля солнечного света в точке: 0 в тени, 1 на свету.
float sun_visibility(vec3 place, vec3 normal) {
    // Отступаем от поверхности. Пиксель карты теней накрывает целый кусочек
    // земли, и без отступа поверхность отбрасывала бы тень сама на себя.
    vec3 position = place + normal * globals.to_sun.w * 1.5;
    vec3 sun_space = (globals.sun_view_proj * vec4(position, 1.0)).xyz;
    vec2 uv = sun_space.xy * 0.5 + 0.5;
    float depth = min(sun_space.z, 1.0);

    // Среднее по девяти соседним точкам даёт мягкий край.
    vec2 texel = 1.0 / vec2(textureSize(shadow_map, 0));
    float lit = 0.0;
    for (int y = -1; y <= 1; y++) {
        for (int x = -1; x <= 1; x++) {
            lit += texture(shadow_map, vec3(uv + vec2(x, y) * texel, depth));
        }
    }
    return lit / 9.0;
}

// Размер одного пикселя light_mask в метрах.
const float MASK_CELL = 0.25;

// Какая доля света доходит от источника: 0, если между ними стена.
// Проверяем только план сверху, высота не учитывается.
float light_passes(vec2 from, vec2 to) {
    float map_length = float(textureSize(light_mask, 0).x) * MASK_CELL;
    // Шаг меньше половины толщины стены, поэтому перескочить её нельзя.
    int steps = int(ceil(distance(from, to) / 0.2));
    float blocked = 0.0;
    for (int i = 0; i < steps; i++) {
        vec2 point = mix(from, to, (float(i) + 0.5) / float(steps));
        blocked = max(blocked, textureLod(light_mask, point / map_length, 0.0).r);
    }
    return 1.0 - blocked;
}

// Насколько свет «огибает» поверхность. Для крыши 0: огонь под ней иначе
// просвечивал бы наружу.
const float LIGHT_WRAP = 0.4;
// Предел яркости огней и магии.
const float LOCAL_LIMIT = 2.6;

// Свет от магии и факелов поблизости.
vec3 local_light(vec3 position, vec3 normal, float wrap) {
    vec3 total = vec3(0.0);
    for (uint i = 0; i < globals.light_count.x; i++) {
        Light light = globals.lights[i];
        vec3 to_light = light.position.xyz - position;
        float distance_squared = dot(to_light, to_light);
        float radius = light.position.w;
        // Плавно гаснет и на расстоянии radius становится ровно нулём.
        float fade = max(1.0 - distance_squared / (radius * radius), 0.0);
        if (fade <= 0.0) {
            continue;
        }
        // Точка на стене сама лежит внутри преграды, поэтому отступаем наружу.
        float passes = light_passes(position.xz + normal.xz * 0.3, light.position.xz);
        // Источник низко, и земля видит его вскользь. Поэтому свет «огибает»
        // поверхность: даже отвёрнутая от него сторона не совсем чёрная.
        float facing = dot(normal, to_light) / sqrt(max(distance_squared, 1e-4));
        total += light.color.rgb * passes * fade * fade * mix(max(facing, 0.0), 1.0, wrap);
    }
    // Несколько огней рядом залили бы всё белым. Слабый свет не меняется,
    // сильный растёт всё медленнее и не бывает ярче LOCAL_LIMIT.
    float brightest = max(total.r, max(total.g, total.b)) / LOCAL_LIMIT;
    return total / sqrt(1.0 + brightest * brightest);
}
