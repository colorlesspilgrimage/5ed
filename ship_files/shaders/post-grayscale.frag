#version 330 core
// A pass over the finished frame. Copy this file to themes/NAME/post.frag (NAME is the name of
// the theme file without .5ed).
//   frame  the finished frame
//   size   its size in pixels
//   time   seconds since 5ed started
//   uv     the place in the frame: 0,0 is the bottom left, 1,1 the top right
uniform sampler2D frame;
uniform vec2 size;
uniform float time;
in vec2 uv;
out vec4 out_color;

void main(void)
{
    vec4 c = texture(frame, uv);
    float grey = dot(c.rgb, vec3(0.299, 0.587, 0.114));
    out_color = vec4(vec3(grey), c.a);
}
