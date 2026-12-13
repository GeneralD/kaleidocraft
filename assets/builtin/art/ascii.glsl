// ASCII - Drawn with characters
vec3 effect(vec2 uv) {
    vec2 cells = vec2(uImageSize.x / uImageSize.y * 1.6, 1.0) * 60.0;
    vec2 cell = floor(uv * cells);
    vec2 in_ = floor(fract(uv * cells) * vec2(3.0, 5.0));
    vec3 c = cam((cell + 0.5) / cells);
    float level = floor(luma(c) * 5.999);
    float bit = 0.0;
    float mid = step(abs(in_.x - 1.0), 0.5);
    float row = step(abs(in_.y - 2.0), 0.5);
    if (level == 1.0) bit = mid * step(abs(in_.y - 1.0), 0.5);
    if (level == 2.0) bit = mid * step(0.5, mod(in_.y, 2.0));
    if (level == 3.0) bit = max(row, mid * step(abs(in_.y - 2.0), 1.5));
    if (level == 4.0) bit = step(0.5, mod(in_.x + in_.y, 2.0));
    if (level == 5.0) bit = max(step(0.5, abs(in_.x - 1.0)), mod(in_.y, 2.0));
    return mix(c, vec3(0.3, 1.0, 0.5), 0.35) * bit * 1.25;
}
