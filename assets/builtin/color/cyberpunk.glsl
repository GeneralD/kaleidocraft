// Cyberpunk - Magenta lights and cyan shadows
vec3 effect(vec2 uv) {
    vec3 c = cam(uv);
    float l = luma(c);
    // Cyan shadows, magenta middles, pale pink highlights.
    vec3 shade = mix(vec3(0.0, 0.45, 0.6), vec3(0.95, 0.2, 0.7), smoothstep(0.1, 0.55, l));
    shade = mix(shade, vec3(1.0, 0.85, 0.95), smoothstep(0.6, 0.95, l));
    return mix(c, shade * (0.35 + l * 0.9), 0.5) * 1.08;
}
