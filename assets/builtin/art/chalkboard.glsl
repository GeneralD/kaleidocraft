// Chalkboard - Chalk on slate
vec3 effect(vec2 uv) {
    vec2 shake = vec2(noise(uv * 300.0), noise(uv * 300.0 + 5.0)) - 0.5;
    float e = smoothstep(0.04, 0.2, edge(uv + shake * 0.004, uImageSize.y / 360.0));
    float dust = noise(uv * uImageSize / 2.0);
    vec3 board = vec3(0.09, 0.2, 0.16) * (0.85 + 0.3 * noise(uv * 5.0));
    return mix(board, vec3(0.93, 0.95, 0.9), e * step(0.25, dust));
}
