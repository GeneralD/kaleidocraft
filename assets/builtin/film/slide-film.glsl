// Slide Film - Deep blues and punchy reds
vec3 effect(vec2 uv) {
    vec3 c = cam(uv);
    c = c * c * (3.0 - 2.0 * c);
    c = mix(vec3(luma(c)), c, 1.35) * vec3(1.04, 0.98, 1.02);
    return c * (1.0 - 0.7 * dot(uv - 0.5, uv - 0.5));
}
