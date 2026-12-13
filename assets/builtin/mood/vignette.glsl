// Vignette - Dark soft corners
vec3 effect(vec2 uv) {
    vec3 c = cam(uv);
    float l = luma(c);
    return c * smoothstep(0.82, 0.28, length(uv - 0.5));
}
