// Gilded - Black and gold
vec3 effect(vec2 uv) {
    float l = smoothstep(0.05, 0.95, luma(cam(uv)));
    return mix(vec3(0.05, 0.03, 0.0), vec3(1.0, 0.8, 0.35), l) + pow(l, 6.0) * vec3(0.3, 0.25, 0.15);
}
