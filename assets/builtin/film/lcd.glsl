// LCD - A screen seen up close
vec3 effect(vec2 uv) {
    float cell = max(8.0, uImageSize.y / 60.0);
    vec2 p = uv * uImageSize;
    vec3 c = cam((floor(p / cell) + 0.5) * cell / uImageSize);
    float sub = fract(p.x / cell) * 3.0;
    vec3 mask = vec3(step(sub, 1.0), step(1.0, sub) * step(sub, 2.0), step(2.0, sub));
    float row = fract(p.y / cell);
    float gap = smoothstep(0.0, 0.12, row) * (1.0 - smoothstep(0.88, 1.0, row));
    return c * (mask * 0.55 + 0.45) * gap * 1.35;
}
