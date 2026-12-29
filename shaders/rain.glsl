// Дождь на поверхностях: круги от капель. Подключать после noise.glsl.

// Наклон поверхности от расходящихся кругов. `footprint`: сколько метров в
// пикселе. Издалека кругов не видно, там они только рябили бы.
vec2 rain_rings(vec2 point, float time, float footprint) {
    float visible = 1.0 - smoothstep(0.015, 0.06, footprint);
    vec2 slope = vec2(0.0);
    if (visible <= 0.0) {
        return slope;
    }
    // Два слоя клеток, в каждой капля падает в своё время и в новое место.
    for (int i = 0; i < 2; i++) {
        vec2 place = point * (2.3 + 0.9 * float(i)) + float(i) * 17.3;
        vec2 cell = floor(place);
        float turn = time * 1.5 + hash(cell + 5.0) * 7.0;
        float age = fract(turn);
        vec2 key = cell + 0.37 * mod(floor(turn), 61.0);
        vec2 drop = cell + 0.5 + 0.24 * (vec2(hash(key), hash(key + 9.0)) - 0.5);
        vec2 away = place - drop;
        float radius = length(away);
        float ring = (radius - age * 0.36) * 24.0;
        slope += away / max(radius, 0.02) * exp(-ring * ring * 0.12) * sin(ring) * (1.0 - age);
    }
    return slope * visible;
}
