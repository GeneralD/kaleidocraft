// Warm - Sunset tint
vec3 effect(vec2 uv) {
    vec3 c = cam(uv);
    float l = luma(c);
    return c * vec3(1.14, 1.03, 0.86) + vec3(0.03, 0.01, 0.0);
}
