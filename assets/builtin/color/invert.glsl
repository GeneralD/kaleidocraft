// Invert - Negative colours
vec3 effect(vec2 uv) {
    vec3 c = cam(uv);
    float l = luma(c);
    return 1.0 - c;
}
