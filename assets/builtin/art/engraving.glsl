// Engraving - Fine lines like a banknote
vec3 effect(vec2 uv) {
    float l = luma(cam(uv));
    vec2 p = uv * uImageSize;
    float spacing = max(6.0, uImageSize.y / 110.0);
    float s = (p.x * 0.6 + p.y * 0.8) / spacing + sin(p.y * 0.02) * 0.8;
    float ink = 1.0 - smoothstep(0.0, 0.1, abs(fract(s) - 0.5) - (1.0 - l) * 0.5);
    // Dark parts get a second set of lines across the first.
    float s2 = (p.x * 0.8 - p.y * 0.6) / spacing;
    ink = max(ink, (1.0 - smoothstep(0.0, 0.1, abs(fract(s2) - 0.5) - (0.45 - l) * 0.9)) * step(l, 0.45));
    return mix(vec3(0.93, 0.91, 0.84), vec3(0.12, 0.16, 0.14), ink);
}
