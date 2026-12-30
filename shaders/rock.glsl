// Камень скал. Сетка скалы гладкая и крупная, а трещины, слои породы, лишайник
// и жилы руды считаются здесь для каждого пикселя, поэтому вблизи нет ни граней,
// ни квадратиков. Подключать после noise.glsl.

const vec3 ROCK_COLOR = vec3(0.088, 0.088, 0.098);
const vec3 ROCK_LIGHT = vec3(0.128, 0.125, 0.128);
const vec3 ROCK_DARK = vec3(0.050, 0.051, 0.060);
const vec3 ROCK_LICHEN = vec3(0.064, 0.078, 0.042);

// Порядок и цвета как в Ore (src/world/map/ores.rs), за этим следит тест.
const vec3 ORE_COLORS[5] = vec3[](
    vec3(0.010, 0.010, 0.013),
    vec3(0.135, 0.056, 0.038),
    vec3(0.052, 0.130, 0.100),
    vec3(0.310, 0.325, 0.350),
    vec3(0.370, 0.235, 0.062)
);

struct Rock {
    vec3 color;
    vec3 normal;
    float ore; // какая доля пикселя занята рудой
};

float hash3(vec3 cell) {
    vec3 p = fract(cell * 0.1031);
    p += dot(p, p.zyx + 31.32);
    return fract((p.x + p.y) * p.z);
}

// Объёмный шум: x от 0 до 1, yzw куда и как быстро он растёт. На отвесной
// стене плоский узор вытянулся бы в полосы, а объёмный одинаков со всех сторон.
vec4 noise3(vec3 p) {
    vec3 cell = floor(p);
    vec3 f = fract(p);
    vec3 u = f * f * (3.0 - 2.0 * f);
    vec3 du = 6.0 * f * (1.0 - f);
    float a = hash3(cell);
    float b = hash3(cell + vec3(1, 0, 0));
    float c = hash3(cell + vec3(0, 1, 0));
    float d = hash3(cell + vec3(1, 1, 0));
    float e = hash3(cell + vec3(0, 0, 1));
    float g = hash3(cell + vec3(1, 0, 1));
    float h = hash3(cell + vec3(0, 1, 1));
    float i = hash3(cell + vec3(1, 1, 1));
    vec4 near = vec4(a, b, c, d);
    vec4 all = mix(near, vec4(e, g, h, i), u.z);
    vec4 deep = vec4(e, g, h, i) - near;
    vec2 row = mix(all.xz, all.yw, u.x);
    vec2 deep_row = mix(deep.xz, deep.yw, u.x);
    return vec4(mix(row.x, row.y, u.y),
        du * vec3(mix(all.y - all.x, all.w - all.z, u.y), row.y - row.x, mix(deep_row.x, deep_row.y, u.y)));
}

// Трещины: линии там, где шум проходит через середину. Делим на скорость
// роста, поэтому толщина у них везде одинаковая. width в метрах.
float cracks(vec3 place, float scale, float width, float pixel) {
    vec4 field = noise3(place * scale);
    float away = abs(field.x - 0.5) / max(length(field.yzw) * scale, 0.15);
    // Тоньше пикселя линия не бывает, вместо этого она бледнеет.
    float drawn = max(width, pixel);
    return smoothstep(drawn, drawn * 0.25, away) * width / drawn;
}

