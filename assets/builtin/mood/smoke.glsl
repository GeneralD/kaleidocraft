// Smoke - Wisps drift up around you
vec3 effect(vec2 uv) {
    vec2 q = centred(uv);
    float t = time * 0.15;
    float s = noise(q * 2.0 + vec2(t, -t * 2.0));
    s += 0.5 * noise(q * 4.0 + vec2(-t * 1.5, -t * 3.0) + s);
    s += 0.25 * noise(q * 8.0 - vec2(0.0, t * 5.0));
    float thick = smoothstep(0.45, 0.85, s / 1.75) * (0.5 + 0.5 * (1.0 - smoothstep(0.0, 0.9, uv.y)));
    return mix(cam(uv), vec3(0.78, 0.8, 0.83), thick * 0.7);
}
