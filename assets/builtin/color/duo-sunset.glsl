// Duotone Sunset - Plum to peach
vec3 effect(vec2 uv) {
    vec3 c = cam(uv);
    float l = luma(c);
    return mix(vec3(0.25, 0.02, 0.28), vec3(1.0, 0.76, 0.42), smoothstep(0.05, 0.9, l));
}
