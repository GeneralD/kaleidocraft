// Noir - High contrast with dark corners
vec3 effect(vec2 uv) {
    float l = smoothstep(0.12, 0.82, luma(cam(uv)));
    return vec3(l * (1.0 - smoothstep(0.3, 0.85, length(uv - 0.5))));
}
