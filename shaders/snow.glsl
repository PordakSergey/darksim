// Снег на земле, деревьях и стенах. Подключать после globals.glsl и noise.glsl.
// Нужна картинка cover_map: значения в ней описаны в src/world/scene.rs.

// Нарочно тусклый: белый у огня выгорал бы, а днём слепил.
const vec3 SNOW_COLOR = vec3(0.215, 0.235, 0.280);

// Есть ли над точкой крыша: в комнатах снега нет.
bool is_sheltered(vec2 place) {
    ivec2 size = textureSize(cover_map, 0);
    ivec2 tile = clamp(ivec2(floor(place)) + size / 2, ivec2(0), size - 1);
    float value = texelFetch(cover_map, tile, 0).r * 255.0;
    return value > 125.0 && value < 225.0;
}

// Проталина вокруг очага: 0 у огня, 1 там, где снег лежит как обычно.
float away_from_fire(vec2 place) {
    ivec2 size = textureSize(cover_map, 0);
    ivec2 here = ivec2(floor(place)) + size / 2;
    float away = 1.0;
    for (int z = -1; z <= 1; z++) {
        for (int x = -1; x <= 1; x++) {
            ivec2 tile = clamp(here + ivec2(x, z), ivec2(0), size - 1);
            float value = texelFetch(cover_map, tile, 0).r * 255.0;
            if (abs(value - 240.0) < 1.0) {
                float distance = distance(place, vec2(tile - size / 2) + 0.5);
                away = min(away, smoothstep(0.55, 1.15, distance + 0.35 * noise(place * 4.0)));
            }
        }
    }
    return away;
}

// Какая доля поверхности под снегом. `steep`: на каком наклоне он ещё лежит.
float snow_cover(vec3 position, vec3 normal, float steep, bool is_roof) {
    float snow = globals.weather.x;
    // Сама крыша как раз под открытым небом.
    if (snow <= 0.0 || (!is_roof && is_sheltered(position.xz))) {
        return 0.0;
    }
    float lies = smoothstep(steep, steep + 0.30, normal.y);
    if (!is_roof) {
        lies *= away_from_fire(position.xz);
    }
    // Ложится и тает пятнами. При snow = 1 пятна сливаются.
    float drifts = 0.75 * patches(position.xz * 0.45) + 0.25 * noise(position.xz * 3.1);
    return lies * smoothstep(0.0, 0.22, snow * 1.22 - drifts);
}
