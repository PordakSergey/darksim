// Качание на ветру. Подключается и к сцене, и к карте теней: формула должна
// быть одной и той же, иначе тень оторвётся от дерева.

// position: точка в мире, root: основание объекта, flexibility: гибкость (0 не гнётся).
// wind: xy направление, z сила (0..1), w фаза, которая растёт со временем.
vec3 apply_wind(vec3 position, vec3 root, float flexibility, vec4 wind) {
    if (flexibility <= 0.0) {
        return position;
    }
    float phase = wind.w;
    float strength = wind.z;

    // Порыв бежит по лесу волной: дальние по ветру деревья наклоняются позже.
    float gust = 0.5 + 0.5 * sin(phase * 0.6 - dot(root.xz, wind.xy) * 0.25);
    // У каждого дерева свой сдвиг, иначе лес качался бы хором.
    float own = fract(sin(dot(root.xz, vec2(12.9898, 78.233))) * 43758.5453) * 6.2832;
    float swing = 0.6 * sin(phase * 1.7 + own) + 0.4 * sin(phase * 2.9 + own * 1.7);

    float along = strength * (0.35 + 0.65 * gust) * (0.6 + 0.4 * swing);
    float across = strength * 0.25 * sin(phase * 2.1 + own * 2.3);
    vec2 side = vec2(-wind.y, wind.x);

    // Основание стоит на месте, а чем выше, тем сильнее изгиб.
    float height = max(position.y - root.y, 0.0);
    vec2 bend = (wind.xy * along + side * across) * height * height * 0.08 * flexibility;

    // Кончики лап и веток дрожат быстрее и сильнее, чем то, что ближе к стволу.
    float reach = length(position.xz - root.xz);
    float flutter = sin(phase * 7.0 + position.x * 5.0 + position.z * 7.0);
    float shiver = strength * min(flexibility, 1.0) * reach * 0.07 * flutter;

    // Наклонившись, верхушка опускается: дерево гнётся, а не растягивается.
    float drop = dot(bend, bend) / max(2.0 * height, 0.1);
    return position + vec3(bend.x, shiver - drop, bend.y);
}
