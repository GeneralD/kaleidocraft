// Ink Wash - Brush and ink on rice paper
vec3 effect(vec2 uv) {
    vec2 p = 3.0 / uImageSize;
    vec2 bleed = (vec2(noise(uv * 40.0), noise(uv * 40.0 + 9.0)) - 0.5) * p * 2.0;
    float l = (luma(cam(uv + bleed)) * 2.0 + luma(cam(uv + vec2(p.x, 0.0))) + luma(cam(uv - vec2(p.x, 0.0))) + luma(cam(uv + vec2(0.0, p.y))) + luma(cam(uv - vec2(0.0, p.y)))) / 6.0;
    float ink = 1.0 - floor(smoothstep(0.1, 0.9, l) * 4.0) / 4.0;
    vec3 paper = vec3(0.95, 0.93, 0.87) * (0.97 + 0.03 * noise(uv * uImageSize / 4.0));
    vec3 c = mix(paper, vec3(0.07, 0.07, 0.09), ink * 0.75);
    return mix(c, vec3(0.07, 0.07, 0.09), smoothstep(0.08, 0.25, edge(uv, 1.5)) * 0.9);
}
