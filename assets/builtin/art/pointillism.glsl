// Pointillism - Painted with dots
vec3 effect(vec2 uv) {
    float cell = uImageSize.y / 110.0;
    vec2 p = uv * uImageSize / cell;
    vec3 c = vec3(0.95, 0.92, 0.86);
    for (int y = -1; y <= 1; y++) {
        for (int x = -1; x <= 1; x++) {
            vec2 id = floor(p) + vec2(x, y);
            vec2 at = id + vec2(hash(id), hash(id + 3.0));
            vec3 paint = cam(at * cell / uImageSize);
            paint = mix(vec3(luma(paint)), paint, 1.35);
            c = mix(c, paint, (1.0 - smoothstep(0.6, 0.85, distance(p, at))));
        }
    }
    return c;
}
