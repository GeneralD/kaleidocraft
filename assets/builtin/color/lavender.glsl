// Lavender - Soft purple haze
vec3 effect(vec2 uv) {
    vec3 c = cam(uv);
    return mix(c, vec3(luma(c)) * vec3(0.95, 0.85, 1.1), 0.35) * 0.92 + vec3(0.07, 0.04, 0.1);
}
