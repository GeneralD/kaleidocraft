// Tintype - Old metal-plate portrait
vec3 effect(vec2 uv) {
    vec3 c = cam(uv);
    // The plates saw blue and green but hardly any red.
    float l = smoothstep(0.05, 0.8, c.b * 0.6 + c.g * 0.4);
    float vignette = 1.0 - smoothstep(0.25, 0.75, length((uv - 0.5) * vec2(1.2, 1.0)));
    float stain = noise(uv * 6.0) * 0.15 + (noise(uv * uImageSize / 2.5) - 0.5) * 0.08;
    return mix(vec3(0.08, 0.07, 0.05), vec3(0.85, 0.8, 0.68), l) * vignette * (0.95 + stain);
}
