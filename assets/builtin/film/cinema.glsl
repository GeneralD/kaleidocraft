// Cinema - Wide bars and a film grade
vec3 effect(vec2 uv) {
    if (abs(uv.y - 0.5) > 0.39) return vec3(0.0);
    vec3 c = cam(uv);
    float l = luma(c);
    return mix(c, c * mix(vec3(0.75, 1.0, 1.15), vec3(1.15, 1.02, 0.82), l), 0.8) * 0.97;
}
