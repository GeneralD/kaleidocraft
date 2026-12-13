// Bleach Bypass - Silver, hard contrast
vec3 effect(vec2 uv) {
    vec3 c = cam(uv);
    float l = luma(c);
    return mix(c, mix(2.0 * c * l, 1.0 - 2.0 * (1.0 - c) * (1.0 - l), step(0.5, l)), 0.75);
}
