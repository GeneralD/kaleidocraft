// Comic - Ink lines and flat colour
vec3 effect(vec2 uv) {
    vec3 c = cam(uv);
    float l = luma(c);
    c = mix(vec3(l), c, 1.4);
    c = floor(c * 4.0 + 0.6) / 4.0;
    float e = edge(uv, uImageSize.y / 420.0);
    vec2 g = fract(uv * uImageSize / 7.0) - 0.5;
    float tone = step(length(g), 0.32) * step(l, 0.38);
    return c * (1.0 - smoothstep(0.12, 0.24, e)) * (1.0 - tone * 0.35);
}
