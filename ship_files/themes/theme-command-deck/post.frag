#version 330 core
// Keep a little phosphor light around the saturated accents. Neutral text,
// dark surfaces and thin dividers contribute no light to nearby pixels.
// The bottom ~20 px carry a persistent pixel equalizer: 3 px cells on a hill
// envelope with a slow sine wave, mint -> sky -> lavender -> pink across x,
// faded at the left/right edges and only lighting dark pixels so the hint
// text and pills stay crisp.
uniform sampler2D frame;
uniform vec2 size;
uniform float time;
in vec2 uv;
out vec4 out_color;

vec3 emission(vec2 offset)
{
    vec3 c = texture(frame, uv + offset / size).rgb;
    float peak = max(c.r, max(c.g, c.b));
    float chroma = peak - min(c.r, min(c.g, c.b));
    return c * smoothstep(0.42, 0.95, peak) * smoothstep(0.14, 0.55, chroma);
}

vec3 equalizer_color(float t)
{
    vec3 c0 = vec3(87.0, 242.0, 190.0) / 255.0;
    vec3 c1 = vec3(95.0, 195.0, 255.0) / 255.0;
    vec3 c2 = vec3(168.0, 140.0, 255.0) / 255.0;
    vec3 c3 = vec3(255.0, 123.0, 197.0) / 255.0;
    t = clamp(t, 0.0, 1.0) * 3.0;
    if (t < 1.0) return mix(c0, c1, t);
    if (t < 2.0) return mix(c1, c2, t - 1.0);
    return mix(c2, c3, t - 2.0);
}

void main(void)
{
    vec3 base = texture(frame, uv).rgb;
    vec3 glow = emission(vec2(-1, 0)) + emission(vec2(1, 0))
              + emission(vec2(0, -1)) + emission(vec2(0, 1))
              + 0.5 * (emission(vec2(-3, -3)) + emission(vec2(3, -3))
                     + emission(vec2(-3, 3)) + emission(vec2(3, 3)));
    vec3 col = base + 0.022 * glow * (1.0 - base);

    // Physical pixels from the bottom-left; every length scales with the
    // window height so the band keeps its proportions at other resolutions.
    float scale = max(size.y / 800.0, 0.25);
    vec2 p = vec2(uv.x * size.x, uv.y * size.y);
    float band_h = 20.0 * scale;
    vec3 eq_color = vec3(0.0);
    float eq_alpha = 0.0;
    if (p.y < band_h) {
        float cell = 3.0 * scale;
        float pitch_y = 4.0 * scale;
        float cols = max(1.0, floor(size.x / (4.0 * scale)));
        float pitch_x = size.x / cols;
        float column = floor(p.x / pitch_x);
        float row = floor(p.y / pitch_y);
        float fx = p.x - column * pitch_x;
        float fy = p.y - row * pitch_y;
        // 5 rows of 3 px cells with 1 px gaps fill the 20 px band.
        if (fx < cell && fy < cell && row < 5.0) {
            float u = cols > 1.0 ? column / (cols - 1.0) : 0.5;
            float env = pow(sin(3.14159265 * clamp(u, 0.0, 1.0)), 0.9);
            float wave = 0.55 + 0.45 * sin(time * 2.0 + u * 9.0)
                       * sin(time * 0.85 + u * 2.6 + 1.3);
            float height = floor(0.25 + env * 0.9 * wave * 5.0 + 0.5);
            if (row < height) {
                float fade = smoothstep(0.0, 0.06, u)
                           * (1.0 - smoothstep(0.94, 1.0, u));
                float lum = dot(base, vec3(0.2126, 0.7152, 0.0722));
                float dark = 1.0 - smoothstep(0.18, 0.26, lum);
                eq_color = equalizer_color(u);
                eq_alpha = 0.9 * fade * dark;
            }
        }
    }
    col += eq_color * eq_alpha * (1.0 - base);
    out_color = vec4(col, 1.0);
}
