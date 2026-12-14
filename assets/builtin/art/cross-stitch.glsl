// Cross Stitch - Embroidered on cloth
vec3 effect(vec2 uv) {
    float cell = uImageSize.y / 70.0;
    vec2 p = uv * uImageSize / cell;
    vec2 f = fract(p);
    vec3 c = floor(cam((floor(p) + 0.5) * cell / uImageSize) * 5.0 + 0.5) / 5.0;
    float across = min(abs(f.x - f.y), abs(f.x + f.y - 1.0));
    float thread = (1.0 - smoothstep(0.08, 0.18, across)) * step(0.06, min(min(f.x, 1.0 - f.x), min(f.y, 1.0 - f.y)));
    vec3 cloth = vec3(0.93, 0.9, 0.82) * (0.94 + 0.06 * step(0.5, fract(p.x * 4.0)) * step(0.5, fract(p.y * 4.0)));
    return mix(cloth, c * (1.0 - 0.3 * across / 0.18), thread);
}
