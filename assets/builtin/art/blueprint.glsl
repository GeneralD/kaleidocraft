// Blueprint - Drafting drawing
vec3 effect(vec2 uv) {
    float e = smoothstep(0.05, 0.22, edge(uv, uImageSize.y / 480.0));
    vec2 g = fract(uv * uImageSize / (uImageSize.y / 18.0));
    float grid = step(g.x, 0.04) + step(g.y, 0.04);
    vec3 c = vec3(0.05, 0.22, 0.55) + min(grid, 1.0) * 0.1 + luma(cam(uv)) * 0.12;
    return mix(c, vec3(0.9, 0.95, 1.0), e);
}
