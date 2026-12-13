// Noir - High contrast with dark corners
vec3 effect(vec2 uv) {
    float l = smoothstep(0.12, 0.82, luma(cam(uv)));
    return vec3(l * smoothstep(0.85, 0.3, length(uv - 0.5)));
}