// ground: цвет земли у подножия. ore: сколько здесь руды и какая.
// pixel: размер пикселя в метрах, мельче него узор только рябил бы.
Rock rock(vec3 position, vec3 normal, vec3 ground, vec2 ore, float pixel) {
    // Наклоняем узор, чтобы сетка шума не совпала со сторонами света.
    const mat3 TURN = mat3(0.80, 0.36, -0.48, 0.00, 0.80, 0.60, 0.60, -0.48, 0.64);
    vec3 place = TURN * position;

    // Неровности: крупные бугры, на них изломы, на изломах зерно.
    vec3 slope = vec3(0.0);
    float cavity = 0.0;
    float scale = 1.3;
    for (int i = 0; i < 4; i++) {
        float visible = smoothstep(0.9, 0.3, pixel * scale);
        if (visible <= 0.0) {
            break;
        }
        vec4 bump = noise3(place * scale + float(i) * 13.7);
        // Складка посередине шума даёт острый излом вместо мягкого бугра.
        float side = bump.x < 0.5 ? -1.0 : 1.0;
        float fold = abs(bump.x * 2.0 - 1.0);
        float amount = visible * (i == 0 ? 0.55 : 0.36);
        slope += bump.yzw * side * amount;
        cavity += (fold - 0.45) * visible * 0.20;
        scale *= 2.3;
    }
    slope = transpose(TURN) * slope;

    // Место искажено неровностями, поэтому трещины ломаные, а не плавные.
    vec3 broken = place + slope * 0.10;
    float crack = cracks(broken + 5.0, 0.75, 0.035, pixel);
    crack = max(crack, 0.8 * cracks(broken + 21.0, 1.7, 0.020, pixel));

    // Слои породы: немного разного тона, на обрывах между ними уступы.
    float steep = smoothstep(0.90, 0.45, normal.y);
    float wave = noise(position.xz * 0.45) * 0.55 + noise(position.xz * 1.6) * 0.10;
    float layer = (position.y + wave) / 0.30;
    float layers = smoothstep(0.9, 0.3, pixel / 0.30);
    float band = noise(vec2(layer * 0.8, 3.5));
    float ledge = fract(layer);
    float groove = smoothstep(0.16, 0.0, min(ledge, 1.0 - ledge)) * steep * layers;
    slope.y += (ledge - 0.5) * 0.55 * steep * layers;

    // Наклоняем нормаль вдоль поверхности.
    slope -= normal * dot(slope, normal);
    vec3 rough = normalize(normal - slope * 0.85);

    vec3 color = mix(ROCK_COLOR, ROCK_LIGHT, clamp(band * 1.5 - 0.35, 0.0, 1.0));
    color *= 0.86 + 0.28 * noise(position.xz * 0.23 + 9.0);
    // Отвесное темнее: туда затекает вода, и там не лежит пыль.
    color = mix(color, ROCK_DARK, steep * 0.60);
    // На плоском растёт лишайник, но не везде.
    float patch_here = patches(position.xz * 0.38 + 3.0) + 0.5 * cavity;
    color = mix(color, ROCK_LICHEN, smoothstep(0.72, 0.92, normal.y) * smoothstep(0.42, 0.56, patch_here) * 0.85);
    color *= (1.0 + cavity) * (1.0 - 0.38 * groove) * (1.0 - 0.62 * crack);

    // Жила: пятна с рваными краями, к границе залежи они редеют.
    float found = 0.0;
    if (ore.x > 0.0) {
        float field = 0.62 * noise3(place * 1.9 + 40.0).x + 0.38 * noise3(place * 5.1 + 70.0).x;
        float edge = 0.92 - 0.50 * min(ore.x * 1.4, 1.0);
        float blur = max(0.03, pixel * 0.8);
        found = smoothstep(edge - blur, edge + blur, field) * smoothstep(0.40, 0.60, position.y);
        vec3 metal = ORE_COLORS[clamp(int(ore.y + 0.5), 0, 4)];
        color = mix(color, metal * (0.72 + 0.56 * noise3(place * 7.0).x) * (1.0 + cavity), found);
    }

    // Там, где скала ещё не поднялась, это обычная земля. 0.3 это высота равнины.
    float rise = smoothstep(0.33, 0.45, position.y + 0.10 * (noise(position.xz * 3.3) - 0.5));
    return Rock(mix(ground, color, rise), normalize(mix(normal, rough, rise)), found * rise);
}
