// Общие данные кадра. Порядок полей совпадает с Globals в src/render/globals.rs.

const uint MAX_LIGHTS = 128;

struct Light {
    vec4 position; // xyz: место, w: радиус
    vec4 color;
};

layout(set = 0, binding = 0) uniform Globals {
    mat4 view_proj;
    mat4 sun_view_proj; // мир глазами солнца (ночью луны), для теней
    vec4 fog_color;
    vec4 to_sun;        // xyz: направление на солнце или луну, w: размер пикселя карты теней, м
    vec4 sun_color;
    vec4 ambient;       // rgb: рассеянный свет неба, a: насколько темно и пора зажигать окна (0..1)
    vec4 wind;          // см. wind.glsl
    vec4 camera;        // xyz: где камера, w: время волн, с
    vec4 weather;       // x: сколько лежит снега, yzw: листва, см. leaf_season в foliage.glsl
    vec4 climate;       // x: сила дождя, y: насколько мокро, z: насколько выгорела трава, w: как далеко отъезжает камера, м
    vec4 air;           // x: туман у земли, y: дымка вдали, z: сплошной ли туман, w: тени облаков, см. air.glsl
    vec4 selection;     // кольцо вокруг выбранного, см. ring.glsl
    uvec4 light_count;  // используется только x
    Light lights[MAX_LIGHTS];
} globals;
