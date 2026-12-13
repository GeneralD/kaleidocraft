// Pop Art - Four colourful copies
vec3 effect(vec2 uv) {
    vec2 g = floor(uv * 2.0);
    float l = smoothstep(0.1, 0.85, luma(cam(fract(uv * 2.0))));
    float h = (g.x + g.y * 2.0) * 0.23 + 0.02;
    float band = floor(l * 3.999);
    if (band < 0.5) return hsv(h + 0.6, 0.8, 0.3);
    if (band < 1.5) return hsv(h, 0.9, 0.85);
    if (band < 2.5) return hsv(h + 0.15, 0.75, 1.0);
    return hsv(h + 0.3, 0.2, 1.0);
}
