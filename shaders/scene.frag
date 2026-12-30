#version 450
#extension GL_GOOGLE_include_directive : require

// Фрагментный шейдер: выполняется для каждого пикселя треугольника и выдаёт цвет.

#include "globals.glsl"
#include "lighting.glsl"

// Вид сверху: закрытые постройками клетки и скалы, которые велено выкопать.
layout(set = 0, binding = 3) uniform sampler2D cover_map;
// Сумрак под крышами (см. src/world/structures/gloom.rs).
layout(set = 0, binding = 4) uniform sampler2D gloom_map;

#include "noise.glsl"
#include "air.glsl"
#include "rock.glsl"
#include "foliage.glsl"
#include "snow.glsl"
#include "ring.glsl"
#include "rain.glsl"

layout(location = 0) in vec3 in_normal;
layout(location = 1) in vec3 in_color;
layout(location = 2) in float in_glow;
layout(location = 3) in vec4 in_overlay;
layout(location = 4) in float in_distance;
layout(location = 5) in vec3 in_position;
layout(location = 6) in float in_surface;
layout(location = 7) in vec3 in_leaf;
layout(location = 8) in vec3 in_season;

// rgb: цвет (может быть ярче 1), a: насколько пиксель светится. По a строится ореол.
layout(location = 0) out vec4 out_color;

const float GLOW_STRENGTH = 2.2;
// Окна ярче магии: они должны читаться и на освещённой стене.
const float LAMP_STRENGTH = 3.2;

// Зернистость земли, песка и камня: без неё крупные плоскости выглядят
// мыльными. Слой мельче пикселя не добавляем, он бы мельтешил.
float ground_grain() {
    // Высота в сумме, чтобы на отвесных стенах узор не вытягивался в полосы.
    vec2 point = in_position.xz + vec2(in_position.y * 1.7, -in_position.y * 1.3);
    float footprint = max(length(dFdx(point)), length(dFdy(point)));
    float grain = 0.0;
    float strength = 0.20;
    for (float scale = 2.7; scale < 60.0; scale *= 2.6) {
        float visible = smoothstep(1.0, 0.35, footprint * scale);
        grain += (noise(point * scale + scale) - 0.5) * strength * visible;
        strength *= 0.95;
    }
    return 1.0 + grain;
}

// Света в тёмной комнате почти нет, но очертания угадываются.
const vec3 DARKEST = vec3(0.034, 0.037, 0.050);

// Сколько дневного света доходит до точки: 1 на улице, 0 в глухой комнате.
float daylight(vec3 position, vec3 normal) {
    float map_length = float(textureSize(gloom_map, 0).x) * MASK_CELL;
    // Отступаем от стены на ту сторону, куда она смотрит.
    vec2 place = position.xz + normal.xz * 0.3;
    return 1.0 - textureLod(gloom_map, place / map_length, 0.0).r;
}

// Помечена ли клетка скалы. Значение совпадает с MINE_MARK в src/world/scene.rs.
bool is_marked_rock() {
    ivec2 size = textureSize(cover_map, 0);
    ivec2 tile = clamp(ivec2(floor(in_position.xz)), ivec2(0), size - 1);
    return abs(texelFetch(cover_map, tile, 0).r * 255.0 - 100.0) < 1.0;
}

// Черепица: ряды поперёк ската, в каждом плитки вразбежку. Возвращает, во
// сколько раз светлее или темнее обычного.
float shingles(vec3 normal) {
    if (normal.y < 0.3) {
        return 1.0; // доска по краю
    }
    // `along` вдоль ряда, `row` поперёк. На плоской крыше ряды идут по Z.
    bool is_flat = length(normal.xz) < 0.05;
    vec2 down = is_flat ? vec2(0.0, 1.0) : normalize(normal.xz);
    float along = dot(in_position.xz, vec2(-down.y, down.x)) / 0.21;
    float row = (is_flat ? in_position.z * 0.55 : in_position.y) / 0.088;
    // Мельче пикселя плитки рябили бы: издалека рисунок пропадает.
    float visible = smoothstep(0.9, 0.3, max(fwidth(along), fwidth(row)));
    float number = floor(row);
    along += 0.5 * mod(number, 2.0) + 0.3 * hash(vec2(number, 3.0));
    float shade = 0.78 + 0.48 * hash(vec2(floor(along), number));
    // Верхний ряд лежит на нижнем и бросает на него тень.
    float overlap = smoothstep(1.0, 0.72, fract(row));
    float gap = smoothstep(0.0, 0.07, min(fract(along), 1.0 - fract(along)));
    return mix(1.0, shade * (0.55 + 0.45 * overlap) * (0.70 + 0.30 * gap), visible);
}

