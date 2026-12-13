// Golden Hour - Low evening sun
vec3 effect(vec2 uv) {
    vec3 c = cam(uv);
    float l = luma(c);
    return 1.0 - (1.0 - c * vec3(1.12, 0.98, 0.8)) * (1.0 - vec3(0.2, 0.09, 0.0) * (1.0 - distance(uv, vec2(0.85, 0.85))));
}
