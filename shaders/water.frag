#version 450
#extension GL_GOOGLE_include_directive : require

// Поверхность воды: волны, глубина, отражения, пена и блики.

#include "globals.glsl"
#include "lighting.glsl"
#include "noise.glsl"
#include "air.glsl"
#include "rain.glsl"

// Мир, отражённый в воде (см. src/render/water.rs).
layout(set = 1, binding = 0) uniform sampler2D reflection;
// Расстояние до берега (см. src/world/map/shore.rs).
layout(set = 1, binding = 1) uniform sampler2D shore_map;

// Какая это вода (см. src/world/map/waters.rs): rg течение, b озеро или река, a брод.
layout(set = 1, binding = 2) uniform sampler2D kind_map;

layout(location = 0) in vec3 in_position;
layout(location = 1) in float in_distance;

layout(location = 0) out vec4 out_color;

const float SHORE_RANGE = 8.0;
const float SHORE_CELL = 0.25; // метров в одном пикселе shore_map

// Цвета воды и дна без света. Вода холодная и мутная.
const vec3 DEEP = vec3(0.010, 0.026, 0.036);
const vec3 SHALLOW = vec3(0.050, 0.090, 0.082);
const vec3 BOTTOM = vec3(0.150, 0.130, 0.095);
const vec3 FOAM = vec3(0.50, 0.53, 0.54);

// Озёра и реки: вода темнее и зеленее, дно илистое.
const vec3 LAKE_DEEP = vec3(0.008, 0.021, 0.018);
const vec3 LAKE_SHALLOW = vec3(0.034, 0.052, 0.030);
const vec3 LAKE_BOTTOM = vec3(0.082, 0.074, 0.050);

const int WAVES = 12;
const float LONGEST_WAVE = 6.5; // метры
const float WAVE_ANGLE = 0.7;   // куда в основном бегут волны

// ---- Волны ----

// Складываем волны разной длины и направления. У настоящих волн гребни острые,
// а впадины пологие, поэтому берём exp(sin), а не просто sin.
// Возвращает наклон поверхности (xy), её высоту (z), а в broad наклон только
// от крупных волн.
// footprint: сколько метров воды попадает в один пиксель. Волны мельче него
// не рисуем: издалека они превратились бы в мельтешение.
vec3 waves(vec2 point, float footprint, float time, out vec2 broad) {
    vec3 sum = vec3(0.0);
    broad = vec2(0.0);
    // Бесконечные ровные волны издалека складываются в узор, как на обоях.
    // Поэтому изгибаем гребни: сдвигаем точку плавным шумом.
    vec2 origin = point;
    point += 9.0 * (vec2(noise(origin * 0.045), noise(origin * 0.045 + 71.0)) - 0.5);
    point += 2.6 * (vec2(noise(origin * 0.19 + 13.0), noise(origin * 0.19 + 37.0)) - 0.5);
    float wavelength = LONGEST_WAVE;
    for (int i = 0; i < WAVES; i++) {
        float visible = smoothstep(2.0, 6.0, wavelength / footprint);
        if (visible <= 0.0) {
            break;
        }
        float angle = WAVE_ANGLE + 1.3 * sin(float(i) * 2.4);
        vec2 direction = vec2(cos(angle), sin(angle));
        float k = 6.2832 / wavelength;
        // Длинные волны бегут быстрее коротких, как в настоящем море.
        float phase = dot(direction, point) * k - sqrt(9.8 * k) * 0.55 * time + float(i) * 1.7;
        // Гребень не бывает длинным и ровным: у каждой волны он рвётся по-своему.
        phase += 5.0 * noise(origin / (wavelength * 1.6) - direction * time * 0.12 + float(i) * 7.3);
        float crest = exp(sin(phase) - 1.0);
        // Волны идут группами: каждая длина где-то есть, а где-то затихает.
        // Группы плывут вслед за волнами, но медленнее.
        vec2 drift = direction * time * 0.35;
        vec2 place = (origin - drift) / (wavelength * 2.9) + float(i) * 19.7;
        float group = smoothstep(0.22, 0.78, noise(place)) * 1.7;
        float slope = crest * cos(phase) * 0.17 * group;
        sum += vec3(direction * slope, crest / k * 0.13 * group) * visible;
        if (wavelength > 1.0) {
            broad += direction * slope;
        }
        // Мелкие волны едут верхом на крупных, и узор не выглядит сеткой.
        point += direction * slope * wavelength * 0.35;
        wavelength *= 0.74;
    }
    return sum;
}

