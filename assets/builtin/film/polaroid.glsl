// Instant Photo - Creamy, with a white frame
vec3 effect(vec2 uv) {
    vec3 c = cam(uv) * vec3(1.06, 1.02, 0.9) * 0.86 + vec3(0.09, 0.08, 0.1);
    vec2 d = abs(uv - vec2(0.5, 0.54));
    float inside = step(d.x, 0.45) * step(d.y, 0.4);
    return mix(vec3(0.96, 0.95, 0.91), c, inside);
}
