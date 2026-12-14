// Pencil Sketch - Graphite on paper
vec3 effect(vec2 uv) {
    float e = edge(uv, uImageSize.y / 480.0);
    float l = luma(cam(uv));
    float hatch = step(0.5, fract((uv.x * uImageSize.x + uv.y * uImageSize.y) / 7.0));
    float shade = 1.0 - hatch * (1.0 - smoothstep(0.1, 0.55, l)) * 0.55;
    float paper = 0.94 + 0.06 * noise(uv * uImageSize / 3.0);
    return vec3((1.0 - smoothstep(0.03, 0.25, e)) * shade * paper);
}
