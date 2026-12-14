// Tipsy - The room sways and doubles
vec3 effect(vec2 uv) {
    vec2 sway = vec2(noise(uv * 3.0 + time * 0.5), noise(uv * 3.0 + 17.0 - time * 0.4)) - 0.5;
    vec2 at = uv + sway * 0.04;
    return mix(cam(at), cam(at + vec2(sin(time * 0.7), cos(time * 0.5)) * 0.012), 0.4);
}
