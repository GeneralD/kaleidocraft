// Moonlight - Quiet blue night
vec3 effect(vec2 uv) {
    vec3 c = cam(uv);
    float l = luma(c);
    return mix(vec3(l), c, 0.35) * vec3(0.55, 0.68, 1.0);
}
