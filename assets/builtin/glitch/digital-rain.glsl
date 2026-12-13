// Code Rain - Falling green symbols
vec3 effect(vec2 uv) {
    vec2 cells = vec2(uImageSize.x / uImageSize.y, 1.0) * 40.0;
    vec2 cell = floor(uv * cells);
    float speed = 6.0 + 14.0 * hash(vec2(cell.x, 2.0));
    float head = fract((cell.y + time * speed) / 40.0 + hash(vec2(cell.x, 5.0)));
    float glow = pow(1.0 - head, 4.0);
    vec2 dot_ = floor(fract(uv * cells) * vec2(4.0, 5.0));
    float glyph = step(0.5, hash(cell * 7.0 + dot_ + floor(time * 4.0 + cell.y)));
    float l = luma(cam(uv));
    return vec3(0.0, l * 0.55, l * 0.12) + vec3(0.3, 1.0, 0.45) * glow * glyph * (0.35 + l);
}
