#version 330 core
// theme-command-deck: lit things glow. Everything bright in the frame (text, frames, the cursor)
// gets two halos in its own color: a tight one about 2 pixels wide and a soft one about 10 pixels
// wide, added on top of the frame. The ground is near black, so it stays black. The picture does
// not change over time, so the theme needs no style_shader_fps.
uniform sampler2D frame;
uniform vec2 size;
uniform float time;
in vec2 uv;
out vec4 out_color;

const float GOLDEN = 2.39996323;  // the golden angle, in radians
const float TIGHT = 0.9;
const float SOFT = 0.55;

// How much of a color glows: dim colors (comments, hairlines) hardly at all.
vec3 source(vec2 p)
{
    vec3 c = texture(frame, p).rgb;
    float m = max(c.r, max(c.g, c.b));
    return c*smoothstep(0.12, 0.55, m);
}

// A Gaussian blur of the glowing colors, sampled on a spiral of taps that covers a disc evenly.
vec3 halo(vec2 pixel, int taps, float radius, float sigma)
{
    vec3 sum = vec3(0.0);
    float weight = 0.0;
    for (int i = 0; i < taps; i += 1){
        float f = (float(i) + 0.5)/float(taps);
        float r = radius*sqrt(f);
        float a = float(i)*GOLDEN;
        float w = exp(-0.5*r*r/(sigma*sigma));
        sum += source(uv + vec2(cos(a), sin(a))*r*pixel)*w;
        weight += w;
    }
    return sum/weight;
}

void main(void)
{
    vec3 base = texture(frame, uv).rgb;
    vec2 pixel = 1.0/size;
    // About 2 pixels and about 10 pixels wide.
    vec3 glow = TIGHT*halo(pixel, 12, 3.0, 1.2) + SOFT*halo(pixel, 36, 14.0, 5.0);
    // Add the glow where the frame is darker than it, so lit text keeps its own color.
    vec3 c = base + glow*(1.0 - base);
    out_color = vec4(c, 1.0);
}
