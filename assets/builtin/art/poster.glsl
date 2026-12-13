// Poster - Flat colour steps
vec3 effect(vec2 uv) {
    vec3 c = cam(uv);
    float l = luma(c);
    return floor(c * 4.0 + 0.5) / 4.0;
}
