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
// The alpha is how lit the tap is, so a halo's alpha is the share of its disc that is lit.
vec4 source(vec2 p)
{
    vec3 c = texture(frame, p).rgb;
    float m = max(c.r, max(c.g, c.b));
    float lit = smoothstep(0.12, 0.55, m);
    return vec4(c*lit, lit);
}

// A Gaussian blur of the glowing colors, sampled on a spiral of taps that covers a disc evenly.
vec4 halo(vec2 pixel, int taps, float radius, float sigma)
{
    vec4 sum = vec4(0.0);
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
    vec4 tight = halo(pixel, 12, 3.0, 1.2);
    vec4 soft = halo(pixel, 36, 14.0, 5.0);
    vec3 glow = TIGHT*tight.rgb + SOFT*soft.rgb;
    // Dark text on a filled tag or bar sits inside a lit area: most of both discs are lit, which never happens
    // around text on the ground. It gets no glow, so it keeps its contrast.
    float inside = smoothstep(0.45, 0.75, tight.a)*smoothstep(0.3, 0.5, soft.a);
    // Lit pixels take less glow the brighter they are, so amber stays amber and does not wash to yellow.
    float m = max(base.r, max(base.g, base.b));
    vec3 c = base + glow*(1.0 - inside)*(1.0 - m);
    out_color = vec4(c, 1.0);
}
