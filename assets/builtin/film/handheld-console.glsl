// Pocket Console - Four shades of green
vec3 effect(vec2 uv) {
    vec2 cells = vec2(uImageSize.x / uImageSize.y, 1.0) * 144.0;
    vec2 g = floor(uv * cells);
    float l = luma(cam((g + 0.5) / cells));
    float d = mod(g.x + g.y * 2.0, 4.0) / 4.0 - 0.375;
    float v = floor(clamp(l + d * 0.25, 0.0, 0.999) * 4.0) / 3.0;
    return mix(vec3(0.06, 0.22, 0.06), vec3(0.61, 0.74, 0.06), v);
}
