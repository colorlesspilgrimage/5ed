#version 330 core
// theme-crt: a pass over the finished frame that gives it the look of an old monitor: scanlines,
// a little color fringe toward the edges, and darker corners. It does not move anything (no
// curved glass), so a click lands where it looks. The picture does not change over time, so the
// theme needs no style_shader_fps.
uniform sampler2D frame;
uniform vec2 size;
uniform float time;
in vec2 uv;
out vec4 out_color;

void main(void)
{
    vec2 d = uv - vec2(0.5, 0.5);
    // The red and blue pictures sit a little apart, more so at the edges.
    vec2 shift = d*0.0012;
    float r = texture(frame, uv + shift).r;
    float g = texture(frame, uv).g;
    float b = texture(frame, uv - shift).b;
    vec3 c = vec3(r, g, b);
    // A dark line on every second pixel row (rows of the window, not of the texture).
    float row = floor(uv.y*size.y);
    float scan = 0.82 + 0.18*(mod(row, 2.0));
    // The corners.
    float v = 1.0 - 0.8*dot(d, d);
    out_color = vec4(c*scan*v*1.08, 1.0);
}
