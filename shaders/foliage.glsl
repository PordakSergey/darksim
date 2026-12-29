// Листья и хвоя. Модель даёт плоскую карточку, а здесь по формуле решается, где
// на ней лист, а где просвет. Картинок нет. Подключают и сцена, и карта теней:
// иначе тень листвы была бы прямоугольной. Нужен noise.glsl.

// Что вырезать. Совпадает с NEEDLES и LEAVES в src/render/model.rs.
const float NEEDLES = 1.0;
const float LEAVES = 2.0;
const float CORE = 3.0; // тёмная сердцевина лиственной кроны

// Листва дерева, которое растёт в `root`: x сколько листьев осталось, y насколько
// пожелтели, z насколько молодые. `weather`: среднее по лесу. Срок у каждого
// дерева свой, иначе весь лес облетал бы разом.
vec3 leaf_season(vec4 weather, vec3 root) {
    float amount = weather.y * 1.5 - 0.5 * hash(root.xz * 3.7);
    float autumn = weather.z * 1.6 - 0.6 * hash(root.zx * 5.3 + 11.0);
    return vec3(clamp(vec2(amount, autumn), 0.0, 1.0), weather.w);
}

mat2 turned(float angle) {
    float c = cos(angle), s = sin(angle);
    return mat2(c, s, -s, c);
}

// Пучок листьев. Листья лежат в три слоя, в каждом своя повёрнутая сетка.
// `pixel`: размер пикселя на карточке, `amount`: какая доля листьев не опала.
// Возвращает яркость и случайное число этого листа.
vec2 leaf_bunch(vec2 place, float card, float pixel, float amount) {
    const float COUNT = 4.3; // листьев поперёк карточки
    // Когда лист меньше пикселя, просветы только рябили бы: закрываем их.
    float blur = smoothstep(0.16, 0.50, pixel * COUNT);
    for (int layer = 0; layer < 3; layer++) {
        mat2 turn = turned(float(layer) * 1.13 + card);
        vec2 grid = turn * (place - 0.5) * COUNT + vec2(0.37, 0.61) * float(layer) + card * 3.7;
        vec2 cell = floor(grid);
        vec2 local = grid - cell - 0.5;
        // Лист остаётся или пропадает целиком, поэтому край карточки рваный.
        vec2 middle = place - transpose(turn) * local / COUNT;
        float chance = hash(cell + float(layer) * 17.0);
        bool has_fallen = hash(cell * 1.7 + card * 2.3 + float(layer) * 5.0) >= amount;
        if (has_fallen || length(middle - 0.5) > 0.31 + 0.12 * chance) {
            continue;
        }
        vec2 leaf = turned(chance * 40.0) * local;
        float along = leaf.x / 0.49;
        float width = 0.33 * (1.0 - along * along);
        if (abs(leaf.y) < width + blur * 0.25) {
            // Прожилка темнее, нижние слои в тени верхних.
            float vein = mix(smoothstep(0.0, 0.07, abs(leaf.y)), 1.0, max(blur, 0.45));
            float shade = (0.72 + 0.60 * chance) * vein * (1.0 - 0.16 * float(layer));
            return vec2(mix(shade, 0.92, blur * 0.7), chance);
        }
    }
    return vec2(0.0);
}

// Сердцевина редеет быстрее листьев: облетевшая крона просвечивает насквозь.
vec2 leaf_core(vec2 place, float amount) {
    float grain = 0.6 * noise(place * vec2(17.0, 9.0)) + 0.4 * noise(place * vec2(41.0, 23.0));
    return vec2(grain < amount * 2.2 - 1.2 ? 1.0 : 0.0, grain);
}

// Осенью листья желтеют по одному, весной они светлее. Цвета тусклые: яркий
// тёплый оставлен огню.
vec3 leaf_color(vec3 color, float chance, vec3 season) {
    float brightness = dot(color, vec3(0.35, 0.50, 0.15));
    vec3 yellow = mix(vec3(1.50, 1.30, 0.46), vec3(1.12, 0.80, 0.46), fract(chance * 7.0));
    float turned = smoothstep(chance * 0.7, chance * 0.7 + 0.3, season.y);
    color = mix(color, color * vec3(1.35, 1.40, 1.05), season.z);
    return mix(color, brightness * yellow, turned);
}

// Еловая лапа: стебель посередине, хвоинки отходят в стороны и вперёд.
float needle_paw(vec2 place, float card, float pixel) {
    const float COUNT = 9.0; // хвоинок вдоль лапы
    float across = place.x * 2.0 - 1.0;
    float away = abs(across);
    float blur = smoothstep(0.40, 1.10, pixel * COUNT);
    // Откуда растёт хвоинка, которая прошла бы через эту точку.
    float root = place.y - away * 0.34;
    float row = root * COUNT + card * 0.37;
    float number = floor(row);
    float chance = hash(vec2(number, card + step(0.0, across) * 31.0));
    // К концу лапа сужается, а каждая хвоинка чуть длиннее или короче.
    float taper = pow(clamp(1.0 - root, 0.0, 1.0), 0.65) * smoothstep(-0.12, 0.16, root);
    float reach = taper * (0.45 + 0.55 * chance);
    float shade = (0.70 + 0.55 * chance) * (0.80 + 0.35 * place.y);
    if (away < reach) {
        float thickness = 0.46 * (1.0 - 0.80 * away / reach);
        if (abs(row - number - 0.5) < thickness + blur * 0.45) {
            return mix(shade, 0.92, blur * 0.7);
        }
    }
    return away < 0.045 && place.y < 0.96 ? 0.55 : 0.0;
}

// Яркость листа в этой точке карточки и его случайное число. Яркость 0: просвет,
// пиксель нужно отбросить. `amount`: см. leaf_season.
// leaf: xy место на карточке (см. assets/blender/foliage.py), z что вырезать.
vec2 foliage(vec3 leaf, float pixel, float amount) {
    if (leaf.z > 2.5) {
        return leaf_core(leaf.xy, amount);
    }
    float card = floor(leaf.x * 0.5);
    vec2 place = vec2(leaf.x - 2.0 * card, leaf.y);
    return leaf.z < 1.5 ? vec2(needle_paw(place, card, pixel), 0.0)
                        : leaf_bunch(place, card, pixel, amount);
}
