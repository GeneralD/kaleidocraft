// Stained Glass - Leaded colour pieces
vec3 effect(vec2 uv) {
    vec2 scale = vec2(uImageSize.x / uImageSize.y, 1.0) * 26.0;
    vec2 p = uv * scale;
    vec2 base = floor(p);
    float d1 = 9.0, d2 = 9.0;
    vec2 best = base;
    for (int y = -1; y <= 1; y++) {
        for (int x = -1; x <= 1; x++) {
            vec2 cell = base + vec2(x, y);
            vec2 point = cell + vec2(hash(cell), hash(cell + 17.0));
            float d = distance(p, point);
            if (d < d1) {
                d2 = d1;
                d1 = d;
                best = point;
            } else if (d < d2) {
                d2 = d;
            }
        }
    }
    vec3 c = cam(best / scale);
    c = mix(vec3(luma(c)), c, 1.5) * 1.08;
    return c * smoothstep(0.02, 0.12, d2 - d1);
}
