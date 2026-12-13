// Duotone Violet - Violet shadows, mint light
vec3 effect(vec2 uv) {
    vec3 c = cam(uv);
    float l = luma(c);
    return mix(vec3(0.16, 0.05, 0.36), vec3(0.55, 1.0, 0.85), smoothstep(0.05, 0.9, l));
}