// ---- Пена ----

// Кружево пены: 0 нет, 1 сплошная.
// Всё, что мельче пикселя (footprint), заменяем средним значением. Иначе в
// пиксель попадала бы то пена, то вода, и берег издалека мерцал бы.
float foam_at(vec2 point, float shore, float time, float footprint) {
    float coarse = noise(point * 4.0 + vec2(time * 0.15, -time * 0.09));
    float fine = noise(point * 11.0 - vec2(time * 0.16, time * 0.20));
    float far = smoothstep(0.05, 0.16, footprint);
    float lace = 0.55 * mix(coarse, 0.5, far) + 0.45 * mix(fine, 0.5, smoothstep(0.02, 0.06, footprint));
    // Полоса у самой кромки то набегает, то отступает.
    float swell = 0.5 + 0.5 * sin(time * 0.9 + noise(point * 0.35) * 9.0);
    float width = 0.25 + 0.45 * swell;
    // Уже пикселя полоса не бывает: вместо этого она шире, но бледнее.
    float drawn = width + footprint;
    float edge = (1.0 - smoothstep(0.0, drawn, shore)) * width / drawn;
    // Гребни, которые идут к берегу и по дороге тают.
    float rolling = sin(shore * 3.6 + time * 1.1 + noise(point * 0.6) * 5.0);
    float crest = mix(smoothstep(0.80, 1.0, rolling), 0.10, smoothstep(0.12, 0.40, footprint));
    float crests = crest * (1.0 - smoothstep(0.5, 2.4, shore));
    // Вдоль берега пена лежит пятнами, а не сплошной обводкой.
    float patches = smoothstep(0.25, 0.75, noise(point * 0.55 + vec2(time * 0.04, 0.0)));
    float amount = max(edge * mix(0.45, 0.95, patches), crests * patches * 0.75);
    // Без кружева остаётся ровная полупрозрачная пена, поэтому и порог мягче.
    float soft = 0.30 * far;
    return smoothstep(1.0 - amount - soft, 1.5 - amount + soft, lace);
}

// ---- Течение ----

// Струи: шум, вытянутый вдоль течения.
float streaks(vec2 point, vec2 direction) {
    float sum = 0.0;
    for (int i = -2; i <= 2; i++) {
        sum += noise((point + direction * float(i) * 0.20) * 3.6);
    }
    return sum / 5.0;
}

// Рябь реки: наклон поверхности (xy) и сами струи (z). Узор плывёт по течению.
// Но если везти его бесконечно, на поворотах он растянется в нитки. Поэтому
// два узора по очереди возвращаются назад, и видно всегда тот, что не вернулся.
vec3 stream(vec2 point, vec2 flow, float time) {
    const float PERIOD = 2.4;
    const float SPEED = 1.1;
    vec2 direction = normalize(flow);
    vec3 sum = vec3(0.0);
    for (int i = 0; i < 2; i++) {
        float turn = time / PERIOD + 0.5 * float(i) + noise(point * 0.4) * 0.6;
        float phase = fract(turn);
        vec2 place = point - flow * SPEED * PERIOD * (phase - 0.5) + float(i) * 31.7;
        float here = streaks(place, direction);
        const float STEP = 0.07;
        vec2 slope = vec2(streaks(place + vec2(STEP, 0.0), direction),
            streaks(place + vec2(0.0, STEP), direction)) - here;
        sum += vec3(slope / STEP, here) * (1.0 - abs(phase * 2.0 - 1.0));
    }
    return sum;
}

