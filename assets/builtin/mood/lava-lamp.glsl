// Lava Lamp - Warm blobs float by
vec3 effect(vec2 uv) {
    vec2 q = centred(uv);
    float field = 0.0;
    for (int i = 0; i < 5; i++) {
        float n = float(i);
        vec2 b = vec2(sin(n * 1.7 + time * 0.2) * 0.7, sin(time * (0.15 + 0.05 * n) + n * 2.1) * 0.6);
        field += 0.018 / (dot(q - b, q - b) + 0.001);
    }
    vec3 colour = mix(vec3(1.0, 0.25, 0.1), vec3(1.0, 0.75, 0.2), smoothstep(1.2, 3.0, field));
    vec3 glow = colour * (smoothstep(0.9, 1.2, field) * 0.55 + smoothstep(0.3, 0.9, field) * 0.15);
    return 1.0 - (1.0 - cam(uv)) * (1.0 - glow);
}
