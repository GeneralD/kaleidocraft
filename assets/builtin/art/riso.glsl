// Riso Print - Two ink print
vec3 effect(vec2 uv) {
    float l1 = luma(cam(uv));
    float l2 = luma(cam(uv + vec2(0.006, -0.004)));
    float n = noise(uv * uImageSize / 1.6);
    float pink = 1.0 - smoothstep(0.3, 0.75, l2 + (n - 0.5) * 0.35);
    float blue = 1.0 - smoothstep(0.12, 0.5, l1 + (n - 0.5) * 0.35);
    vec3 c = vec3(0.96, 0.94, 0.88);
    c *= mix(vec3(1.0), vec3(1.0, 0.35, 0.55), pink);
    return c * mix(vec3(1.0), vec3(0.15, 0.3, 0.75), blue);
}
