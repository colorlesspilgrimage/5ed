#version 330 core
// Keep a little phosphor light around the saturated accents. Neutral text,
// dark surfaces and thin dividers contribute no light to nearby pixels.
uniform sampler2D frame;
uniform vec2 size;
in vec2 uv;
out vec4 out_color;

vec3 emission(vec2 offset)
{
    vec3 c = texture(frame, uv + offset / size).rgb;
    float peak = max(c.r, max(c.g, c.b));
    float chroma = peak - min(c.r, min(c.g, c.b));
    return c * smoothstep(0.42, 0.95, peak) * smoothstep(0.14, 0.55, chroma);
}

void main(void)
{
    vec3 base = texture(frame, uv).rgb;
    vec3 glow = emission(vec2(-1, 0)) + emission(vec2(1, 0))
              + emission(vec2(0, -1)) + emission(vec2(0, 1))
              + 0.5 * (emission(vec2(-3, -3)) + emission(vec2(3, -3))
                     + emission(vec2(-3, 3)) + emission(vec2(3, 3)));
    out_color = vec4(base + 0.022 * glow * (1.0 - base), 1.0);
}
