// Lomo - Toy camera corners
vec3 effect(vec2 uv) {
    vec3 c = cam(uv);
    c = mix(c, c * c * (3.0 - 2.0 * c), 0.9);
    c = mix(vec3(luma(c)), c, 1.3);
    return c * (0.25 + 0.85 * (1.0 - smoothstep(0.25, 0.85, length(uv - 0.5))));
}
