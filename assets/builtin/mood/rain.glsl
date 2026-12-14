// Rainy Day - Streaks of rain
vec3 effect(vec2 uv) {
    vec3 c = cam(uv);
    c = mix(c, vec3(luma(c)), 0.35) * vec3(0.78, 0.85, 0.98);
    float rain = 0.0;
    for (int i = 1; i <= 3; i++) {
        float n = float(i);
        vec2 p = vec2((uv.x + uv.y * 0.12) * 60.0 * n, uv.y * 5.0 * n + time * (9.0 + n * 3.0));
        vec2 id = floor(p);
        float shape = (1.0 - smoothstep(0.0, 0.16, abs(fract(p.x) - 0.5))) * smoothstep(0.0, 0.7, fract(p.y));
        rain += shape * step(0.82, hash(id + n));
    }
    return c + rain * 0.35;
}
