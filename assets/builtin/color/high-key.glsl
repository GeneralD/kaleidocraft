// High Key - Bright and airy
vec3 effect(vec2 uv) {
    vec3 c = cam(uv);
    float l = luma(c);
    return (1.0 - (1.0 - c) * (1.0 - c)) * 0.92 + 0.08;
}
