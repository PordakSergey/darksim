// Белое кольцо вокруг выбранного. Не отдельная модель, а краска на земле:
// поэтому оно ложится по склону и не тонет в траве. Нужен globals.glsl.

// Насколько пиксель закрашен кольцом: x белым, y тёмной каймой.
// Кайма нужна, чтобы кольцо было видно и на снегу.
vec2 selection_ring(vec3 position, float camera_distance) {
    vec4 ring = globals.selection; // xyz: середина, w: радиус, 0 если нет
    if (ring.w <= 0.0) {
        return vec2(0.0);
    }
    // Вдали кольцо толще, иначе оно стало бы тоньше пикселя.
    float pixel = camera_distance * 0.0011;
    float width = max(0.024, pixel);
    float away = abs(length(position.xz - ring.xz) - ring.w);
    float white = 1.0 - smoothstep(width - pixel * 0.5, width + pixel * 0.5, away);
    float edge = 1.0 - smoothstep(width, width * 2.4, away);
    return vec2(white, edge * 0.45);
}