void main() {
    vec2 point = in_position.xz;
    float time = globals.camera.w;
    float wind = globals.wind.z;
    float footprint = max(length(dFdx(point)), length(dFdy(point)));

    float map_length = float(textureSize(shore_map, 0).x) * SHORE_CELL;
    vec4 kind = texture(kind_map, point / map_length);
    float inland = kind.b;
    float ford = smoothstep(0.15, 0.50, kind.a);
    vec2 flow = kind.rg * 2.0 - 1.0;
    float current = smoothstep(0.10, 0.60, length(flow));

    // Берег сложен из квадратных клеток. Искажаем расстояние шумом, чтобы
    // отмель под водой не повторяла их углы.
    float shore = texture(shore_map, point / map_length).r * SHORE_RANGE;
    float rough_shore = shore * (0.75 + 0.5 * noise(point * 0.8));

    // Река узкая, но глубокая: дно видно только у самого берега.
    rough_shore *= mix(1.0, 2.2, current * (1.0 - ford));

    // У берега волны ниже: им не хватает глубины.
    float height = (0.30 + 0.90 * wind) * mix(0.35, 1.0, smoothstep(0.0, 3.0, shore));
    // Озеро маленькое: ветру негде разогнать волну.
    height *= mix(1.0, 0.36, inland);
    // Полосы ряби и затишья: ветер касается воды неравномерно.
    float ripple = patches(point * 0.021 + vec2(time * 0.010, -time * 0.006));
    height *= mix(0.60, 1.50, smoothstep(0.28, 0.72, ripple));
    // Издалека отдельные волны сливаются, и поверхность кажется ровнее.
    height *= mix(1.0, 0.45, smoothstep(0.06, 0.28, footprint));
    vec2 broad;
    vec3 wave = waves(point, footprint, time, broad) * height;
    broad *= height;
    float streak = 0.0;
    if (current > 0.0) {
        // Издалека струй не различить, там они только рябили бы.
        vec3 rush = stream(point, flow, time) * vec3(vec2(1.0 - smoothstep(0.05, 0.20, footprint)), 1.0);
        wave.xy += rush.xy * current * mix(0.10, 0.22, ford);
        streak = rush.z * current;
    }
    if (globals.climate.x > 0.0) {
        wave.xy += rain_rings(point, time, footprint) * globals.climate.x * 0.30;
    }
    vec3 normal = normalize(vec3(-wave.x, 1.0, -wave.y));
    vec3 to_camera = normalize(globals.camera.xyz - in_position);

    float lit = sun_visibility(in_position, vec3(0.0, 1.0, 0.0)) * cloud_light(point);
    vec3 sun = globals.sun_color.rgb * lit;
    float sun_height = max(dot(normal, globals.to_sun.xyz), 0.0);
    vec3 local = local_light(in_position, normal, LIGHT_WRAP);
    vec3 light = globals.ambient.rgb + sun * sun_height + local;

    // Толща воды: чем глубже, тем меньше видно дно и тем темнее.
    vec3 body = mix(mix(SHALLOW, LAKE_SHALLOW, inland), mix(DEEP, LAKE_DEEP, inland),
        1.0 - exp(-rough_shore * mix(0.55, 0.95, inland)));
    // Глубина и муть не везде одинаковы, море издалека пятнистое.
    body *= 0.80 + 0.45 * patches(point * 0.012 + 5.0);
    float clearness = max(exp(-rough_shore * 1.5), ford * 0.85);
    // Волны собирают свет на дне в дрожащие светлые линии.
    float caustics = pow(1.0 - abs(noise(point * 2.2 + wave.xy * 3.0 + time * 0.25)
        - noise(point * 2.2 - time * 0.21)), 9.0);
    vec3 bottom = mix(BOTTOM, LAKE_BOTTOM, inland) * (0.75 + 0.7 * caustics * lit);
    vec3 color = mix(body, bottom, clearness * 0.8) * light;
    // Гребни немного просвечивают.
    color += SHALLOW * light * max(wave.z, 0.0) * 1.1;

    // Отражение. Зеркальная картинка перевёрнута по вертикали, а волны её ломают.
    vec2 screen = gl_FragCoord.xy / vec2(textureSize(reflection, 0) * 2);
    // Берём в основном крупные волны: от мелких отражение рассыпалось бы на крошки.
    vec2 bend = -(broad * 0.8 + wave.xy * 0.2) * vec2(0.10, 0.22) * clamp(15.0 / in_distance, 0.1, 1.0);
    vec4 mirrored = texture(reflection, clamp(vec2(screen.x, 1.0 - screen.y) + bend, 0.001, 0.999));
    // Чем скользящее взгляд, тем больше вода похожа на зеркало.
    float fresnel = 0.06 + 0.94 * pow(1.0 - max(dot(normal, to_camera), 0.0), 4.0);
    color = mix(color, mirrored.rgb, fresnel);

    // Блики солнца или луны. Вдали мелких волн не видно, поэтому блик шире.
    float sharpness = mix(420.0, 90.0, smoothstep(0.02, 0.15, footprint));
    vec3 halfway = normalize(to_camera + globals.to_sun.xyz);
    float glint = pow(max(dot(normal, halfway), 0.0), sharpness);
    // Издалека блик дробится на искры, а не ложится сплошными полосами.
    float sparkle = noise(point * 3.1 + time * 0.8) * noise(point * 1.3 - time * 0.5) * 3.0;
    glint *= mix(1.0, sparkle, smoothstep(0.03, 0.12, footprint));
    color += sun * glint * mix(2.2, 1.1, smoothstep(0.03, 0.2, footprint));

    // Дорожки от факелов и магии.
    for (uint i = 0; i < globals.light_count.x; i++) {
        Light lamp = globals.lights[i];
        vec3 to_light = lamp.position.xyz - in_position;
        float range = lamp.position.w * 1.8;
        float fade = max(1.0 - dot(to_light, to_light) / (range * range), 0.0);
        if (fade > 0.0) {
            vec3 half_lamp = normalize(to_camera + normalize(to_light));
            float shine = pow(max(dot(normal, half_lamp), 0.0), 90.0);
            color += lamp.color.rgb * shine * fade * 0.35
                * light_passes(point, lamp.position.xz);
        }
    }

    // Прибой бывает только у моря.
    float foam = foam_at(point, shore, time, footprint) * (1.0 - inland);
    // Барашки на открытой воде при сильном ветре.
    float caps = smoothstep(0.45, 0.80, wave.z) * smoothstep(0.55, 0.95, wind);
    foam = max(foam, caps * mix(noise(point * 5.0 + time * 0.3), 0.5, smoothstep(0.04, 0.13, footprint)) * 0.7);
    foam *= 1.0 - inland;
    // На реке пенятся струи: на глубине чуть, на камнях брода сильно.
    float froth = smoothstep(mix(0.68, 0.58, ford), mix(0.90, 0.84, ford), streak);
    foam = max(foam, froth * mix(0.30, 0.55, ford));
    color = mix(color, FOAM * light, foam * 0.85);

    // Над озером и рекой туман гуще, чем на суше, а в открытом море его сдувает.
    // Меняется от берега, чтобы не было шва.
    float mist = mist_amount(in_position, mix(1.0, mix(0.45, 1.9, inland), smoothstep(0.0, 5.0, shore)));
    color = mix(color, mist_color(local), mist);

    float fog = fog_amount(in_distance);
    // Свечение магии видно и в отражении.
    float glow = mirrored.a * fresnel * (1.0 - foam) * (1.0 - fog) * (1.0 - mist);
    out_color = vec4(mix(color, globals.fog_color.rgb, fog), glow);
}
