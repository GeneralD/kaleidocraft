// Woodcut - Carved print
vec3 effect(vec2 uv) {
    float l = luma(cam(uv));
    vec2 p = uv * uImageSize * 720.0 / uImageSize.y;
    float grain = sin(p.y * 0.8 + sin(p.x * 0.05) * 3.0 + noise(p / 14.0) * 5.0) * 0.5 + 0.5;
    float ink = 1.0 - smoothstep(-0.1, 0.1, l * 1.25 - grain);
    ink = max(ink, smoothstep(0.12, 0.3, edge(uv, 1.5)));
    return mix(vec3(0.93, 0.85, 0.68), vec3(0.17, 0.07, 0.04), ink);
}
