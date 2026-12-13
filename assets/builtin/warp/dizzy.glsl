// Dizzy - Seeing double
vec3 effect(vec2 uv) {
    vec2 sway = vec2(sin(time * 1.4), cos(time * 1.1)) * 0.025;
    vec2 q = uv - 0.5;
    float a = sin(time * 0.8) * 0.04;
    vec2 at = mat2(cos(a), sin(a), -sin(a), cos(a)) * q + 0.5;
    return mix(cam(at + sway), cam(at - sway), 0.5);
}
