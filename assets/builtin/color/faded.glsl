// Faded - Washed out matte
vec3 effect(vec2 uv) {
    vec3 c = cam(uv);
    float l = luma(c);
    return mix(c, vec3(l), 0.25) * 0.76 + vec3(0.14, 0.13, 0.12);
}
