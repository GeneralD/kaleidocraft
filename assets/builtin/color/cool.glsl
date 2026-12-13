// Cool - Icy tint
vec3 effect(vec2 uv) {
    vec3 c = cam(uv);
    float l = luma(c);
    return c * vec3(0.88, 1.0, 1.15) + vec3(0.0, 0.01, 0.03);
}
