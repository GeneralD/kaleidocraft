// Negative Flicker - Flashing: short bursts of negative
vec3 effect(vec2 uv) {
    float row = floor(uv.y * 12.0);
    float on = step(0.78, hash(vec2(row, floor(time * 7.0))));
    vec3 c = cam(uv + vec2(on * 0.02, 0.0));
    return mix(c, 1.0 - c.gbr, on);
}