void main() {
    // Считаем до первого discard: после него соседних пикселей может не быть.
    float leaf_pixel = max(length(dFdx(in_leaf.xy)), length(dFdy(in_leaf.xy)));
    float pixel = max(length(dFdx(in_position)), length(dFdy(in_position)));
    // Под водой ничего не рисуем. Это важно для отражения: оттуда, где стоит
    // зеркальная камера, видны подводные части берега.
    if (in_position.y < -0.06) {
        discard;
    }
    bool is_ghost = in_surface > 2.5 && in_surface < 3.5;
    // Призрак рисуем через пиксель, как шахматную доску: сквозь него всё видно.
    if (is_ghost && (int(gl_FragCoord.x) + int(gl_FragCoord.y)) % 2 == 0) {
        discard;
    }

    bool is_roof = in_surface > 4.5;
    if (is_roof) {
        // Растворяется россыпью точек. Видимость лежит в силе выделения.
        float grain = fract(52.98 * fract(dot(gl_FragCoord.xy, vec2(0.0671, 0.00584))));
        if (grain >= in_overlay.a) {
            discard;
        }
    }

    bool is_leaf = in_leaf.z > 0.5;
    float leaf_shade = 1.0;
    float leaf_chance = 0.0;
    if (is_leaf) {
        vec2 found = foliage(in_leaf, leaf_pixel, in_season.x);
        leaf_shade = found.x;
        leaf_chance = found.y;
        if (leaf_shade <= 0.0) {
            discard;
        }
    }

    // `shape` это форма самой поверхности, а `normal` ещё и с её неровностями.
    vec3 shape = normalize(in_normal);
    vec3 normal = shape;
    vec3 base = in_color;
    float ore = in_leaf.z < -0.5 && in_leaf.z > -1.5 ? 1.0 : 0.0;
    // Скала (ROCK_FACE в terrain.rs): цвет и неровности считает шейдер.
    if (in_leaf.z < -1.5) {
        Rock stone = rock(in_position, shape, in_color, in_leaf.xy, pixel);
        base = stone.color;
        normal = stone.normal;
        ore = stone.ore;
    }
    // Чем прямее свет падает на поверхность, тем она ярче (закон Ламберта).
    float sun = max(dot(normal, globals.to_sun.xyz), 0.0);
    if (is_leaf) {
        // Лист тонкий и просвечивает: отвёрнутая от солнца сторона не чёрная.
        sun = max(dot(normal, globals.to_sun.xyz) * 0.75 + 0.25, 0.0);
    }
    if (sun > 0.0) {
        sun *= sun_visibility(in_position, shape) * cloud_light(in_position.xz);
    }
    vec3 local = local_light(in_position, normal, is_roof ? 0.0 : LIGHT_WRAP);
    vec3 sky_light = globals.ambient.rgb;
    float day = is_roof ? 1.0 : daylight(in_position, shape);
    if (day < 1.0) {
        // Солнце в дом не попадает, даже когда крыша растворилась и видно, что
        // внутри. А свет неба и немного солнечного проходят через окна.
        sun *= day * day;
        sky_light += globals.sun_color.rgb * 0.20 * smoothstep(0.0, 0.3, 1.0 - day);
        sky_light = max(sky_light * day, min(globals.ambient.rgb, DARKEST));
    }
    vec3 light = sky_light + globals.sun_color.rgb * sun + local;

    // Магия и огонь светятся всегда, окна (отрицательное значение) в темноте.
    // Днём окно почти чёрное: внутри дома темнее, чем снаружи.
    bool is_lamp = in_glow < 0.0;
    float glow = is_lamp ? -in_glow * globals.ambient.a : in_glow;
    if (is_ghost) {
        glow = 0.0; // факел на чертеже ещё не горит
    }
    vec3 surface = is_lamp ? in_color * 0.06 : base;
    if (in_surface > 0.5 && in_surface < 1.5) {
        surface *= ground_grain();
    }
    if (in_leaf.z > 1.5) {
        surface = leaf_color(surface, leaf_chance, in_season);
    }
    surface *= leaf_shade;
    if (is_roof) {
        surface *= shingles(normal);
    }
    // Жара сушит зелень: она желтеет. Камень и дерево не меняются.
    if (globals.climate.z > 0.0 && !is_ghost) {
        float green = smoothstep(0.0, 0.025, surface.g - max(surface.r, surface.b));
        vec3 straw = dot(surface, vec3(0.3, 0.55, 0.15)) * vec3(1.40, 1.10, 0.58);
        surface = mix(surface, straw, green * globals.climate.z * 0.65);
    }
    // Мокрое темнее сухого.
    float wet = 0.0;
    if (globals.climate.y > 0.0 && in_surface > 0.5 && !is_ghost && (is_roof || !is_sheltered(in_position.xz))) {
        wet = globals.climate.y;
        surface *= mix(1.0, 0.66, wet);
    }
    // Земля, трава и всё, что стоит под открытым небом. Окна не засыпает.
    // И не жерло трубы: оно почти чёрное, и там тепло.
    bool is_flue = is_roof && max(in_color.r, in_color.b) < 0.02;
    if (in_surface > 0.5 && !is_ghost && !is_flue && in_glow == 0.0) {
        // На земле держится на пологом, на хвое и на круче. Траву видно сквозь снег.
        float steep = in_surface < 1.5 ? 0.52 : 0.25;
        float strength = in_surface > 1.5 && in_surface < 2.5 ? 0.80 : 0.96;
        // Руда проступает сквозь снег: иначе зимой её было бы не найти.
        strength = mix(strength, 0.40, ore);
        vec3 up = in_surface > 1.5 && in_surface < 2.5 ? vec3(0.0, 1.0, 0.0) : normal;
        // Под снегом листья и хвоя ещё угадываются.
        vec3 snow = SNOW_COLOR * mix(1.0, leaf_shade, 0.55);
        surface = mix(surface, snow, snow_cover(in_position, up, steep, is_roof) * strength);
    }
    vec3 color = mix(surface * light, in_color * (is_lamp ? LAMP_STRENGTH : GLOW_STRENGTH), glow);
    // Лужи: в них видно небо, и по ним расходятся круги.
    if (wet > 0.0 && in_surface < 1.5) {
        float puddle = smoothstep(0.70, 0.76, patches(in_position.xz * 0.75 + 7.0));
        puddle *= wet * smoothstep(0.93, 0.985, normal.y) * (1.0 - globals.weather.x);
        if (puddle > 0.0) {
            float footprint = max(length(dFdx(in_position.xz)), length(dFdy(in_position.xz)));
            vec2 rings = rain_rings(in_position.xz, globals.camera.w, footprint) * globals.climate.x;
            vec3 mirror = normalize(reflect(normalize(in_position - globals.camera.xyz),
                normalize(vec3(rings.x * 0.35, 1.0, rings.y * 0.35))));
            float shine = pow(max(dot(mirror, globals.to_sun.xyz), 0.0), 60.0);
            vec3 sky = globals.fog_color.rgb * (1.5 + 1.2 * dot(rings, vec2(0.6, 0.8)))
                + globals.sun_color.rgb * shine * sun * 0.8;
            color = mix(color, color * 0.55 + sky * 0.40, puddle * 0.85);
        }
    }
    // Подмешиваем цвет выделения, но оставляем тени, чтобы была видна форма.
    // Яркость ограничена: рядом с магией цвет не выгорает, а ночью не гаснет.
    vec4 overlay = is_roof ? vec4(0.0) : in_overlay;
    if (in_surface > 0.5 && in_surface < 1.5 && is_marked_rock()) {
        overlay = vec4(0.62, 0.26, 0.08, 0.36); // как у помеченных деревьев
    }
    color = mix(color, overlay.rgb * clamp(light, vec3(0.45), vec3(1.0)), overlay.a);

    // Кольцо ложится на землю, траву и пол, но не на сами предметы: у тех
    // закрашивались бы бока.
    float above = in_position.y - globals.selection.y;
    bool is_ground = in_surface > 0.5 && in_surface < 2.5 && abs(above) < 0.7;
    bool is_floor = !is_ghost && !is_roof && normal.y > 0.7 && above > -0.05 && above < 0.14;
    if (is_ground || is_floor) {
        vec2 ring = selection_ring(in_position, in_distance);
        color = mix(color, vec3(0.0), ring.y);
        // Ночью не гаснет, но и не светится.
        color = mix(color, clamp(light, vec3(0.55), vec3(0.95)), ring.x);
    }

    // В комнатах тумана нет. Магию и огонь он приглушает, но не прячет.
    if (is_roof || !is_sheltered(in_position.xz)) {
        float mist = mist_amount(in_position, 1.0) * (1.0 - 0.6 * abs(glow)) * smoothstep(0.3, 0.9, day);
        color = mix(color, mist_color(local), mist);
        glow *= 1.0 - mist;
    }
    float fog = fog_amount(in_distance);
    out_color = vec4(mix(color, globals.fog_color.rgb, fog), glow * (1.0 - fog));
}
