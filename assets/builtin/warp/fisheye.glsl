// Fisheye - Peephole lens
vec3 effect(vec2 uv) {
    vec2 q = centred(uv);
    float r = length(q);
    return cam(placed(q * mix(0.62, 1.0, clamp(r * r * 1.9, 0.0, 1.0)) * (1.0 + 0.25 * r * r)));
}
