// Воздух: туман у земли, дымка вдали и тени облаков.
// Подключать после globals.glsl и noise.glsl.

// До какой высоты поднимается ночной туман и до какой, когда туман это погода.
const float MIST_TOP = 2.4;
const float FOG_TOP = 5.5;
const float MIST_DENSITY = 0.42;
// Гуще не бывает: игру под туманом должно быть видно. Вблизи, где следят за
// поселенцами, он прозрачнее, чем издалека.
const float MIST_LIMIT_NEAR = 0.36;
const float MIST_LIMIT_FAR = 0.60;
const int MIST_STEPS = 4;

// Какая доля пикселя скрыта туманом. Идём вдоль взгляда сквозь слой тумана,
// поэтому низкое тонет в нём, а верхушки деревьев и скалы торчат наружу.
// thicker: во сколько раз туман здесь гуще обычного.
float mist_amount(vec3 position, float thicker) {
    float ground = globals.air.x;
    if (ground <= 0.0) {
        return 0.0;
    }
    float even = globals.air.z;
    float top = mix(MIST_TOP, FOG_TOP, even);
    vec3 eye = globals.camera.xyz;
    if (position.y >= top || eye.y <= top) {
        return 0.0;
    }
    vec3 enter = mix(eye, position, (eye.y - top) / (eye.y - position.y));
    float path = distance(enter, position);
    float away = distance(eye, position);
    // С высоты птичьего полёта клочья рябили бы пятнами: там туман ровнее.
    float blur = 0.75 * smoothstep(90.0, 230.0, away);
    float time = globals.camera.w;
    float total = 0.0;
    for (int i = 0; i < MIST_STEPS; i++) {
        vec3 place = mix(enter, position, (float(i) + 0.5) / float(MIST_STEPS));
        // Крупные клочья плывут, мелкие внутри них медленно клубятся.
        float shape = patches(place.xz * 0.055 + vec2(time * 0.012, -time * 0.007));
        shape += 0.22 * (noise(place.xz * 0.42 - vec2(time * 0.05, time * 0.035) + place.y * 0.5) - 0.5);
        // В погоду «туман» просветов почти нет.
        shape = mix(mix(smoothstep(0.38, 0.72, shape), 0.35, blur), 0.65 + 0.35 * shape, even);
        total += shape * (1.0 - max(place.y, 0.0) / top);
    }
    float depth = ground * thicker * MIST_DENSITY * path * total / float(MIST_STEPS);
    float limit = mix(MIST_LIMIT_NEAR, MIST_LIMIT_FAR, smoothstep(20.0, 70.0, away));
    return limit * (1.0 - exp(-depth));
}

// Туман светлый, но сам не светится: его видно, только если есть чем осветить.
// local: свет огней и магии рядом, от него туман светится их цветом.
vec3 mist_color(vec3 local) {
    vec3 light = globals.ambient.rgb * 0.95 + globals.sun_color.rgb * 0.16;
    return light * vec3(0.62, 0.66, 0.70) + local * 0.16;
}

// Сколько солнца проходит между облаками. Самих облаков не видно, камера выше.
float cloud_light(vec2 place) {
    float strength = globals.air.w;
    if (strength <= 0.0) {
        return 1.0;
    }
    float time = globals.camera.w;
    float cloud = patches(place * 0.017 + vec2(time * 0.011, time * 0.006) + 31.0);
    return 1.0 - strength * smoothstep(0.46, 0.68, cloud);
}
