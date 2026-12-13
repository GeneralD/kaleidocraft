// Teal & Orange - Movie poster grade
vec3 effect(vec2 uv) {
    vec3 c = cam(uv);
    float l = luma(c);
    return mix(c, c * mix(vec3(0.6, 1.05, 1.2), vec3(1.25, 1.02, 0.72), smoothstep(0.15, 0.75, l)), 0.85);
}
