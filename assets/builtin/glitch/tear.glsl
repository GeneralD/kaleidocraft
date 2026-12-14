// Tape Tear - A torn band sweeps by
vec3 effect(vec2 uv) {
    float y = fract(uv.y + time * 0.3);
    float band = 1.0 - smoothstep(0.0, 0.1, abs(y - 0.5));
    float n = noise(vec2(uv.y * 90.0, time * 24.0)) - 0.5;
    vec2 at = uv + vec2(band * (0.08 + n * 0.12), 0.0);
    vec3 c = cam(at);
    return c + band * (hash(at * uImageSize + time) - 0.5) * 0.7;
}
