// Mint - Fresh green tint
vec3 effect(vec2 uv) {
    vec3 c = cam(uv);
    float l = luma(c);
    return c * vec3(0.9, 1.08, 0.98) + vec3(0.0, 0.03, 0.02);
}
