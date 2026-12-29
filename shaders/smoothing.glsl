// Сглаживание «лесенок» на готовой картинке (способ FXAA). Ищем резкие
// границы яркости, находим, где ступенька начинается и кончается, и чуть сдвигаем
// чтение через границу: там, где ступенька, цвета двух сторон смешиваются.
// Работает и для листьев, которые вырезает шейдер. Нужна картинка `scene`.

// Перепад слабее этого не граница. Первое для тёмных мест, второе доля от яркости.
const float EDGE_MIN = 0.030;
const float EDGE_SHARE = 0.125;
// Насколько размывать отдельные яркие точки: больше, мягче и мутнее.
const float SOFTNESS = 0.60;
// Сколько шагов вдоль границы. Дальние шаги длиннее.
const int STEPS = 9;
const float STRIDE[STEPS] = float[](1.0, 1.0, 1.0, 1.5, 2.0, 2.0, 2.0, 4.0, 8.0);

// Яркость, какой её увидит глаз: тёмные перепады заметнее светлых. Выше 1
// монитор не покажет, поэтому и границы там нет.
float brightness(vec2 place) {
    vec3 color = textureLod(scene, place, 0.0).rgb;
    return sqrt(min(dot(color, vec3(0.299, 0.587, 0.114)), 1.0));
}

// Откуда на самом деле прочитать цвет этого пикселя.
vec2 smoothed_place(vec2 place) {
    vec2 texel = 1.0 / vec2(textureSize(scene, 0));
    float center = brightness(place);
    float up = brightness(place + vec2(0.0, -texel.y));
    float down = brightness(place + vec2(0.0, texel.y));
    float left = brightness(place + vec2(-texel.x, 0.0));
    float right = brightness(place + vec2(texel.x, 0.0));
    float highest = max(center, max(max(up, down), max(left, right)));
    float lowest = min(center, min(min(up, down), min(left, right)));
    float contrast = highest - lowest;
    if (contrast < max(EDGE_MIN, highest * EDGE_SHARE)) {
        return place;
    }

    float up_left = brightness(place - texel);
    float down_right = brightness(place + texel);
    float up_right = brightness(place + vec2(texel.x, -texel.y));
    float down_left = brightness(place + vec2(-texel.x, texel.y));

    // Граница идёт вдоль экрана или поперёк?
    float across_rows = abs(up_left + down_left - 2.0 * left)
        + 2.0 * abs(up + down - 2.0 * center) + abs(up_right + down_right - 2.0 * right);
    float across_columns = abs(up_left + up_right - 2.0 * up)
        + 2.0 * abs(left + right - 2.0 * center) + abs(down_left + down_right - 2.0 * down);
    bool is_horizontal = across_rows >= across_columns;

    // С какой стороны пикселя она проходит.
    float before = is_horizontal ? up : left;
    float after = is_horizontal ? down : right;
    bool is_before = abs(before - center) >= abs(after - center);
    float slope = max(abs(before - center), abs(after - center)) * 0.25;
    float middle = 0.5 * (center + (is_before ? before : after));
    vec2 to_edge = is_horizontal ? vec2(0.0, texel.y) : vec2(texel.x, 0.0);
    to_edge *= is_before ? -1.0 : 1.0;

    // Идём по границе в обе стороны, пока она не кончится.
    vec2 along = is_horizontal ? vec2(texel.x, 0.0) : vec2(0.0, texel.y);
    vec2 start = place + to_edge * 0.5;
    float reach_back = 0.0, reach_ahead = 0.0;
    float end_back = 0.0, end_ahead = 0.0;
    bool done_back = false, done_ahead = false;
    for (int i = 0; i < STEPS && !(done_back && done_ahead); i++) {
        if (!done_back) {
            reach_back += STRIDE[i];
            end_back = brightness(start - along * reach_back) - middle;
            done_back = abs(end_back) >= slope;
        }
        if (!done_ahead) {
            reach_ahead += STRIDE[i];
            end_ahead = brightness(start + along * reach_ahead) - middle;
            done_ahead = abs(end_ahead) >= slope;
        }
    }

    // Чем ближе к концу ступеньки, тем сильнее смешиваем.
    float nearest = min(reach_back, reach_ahead);
    float end = reach_back < reach_ahead ? end_back : end_ahead;
    bool is_step = (end < 0.0) != (center - middle < 0.0);
    float shift = is_step ? 0.5 - nearest / (reach_back + reach_ahead) : 0.0;

    // Отдельные точки и тонкие линии ступенек не имеют, их смягчаем иначе.
    float around = (2.0 * (up + down + left + right)
        + up_left + up_right + down_left + down_right) / 12.0;
    float lonely = smoothstep(0.0, 1.0, clamp(abs(around - center) / contrast, 0.0, 1.0));
    return place + to_edge * max(shift, lonely * lonely * SOFTNESS);
}
