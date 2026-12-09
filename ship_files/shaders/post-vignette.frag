#version 330 core
// A pass over the finished frame that darkens the corners. Copy this file to
// themes/NAME/post.frag (NAME is the name of the theme file without .5ed).
// It has the same inputs as post-grayscale.frag.
uniform sampler2D frame;
uniform vec2 size;
uniform float time;
in vec2 uv;
out vec4 out_color;

void main(void)
{
    vec4 c = texture(frame, uv);
    vec2 d = uv - vec2(0.5, 0.5);
    float v = 1.0 - 0.6*dot(d, d);
    out_color = vec4(c.rgb*v, c.a);
}
