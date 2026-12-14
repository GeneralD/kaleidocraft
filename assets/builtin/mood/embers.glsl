// Embers - Sparks rising from below
vec3 effect(vec2 uv) {
    vec3 c = cam(uv) * vec3(1.05, 0.95, 0.85);
    vec2 q = uv * vec2(uImageSize.x / uImageSize.y, 1.0);
    c += vec3(1.0, 0.35, 0.05) * (1.0 - smoothstep(0.0, 0.45, uv.y)) * (0.25 + 0.35 * noise(vec2(q.x * 4.0, q.y * 3.0 - time * 1.8)));
    for (int i = 1; i <= 3; i++) {
        float n = float(i);
        vec2 p = q * (9.0 + n * 6.0) + vec2(sin(time + n) * 0.5 + noise(vec2(q.y * 4.0, time)) * 1.5, -time * (2.0 + n));
        vec2 id = floor(p);
        float spark = (1.0 - smoothstep(0.0, 0.16, distance(fract(p), vec2(0.5)))) * step(0.9, hash(id + n));
        c += vec3(1.0, 0.6, 0.15) * spark * (1.0 - smoothstep(0.1, 1.0, uv.y)) * 1.4;
    }
    return c;
}
