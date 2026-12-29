// Шум: плавные случайные значения от 0 до 1.

float hash(vec2 cell) {
    vec3 p = fract(vec3(cell.xyx) * 0.1031);
    p += dot(p, p.yzx + 33.33);
    return fract((p.x + p.y) * p.z);
}

float noise(vec2 p) {
    vec2 cell = floor(p);
    vec2 f = fract(p);
    f = f * f * (3.0 - 2.0 * f);
    float top = mix(hash(cell), hash(cell + vec2(1, 0)), f.x);
    float bottom = mix(hash(cell + vec2(0, 1)), hash(cell + vec2(1, 1)), f.x);
    return mix(top, bottom, f.y);
}

// То же, но из трёх слоёв разного размера: крупные пятна с рваными краями.
float patches(vec2 p) {
    // Каждый слой повёрнут, иначе были бы заметны линии сетки шума.
    const mat2 TURN = mat2(0.80, 0.60, -0.60, 0.80);
    float sum = 0.55 * noise(p);
    p = TURN * p * 2.17 + 17.3;
    sum += 0.30 * noise(p);
    p = TURN * p * 2.31 + 41.7;
    return sum + 0.15 * noise(p);
}
