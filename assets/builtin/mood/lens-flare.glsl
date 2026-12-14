// Lens Flare - Sun in the lens
vec3 effect(vec2 uv) {
    vec3 c = cam(uv);
    vec2 sun = vec2(0.82 + 0.04 * sin(time * 0.5), 0.84);
    vec2 q = centred(uv), s = centred(sun);
    float d = distance(q, s);
    vec3 light = vec3(1.0, 0.85, 0.55) * (0.02 / (d + 0.02));
    for (int i = 1; i <= 4; i++) {
        float n = float(i);
        vec2 ghost = s - s * n * 0.45;
        float r = 0.03 + 0.025 * mod(n, 3.0);
        light += hsv(n * 0.17, 0.6, 1.0) * (1.0 - smoothstep(r * 0.7, r, distance(q, ghost))) * 0.16;
    }
    return 1.0 - (1.0 - c) * (1.0 - clamp(light, 0.0, 1.0));
}
