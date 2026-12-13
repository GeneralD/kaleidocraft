// Line Jitter - Shaking scan lines
vec3 effect(vec2 uv) {
    float line = floor(uv.y * 270.0);
    float amt = step(0.82, noise(vec2(uv.y * 6.0, time * 5.0))) * 0.035;
    float j = (hash(vec2(line, floor(time * 30.0))) - 0.5) * (0.004 + amt);
    return cam(uv + vec2(j, 0.0)) * (0.92 + 0.08 * mod(line, 2.0));
}
