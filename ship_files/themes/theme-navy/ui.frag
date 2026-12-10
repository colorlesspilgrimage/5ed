#version 330 core
smooth in vec4 fragment_color;
smooth in vec3 uvw;
smooth in vec2 xy;
smooth in vec2 adjusted_half_dim;
smooth in float half_thickness;
uniform sampler2DArray sampler;
uniform float time;
uniform vec3 background_color;
out vec4 out_color;

float rectangle_sd(vec2 p, vec2 b)
{
    vec2 d = abs(p) - b;
    return length(max(d, vec2(0.0))) + min(max(d.x, d.y), 0.0);
}

float pixel_noise(vec2 cell)
{
    vec3 p = fract(vec3(cell.xyx)*0.1031);
    p += dot(p, p.yzx + 33.33);
    return fract((p.x + p.y)*p.z);
}

vec3 flowing_pixels(vec3 ground)
{
    // Advect a pixel grid through two broad, independently moving ribbons.
    vec2 cell = floor(gl_FragCoord.xy/4.0);
    float travel = time*4.0;
    float x = cell.x - travel;
    float first = sin(x*0.036)*19.0 + sin(x*0.011)*23.0 + 62.0;
    float second = sin((cell.x + travel*0.65)*0.022)*21.0 + 129.0;
    float ribbon = 1.0 - smoothstep(0.0, 25.0, abs(cell.y - first));
    float upper = 1.0 - smoothstep(0.0, 22.0, abs(cell.y - second));
    float random = pixel_noise(vec2(floor(x), cell.y));
    float density = 0.06 + ribbon*0.37 + upper*0.22;
    float pixel = smoothstep(1.0 - density, 1.0, random);
    float strength = 0.018*(ribbon + upper) + pixel*(0.035 + 0.12*ribbon + 0.07*upper);
    return mix(ground, vec3(0.33, 0.42, 0.77), strength);
}

void main(void)
{
    float coverage;
    vec3 color = fragment_color.rgb;
    if (half_thickness >= 0.49){
        float sd = rectangle_sd(xy - uvw.xy, adjusted_half_dim) - uvw.z;
        sd = abs(sd + half_thickness) - half_thickness;
        coverage = 1.0 - smoothstep(-1.0, 0.0, sd);
        if (fragment_color.a > 0.999 &&
            all(lessThan(abs(color - background_color), vec3(0.001))) &&
            min(adjusted_half_dim.x, adjusted_half_dim.y) > 12.0){
            color = flowing_pixels(color);
        }
    }
    else{
        coverage = texture(sampler, uvw).r;
    }
    out_color = vec4(color, fragment_color.a*coverage);
}
