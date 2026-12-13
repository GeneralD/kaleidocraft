// Bit Crush - Low bit colour
vec3 effect(vec2 uv) {
    vec2 cells = vec2(uImageSize.x / uImageSize.y, 1.0) * 180.0;
    vec2 g = floor(uv * cells);
    vec3 c = cam((g + 0.5) / cells);
    float d = (mod(g.x, 2.0) * 2.0 + mod(g.y, 2.0) * 3.0 - mod(g.x, 2.0) * mod(g.y, 2.0) * 4.0) / 4.0 - 0.375;
    return floor(c * 3.0 + 0.5 + d) / 3.0;
}
