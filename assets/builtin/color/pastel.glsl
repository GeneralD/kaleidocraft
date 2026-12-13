// Pastel - Soft candy colours
vec3 effect(vec2 uv) {
    vec3 c = cam(uv);
    float l = luma(c);
    return mix(mix(c, vec3(l), 0.2), vec3(1.0), 0.24);
}
