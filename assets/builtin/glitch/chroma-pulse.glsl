// Zoom Pulse - Colour fringes pulse outwards
vec3 effect(vec2 uv) {
    vec2 d = uv - 0.5;
    float k = 0.012 + 0.03 * pow(0.5 + 0.5 * sin(time * 4.0), 6.0);
    return vec3(cam(0.5 + d * (1.0 - k)).r, cam(uv).g, cam(0.5 + d * (1.0 + k)).b);
}
