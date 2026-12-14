// Autumn - Greens turn orange and gold
vec3 effect(vec2 uv) {
    vec3 c = cam(uv);
    float green = smoothstep(0.0, 0.15, c.g - max(c.r, c.b));
    vec3 fall = vec3(c.g * 1.15 + 0.05, c.g * 0.65, c.b * 0.5);
    vec3 warm = mix(c, fall, green) * vec3(1.08, 0.98, 0.8);
    // Shadows go brown, as under a low autumn sun.
    return mix(vec3(0.16, 0.08, 0.02), vec3(1.0), warm) * 1.02;
}
