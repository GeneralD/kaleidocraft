// Vignette - Dark soft corners
vec3 effect(vec2 uv) {
    vec3 c = cam(uv);
    float l = luma(c);
    return c * (1.0 - smoothstep(0.28, 0.82, length(uv - 0.5)));
}
